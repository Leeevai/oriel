//! Keeps the clipboard history, and the pictures in it, as files.
//!
//! The history goes in a file named after the way it is kept: one for this
//! boot of the computer, or one for ever. Pictures go next to it, named by
//! what they contain, so the same picture is only kept once. So does the
//! formatting of text, named by the text.

use crate::{disk::Disk, files};
use oriel_core::{
    clipboard::{ClipContent, ClipEntry, ClipboardHistory},
    settings::Keep,
};
use oriel_draw::Picture;
use oriel_platform::{Clip, Text};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// The longest side of the small copy of a picture, in pixels.
const THUMB_SIDE: usize = 100;
/// The longest side it is shown with.
const SHOWN_SIDE: usize = 96;

/// Where the history and its pictures are kept. Whatever is done with the files there
/// happens one after the other, and nobody waits for it.
pub struct Store {
    folder: PathBuf,
    /// The file of the history, or none when it is not kept past this run.
    file: Option<PathBuf>,
    disk: Disk,
}

impl Store {
    /// A store that keeps nothing, for before the program knows where to keep things.
    pub fn nowhere() -> Self {
        Self {
            folder: PathBuf::new(),
            file: None,
            disk: Disk::default(),
        }
    }

    /// A store in `folder`, kept as `keep` says. `boots` are the names of this start of the
    /// computer. What an earlier version kept under another one gets the first.
    pub fn open(folder: &Path, keep: Keep, boots: &[String]) -> Self {
        let file = match keep {
            Keep::Session => None,
            Keep::Boot => {
                let named = |boot: &str| folder.join(format!("boot-{}.json", safe(boot)));
                let file = named(boots.first().map_or("unknown", String::as_str));
                let mut others = boots.iter().skip(1).map(|boot| named(boot));
                if let Some(other) = others.find(|other| other.exists() && !file.exists()) {
                    fs::rename(other, &file).ok();
                }
                Some(file)
            }
            Keep::Forever => Some(folder.join("forever.json")),
        };
        Self {
            folder: folder.to_path_buf(),
            file,
            disk: Disk::default(),
        }
    }

    /// Has this one begin where another ends, as they have the same folder.
    pub fn after(self, other: &Self) -> Self {
        let disk = other.disk.clone();
        Self { disk, ..self }
    }

    /// Keeps the disk busy until somebody sends a word.
    #[cfg(test)]
    pub fn hold(&self) -> std::sync::mpsc::Sender<()> {
        self.disk.hold(true)
    }

    /// Waits until everything is written that has to be.
    pub fn finish(&self) {
        self.disk.finish();
    }

    /// Reads the history, or starts with none.
    pub fn load(&self) -> ClipboardHistory {
        let text = self
            .file
            .as_ref()
            .and_then(|file| fs::read_to_string(file).ok());
        let mut history: ClipboardHistory = text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| ClipboardHistory::new(0));
        history.rehash();
        history
    }

    /// Writes the history, if it is kept at all. Something may have been deleted from it, so
    /// this does not wait for pictures.
    pub fn save(&self, history: &ClipboardHistory) {
        let Some(file) = &self.file else {
            return;
        };
        match serde_json::to_string(history) {
            Ok(text) => self.disk.write_first(file, text),
            Err(error) => eprintln!("oriel: could not save the clipboard history: {error}"),
        }
    }

    /// Removes the histories kept in other ways or for other boots, and the files
    /// that `history` does not have.
    pub fn tidy(&self, history: &ClipboardHistory) {
        let stored = history.iter().flat_map(|entry| entry.content.stored());
        let shown: HashSet<String> = stored.map(str::to_owned).collect();
        let (folder, file) = (self.folder.clone(), self.file.clone());
        self.disk.later(move || {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let keep = if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                {
                    file.as_ref() == Some(&path)
                } else {
                    shown.contains(path.to_string_lossy().as_ref())
                };
                if !keep {
                    fs::remove_file(&path).ok();
                }
            }
        });
    }

    /// Keeps the formatting of text as a file, if it has any.
    pub fn add_text(&self, text: Text) -> ClipContent {
        let path = self.folder.join(format!(
            "{:016x}.styles",
            files::digest(text.plain.as_bytes())
        ));
        let has_styles = !text.styled.is_empty();
        let styles = has_styles.then(|| path.to_string_lossy().into_owned());
        self.disk.change(&path.clone(), move || {
            if !has_styles {
                // There may be some from an earlier copy.
                fs::remove_file(&path).ok();
            } else if let Err(error) = write_styles(&path, &text.styled) {
                eprintln!("oriel: could not keep the formatting: {error}");
            }
        });
        ClipContent::Text {
            text: text.plain,
            styles,
        }
    }

    /// Keeps a picture, and a small copy of it, as files. Then `done` gets what the history
    /// has to say about it, unless that did not work.
    pub fn add_image(
        &self,
        png: Vec<u8>,
        (width, height): (u32, u32),
        done: impl FnOnce(Option<ClipContent>) + Send + 'static,
    ) {
        let folder = self.folder.clone();
        // Not even the end leaves one of them half written.
        self.disk.later(move || {
            let content = write_image(&folder, &png, width, height);
            let content = content.inspect_err(|error| {
                eprintln!("oriel: could not keep a copied picture: {error}");
            });
            done(content.ok());
        });
    }

    /// Reads small copies of pictures. `done` gets them with their files.
    pub fn read_thumbs(
        &self,
        paths: Vec<String>,
        done: impl FnOnce(Vec<(String, Option<Picture>)>) + Send + 'static,
    ) {
        self.disk.meanwhile(move || {
            let read = |path: String| {
                let picture = Picture::open(Path::new(&path), SHOWN_SIDE);
                (path, picture)
            };
            done(paths.into_iter().map(read).collect());
        });
    }

    /// What goes back on the clipboard. If that is in a file, there is nothing yet, and
    /// `done` gets it, unless it cannot be read.
    pub fn take_out(
        &self,
        content: &ClipContent,
        plain: bool,
        done: impl FnOnce(Option<Clip>) + Send + 'static,
    ) -> Option<Clip> {
        match content {
            ClipContent::Text {
                text,
                styles: Some(path),
            } if !plain => {
                let (plain, path) = (text.clone(), path.clone());
                self.disk.meanwhile(move || {
                    let styled = read_styles(&path);
                    done(Some(Clip::Text(Text { plain, styled })));
                });
                None
            }
            ClipContent::Text { text, .. } => Some(Clip::Text(text.clone().into())),
            ClipContent::Files { paths } => Some(Clip::Files(paths.clone())),
            &ClipContent::Image {
                ref path,
                width,
                height,
                ..
            } => {
                let path = path.clone();
                self.disk.meanwhile(move || {
                    let png = fs::read(path).inspect_err(|error| {
                        eprintln!("oriel: could not read a kept picture: {error}");
                    });
                    done(png.ok().map(|png| Clip::Image { png, width, height }));
                });
                None
            }
        }
    }

    /// Removes the files of entries, unless one of those that are `kept` has them too.
    pub fn forget<'a>(&self, gone: &[ClipEntry], kept: impl Iterator<Item = &'a ClipEntry>) {
        let files = gone.iter().flat_map(|entry| entry.content.stored());
        let mut files: HashSet<&str> = files.collect();
        if files.is_empty() {
            return;
        }
        for file in kept.flat_map(|entry| entry.content.stored()) {
            files.remove(file);
        }
        self.disk
            .erase(files.into_iter().map(PathBuf::from).collect());
    }
}

fn write_image(folder: &Path, png: &[u8], width: u32, height: u32) -> io::Result<ClipContent> {
    files::make_folder(folder)?;
    let digest = files::digest(png);
    let path = folder.join(format!("{digest:016x}.png"));
    let thumbnail = folder.join(format!("{digest:016x}.thumb.png"));
    if !path.exists() {
        fs::write(&path, png)?;
    }
    if !thumbnail.exists() {
        let small = Picture::decode(png, THUMB_SIDE)
            .ok_or_else(|| io::Error::other("the picture cannot be read"))?;
        fs::write(&thumbnail, small.pixels().to_png())?;
    }
    Ok(ClipContent::Image {
        width,
        height,
        size: png.len() as u64,
        path: path.to_string_lossy().into_owned(),
        thumbnail: thumbnail.to_string_lossy().into_owned(),
        digest,
    })
}

/// The formatting that a file has, in each of its types.
fn read_styles(path: &str) -> Vec<(String, Vec<u8>)> {
    let read = fs::read(path).and_then(|file| {
        let styles: Vec<(String, String)> = serde_json::from_slice(&file)?;
        Ok(styles)
    });
    let styles = read.unwrap_or_else(|error| {
        eprintln!("oriel: could not read the formatting: {error}");
        Vec::new()
    });
    let bytes = |text: String| text.chars().map(|c| c as u8).collect();
    styles
        .into_iter()
        .map(|(kind, text)| (kind, bytes(text)))
        .collect()
}

/// Writes formatting to a file. Each of its bytes becomes the character with that
/// number, since not all of it is text.
fn write_styles(path: &Path, styles: &[(String, Vec<u8>)]) -> io::Result<()> {
    let text = |bytes: &[u8]| bytes.iter().map(|&byte| char::from(byte)).collect();
    let styles: Vec<(&str, String)> = styles
        .iter()
        .map(|(kind, bytes)| (kind.as_str(), text(bytes)))
        .collect();
    files::write(path, &serde_json::to_string(&styles)?)
}

/// Letters, digits, dots and dashes only, so it can name a file.
fn safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("oriel-clips-{}-{name}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        folder
    }

    /// A store that is done with everything when it says so.
    fn open(folder: &Path, keep: Keep, boot: &str) -> Store {
        let store = Store::open(folder, keep, &[boot.to_owned()]);
        store.finish();
        store
    }

    fn text(text: &str) -> ClipContent {
        ClipContent::plain(text)
    }

    /// Has a picture kept, which is different for every `side`.
    fn picture(store: &Store, side: u32) -> Receiver<Option<ClipContent>> {
        let png = oriel_draw::Pixmap::new(side as usize, side as usize).to_png();
        let (kept, sent) = channel();
        store.add_image(png, (side, side), move |content| {
            kept.send(content).unwrap();
        });
        sent
    }

    #[test]
    fn what_was_deleted_can_be_copied_again_at_once() {
        let folder = folder("again");
        let store = Store::open(&folder, Keep::Forever, &[]);
        let styled = || Text {
            plain: "hello".into(),
            styled: vec![("html".into(), b"<b>hello</b>".to_vec())],
        };
        let mut history = ClipboardHistory::new(0);
        history.push(picture(&store, 3).recv().unwrap().unwrap(), None, 1);
        history.push(store.add_text(styled()), None, 2);
        let gone = history.clear(false);
        assert_eq!(gone.len(), 2);

        let slow = store.hold();
        store.forget(&gone, history.iter());
        let copied = picture(&store, 3);
        let text = store.add_text(styled());
        slow.send(()).unwrap();
        let picture = copied.recv().unwrap().unwrap();
        store.finish();
        for file in picture.stored().chain(text.stored()) {
            assert!(Path::new(file).exists(), "{file}");
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_history_comes_back_for_the_same_boot_and_goes_with_the_next() {
        let folder = folder("boot");
        let store = open(&folder, Keep::Boot, "2026-12-24 08:00");
        let mut history = ClipboardHistory::new(0);
        history.push(text("hello"), None, 1);
        store.save(&history);
        assert_eq!(
            open(&folder, Keep::Boot, "2026-12-24 08:00").load().len(),
            1
        );
        let later = open(&folder, Keep::Boot, "2026-12-25 09:00");
        assert!(later.load().is_empty());
        later.tidy(&later.load());
        assert_eq!(
            fs::read_dir(&folder).unwrap().count(),
            0,
            "the old boot's file is gone"
        );
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_history_goes_on_under_a_better_name() {
        let folder = folder("renamed");
        let names = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        let mut history = ClipboardHistory::new(0);
        history.push(text("hello"), None, 1);
        let before = open(&folder, Keep::Boot, "1797908098");
        before.save(&history);
        before.finish();
        let both = names(&["24DF6410-8DEF", "1797908098"]);
        let store = Store::open(&folder, Keep::Boot, &both);
        assert_eq!(store.load().len(), 1);
        history.push(text("again"), None, 2);
        store.save(&history);
        store.finish();
        // The clock was set right, which changes the old name and not the new one.
        let both = names(&["24DF6410-8DEF", "1797908099"]);
        let store = Store::open(&folder, Keep::Boot, &both);
        assert_eq!(store.load().len(), 2);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_session_keeps_nothing() {
        let folder = folder("session");
        let store = open(&folder, Keep::Session, "now");
        let mut history = ClipboardHistory::new(0);
        history.push(text("hello"), None, 1);
        store.save(&history);
        assert!(!folder.exists());
        assert!(store.load().is_empty());
    }

    #[test]
    fn a_picture_is_kept_as_files_until_its_last_entry_is_forgotten() {
        let folder = folder("picture");
        let store = open(&folder, Keep::Forever, "now");
        let content = picture(&store, 3).recv().unwrap().unwrap();
        let ClipContent::Image {
            path, thumbnail, ..
        } = &content
        else {
            panic!("not a picture");
        };
        assert!(Path::new(path).exists() && Path::new(thumbnail).exists());
        let mut history = ClipboardHistory::new(0);
        history.push(content.clone(), None, 1);
        history.push(text("between"), None, 2);
        let picture = [history.get(1).unwrap().clone()];
        store.forget(&picture, history.iter());
        assert!(Path::new(path).exists(), "an entry still shows it");
        history.remove(picture[0].id);
        store.forget(&picture, history.iter());
        assert!(!Path::new(path).exists() && !Path::new(thumbnail).exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn tidying_keeps_the_pictures_that_are_shown() {
        let folder = folder("tidy");
        let store = open(&folder, Keep::Forever, "now");
        let [shown, lost] = [2, 4].map(|side| picture(&store, side).recv().unwrap().unwrap());
        let mut history = ClipboardHistory::new(0);
        history.push(shown.clone(), None, 1);
        store.save(&history);
        store.tidy(&history);
        let exists = |content: &ClipContent| match content {
            ClipContent::Image { path, .. } => Path::new(path).exists(),
            _ => false,
        };
        assert!(exists(&shown) && !exists(&lost));
        assert!(folder.join("forever.json").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
