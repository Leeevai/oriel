//! Keeps the clipboard history, and the pictures in it, as files.
//!
//! The history goes in a file named after the way it is kept: one for this
//! boot of the computer, or one for ever. Pictures go next to it, named by
//! what they contain, so the same picture is only kept once. So does the
//! formatting of text, named by the text.

use crate::files;
use oriel_core::{
    clipboard::{ClipContent, ClipEntry, ClipboardHistory},
    settings::Keep,
};
use oriel_draw::Picture;
use oriel_platform::Text;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// The longest side of the small copy of a picture, in pixels.
const THUMB_SIDE: usize = 100;

/// Where the history and its pictures are kept.
#[derive(Clone)]
pub struct Store {
    folder: PathBuf,
    /// The file of the history, or none when it is not kept past this run.
    file: Option<PathBuf>,
}

impl Store {
    /// A store that keeps nothing, for before the program knows where to keep things.
    pub fn nowhere() -> Self {
        Self {
            folder: PathBuf::new(),
            file: None,
        }
    }

    /// A store in `folder`, kept as `keep` says. `boot` names this start of the computer.
    pub fn open(folder: &Path, keep: Keep, boot: &str) -> Self {
        let file = match keep {
            Keep::Session => None,
            Keep::Boot => Some(folder.join(format!("boot-{}.json", safe(boot)))),
            Keep::Forever => Some(folder.join("forever.json")),
        };
        Self {
            folder: folder.to_path_buf(),
            file,
        }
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

    /// Writes the history, if it is kept at all.
    pub fn save(&self, history: &ClipboardHistory) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let text = serde_json::to_string(history).map_err(io::Error::other)?;
        files::write(file, &text)
    }

    /// Removes the histories kept in other ways or for other boots, and the files
    /// that `history` does not have.
    pub fn tidy(&self, history: &ClipboardHistory) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        let shown: HashSet<&str> = history
            .iter()
            .flat_map(|entry| entry.content.stored())
            .collect();
        for entry in entries.flatten() {
            let path = entry.path();
            let keep = if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                self.file.as_ref() == Some(&path)
            } else {
                shown.contains(path.to_string_lossy().as_ref())
            };
            if !keep {
                fs::remove_file(&path).ok();
            }
        }
    }

    /// Keeps the formatting of text as a file, if it has any.
    pub fn add_text(&self, text: Text) -> ClipContent {
        let path = self.folder.join(format!(
            "{:016x}.styles",
            files::digest(text.plain.as_bytes())
        ));
        let styles = if text.styled.is_empty() {
            // There may be some from an earlier copy.
            fs::remove_file(&path).ok();
            None
        } else {
            let written = write_styles(&path, &text.styled);
            written
                .inspect_err(|error| eprintln!("oriel: could not keep the formatting: {error}"))
                .is_ok()
                .then(|| path.to_string_lossy().into_owned())
        };
        ClipContent::Text {
            text: text.plain,
            styles,
        }
    }

    /// The formatting that a file has, in each of its types.
    pub fn styles(&self, path: &str) -> Vec<(String, Vec<u8>)> {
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

    /// Keeps a picture, and a small copy of it, as files.
    pub fn add_image(&self, png: &[u8], width: u32, height: u32) -> io::Result<ClipContent> {
        files::make_folder(&self.folder)?;
        let digest = files::digest(png);
        let path = self.folder.join(format!("{digest:016x}.png"));
        let thumbnail = self.folder.join(format!("{digest:016x}.thumb.png"));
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
        for file in files {
            fs::remove_file(file).ok();
        }
    }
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

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("oriel-clips-{}-{name}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        folder
    }

    fn text(text: &str) -> ClipContent {
        ClipContent::plain(text)
    }

    #[test]
    fn the_history_comes_back_for_the_same_boot_and_goes_with_the_next() {
        let folder = folder("boot");
        let store = Store::open(&folder, Keep::Boot, "2026-12-24 08:00");
        let mut history = ClipboardHistory::new(0);
        history.push(text("hello"), None, 1);
        store.save(&history).unwrap();
        assert_eq!(
            Store::open(&folder, Keep::Boot, "2026-12-24 08:00")
                .load()
                .len(),
            1
        );
        let later = Store::open(&folder, Keep::Boot, "2026-12-25 09:00");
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
    fn a_session_keeps_nothing() {
        let folder = folder("session");
        let store = Store::open(&folder, Keep::Session, "now");
        let mut history = ClipboardHistory::new(0);
        history.push(text("hello"), None, 1);
        store.save(&history).unwrap();
        assert!(!folder.exists());
        assert!(store.load().is_empty());
    }

    #[test]
    fn a_picture_is_kept_as_files_until_its_last_entry_is_forgotten() {
        let folder = folder("picture");
        let store = Store::open(&folder, Keep::Forever, "now");
        let png = oriel_draw::Pixmap::new(3, 2).to_png();
        let content = store.add_image(&png, 3, 2).unwrap();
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
        let store = Store::open(&folder, Keep::Forever, "now");
        let shown = store
            .add_image(&oriel_draw::Pixmap::new(2, 2).to_png(), 2, 2)
            .unwrap();
        let lost = store
            .add_image(&oriel_draw::Pixmap::new(4, 4).to_png(), 4, 4)
            .unwrap();
        let mut history = ClipboardHistory::new(0);
        history.push(shown.clone(), None, 1);
        store.save(&history).unwrap();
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
