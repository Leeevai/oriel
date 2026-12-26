//! The folder with the notes.

use crate::{disk::Disk, files};
use oriel_core::notes::{Note, Notes, is_note};
use oriel_platform::{Message, Proxy, Trash};
use std::{
    cmp::Reverse,
    collections::HashMap,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::UNIX_EPOCH,
};

/// How many notes are read: those that were changed last.
const MOST: usize = 500;
/// Larger files are not shown, in bytes.
const LARGEST: u64 = 256 * 1024;

/// Where the notes are. Whatever is done there happens one after the other, and nobody
/// waits for it, because the folder may be a slow one.
pub struct Folder {
    path: PathBuf,
    disk: Disk,
    /// The notes that could not be written.
    lost: Arc<Mutex<Vec<String>>>,
    /// A digest of what was written last to each file.
    written: Arc<Mutex<HashMap<String, u64>>>,
}

impl Folder {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            disk: Disk::default(),
            lost: Arc::default(),
            written: Arc::default(),
        }
    }

    /// Goes to another folder.
    pub fn leave_for(&mut self, path: PathBuf) {
        // What happens to notes of the old one is of no use for these.
        (self.path, self.lost, self.written) = (path, Arc::default(), Arc::default());
    }

    pub fn is_at(&self, path: &Path) -> bool {
        self.path == path
    }

    /// Reads the notes, which come as [`Message::Notes`].
    pub fn find(&self, notes: &mut Notes, proxy: Proxy) {
        notes.expect_files();
        let folder = self.path.clone();
        self.disk.meanwhile(move || {
            let notes = read(&folder);
            proxy.send(Message::Notes { folder, notes });
        });
    }

    /// Writes the notes that were changed. If that does not work, there comes a
    /// [`Message::NotesLost`], and a [`Message::NoteKept`] if another program had changed
    /// one of them, too.
    pub fn save(&self, notes: &mut Notes, proxy: &Proxy) {
        for Note { file, text, .. } in notes.take_unsaved() {
            let path = self.path.join(&file);
            let before = notes.before(&file).map(str::to_owned);
            let (lost, written) = (self.lost.clone(), self.written.clone());
            let proxy = proxy.clone();
            self.disk.change(&path.clone(), move || {
                let last = lock(&written).get(&file).copied();
                let is_known = |found: &str| {
                    before.as_deref() == Some(found)
                        || last == Some(files::digest(found.as_bytes()))
                        || found == text
                };
                let kept = keep_other(&path, is_known);
                match kept.and_then(|kept| files::write(&path, &text).map(|()| kept)) {
                    Ok(kept) => {
                        lock(&written).insert(file, files::digest(text.as_bytes()));
                        if kept {
                            proxy.send(Message::NoteKept);
                        }
                    }
                    Err(error) => {
                        eprintln!("oriel: could not write {}: {error}", path.display());
                        lock(&lost).push(file);
                        proxy.send(Message::NotesLost);
                    }
                }
            });
        }
    }

    /// Has what could not be written count as changed again. Returns whether there was any.
    pub fn take_back(&self, notes: &mut Notes) -> bool {
        for file in lock(&self.lost).drain(..) {
            notes.keep_unsaved(&file);
        }
        notes.has_unsaved()
    }

    /// Says when everything up to now is written, for another program that wants to read a
    /// note.
    pub fn show(&self, file: &str, reveal: bool, proxy: Proxy) {
        let path = self.path.join(file).to_string_lossy().into_owned();
        self.disk
            .meanwhile(move || proxy.send(Message::NoteReady { path, reveal }));
    }

    pub fn delete(&self, file: &str, trash: Trash) {
        let path = self.path.join(file);
        self.disk.later(move || {
            // One that has only just begun has no file yet.
            if path.exists()
                && let Err(error) = trash(&path.to_string_lossy())
            {
                eprintln!("oriel: could not delete {}: {error}", path.display());
            }
        });
    }

    /// Waits until everything is written.
    pub fn finish(&self) {
        self.disk.finish();
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the file of a note says. What is no proper text is an error, since writing it back
/// would damage it.
fn text_of(path: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}

/// Makes a note of its own out of what another program wrote into `path`, before something
/// else is written there. That is anything that is not `known`. Returns whether there was
/// something.
fn keep_other(path: &Path, is_known: impl Fn(&str) -> bool) -> io::Result<bool> {
    match text_of(path) {
        Ok(text) if is_known(&text) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) if error.kind() != io::ErrorKind::InvalidData => return Err(error),
        _ => {}
    }
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    // Names cannot be of any length.
    let start: String = part(path.file_stem()).chars().take(50).collect();
    let kind = part(path.extension());
    let names = (1..).map(|count| match count {
        1 => format!("{start} (other version).{kind}"),
        _ => format!("{start} (other version {count}).{kind}"),
    });
    let mut places = names.map(|name| path.with_file_name(name));
    let free = places.find(|place| !place.exists()).unwrap_or_default();
    fs::copy(path, free)?;
    Ok(true)
}

fn read(folder: &Path) -> Vec<Note> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let known = files.filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        let about = fs::metadata(file.path()).ok()?;
        let since = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        let wanted = is_note(&name) && about.is_file() && about.len() <= LARGEST;
        wanted.then_some((since.as_millis() as u64, name))
    });
    let mut known: Vec<_> = known.collect();
    known.sort_by_key(|(changed, _)| Reverse(*changed));
    known.truncate(MOST);
    let notes = known.into_iter().filter_map(|(changed, file)| {
        let text = text_of(&folder.join(&file)).ok()?;
        Some(Note {
            file,
            text,
            changed,
        })
    });
    notes.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    /// A folder with a name of its own, which is not there yet, and what it says.
    fn folder(name: &str) -> (Folder, Proxy, Receiver<Message>) {
        let name = format!("oriel-notes-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::remove_dir_all(&path).ok();
        fs::remove_file(&path).ok();
        let (post, said) = channel();
        let proxy = Proxy::new(move |message| post.send(message).unwrap());
        (Folder::new(path), proxy, said)
    }

    #[test]
    fn notes_are_files_in_a_folder() {
        let (folder, proxy, _said) = folder("files");
        let path = folder.path.clone();
        assert!(read(&path).is_empty(), "there is no folder yet");
        let mut notes = Notes::default();
        notes.write("one.md", "first".into(), 5);
        folder.save(&mut notes, &proxy);
        folder.finish();
        assert!(!folder.take_back(&mut notes));
        fs::write(path.join("two.txt"), "a\r\nb").unwrap();
        fs::write(path.join("picture.png"), "no text").unwrap();
        fs::write(path.join("broken.txt"), [0xff, 0xfe, 0x00]).unwrap();
        fs::create_dir(path.join("folder.md")).unwrap();
        let mut found = read(&path);
        found.sort_by(|a, b| a.file.cmp(&b.file));
        let texts: Vec<_> = found.iter().map(|note| note.text.as_str()).collect();
        assert_eq!(texts, ["first", "a\nb"]);
        assert!(found[0].changed > 1_700_000_000_000, "it is a new file");
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn what_could_not_be_written_is_tried_again() {
        let (folder, proxy, said) = folder("failing");
        let path = folder.path.clone();
        // A file is where the folder should be.
        fs::write(&path, "in the way").unwrap();
        let mut notes = Notes::default();
        notes.write("one.md", "text".into(), 5);
        folder.save(&mut notes, &proxy);
        folder.finish();
        assert!(matches!(said.try_recv(), Ok(Message::NotesLost)));
        assert!(folder.take_back(&mut notes));
        fs::remove_file(&path).unwrap();
        folder.save(&mut notes, &proxy);
        assert!(!folder.take_back(&mut notes));
        assert_eq!(fs::read_to_string(path.join("one.md")).unwrap(), "text");
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn what_another_program_wrote_into_a_note_is_not_written_over() {
        let (folder, proxy, said) = folder("others");
        let path = folder.path.clone();
        fs::create_dir(&path).unwrap();
        let file = path.join("a.md");
        fs::write(&file, "one\r\ntwo").unwrap();
        let mut notes = Notes::default();
        notes.expect_files();
        notes.take_in(read(&path));
        let mut save = |text: &str| {
            notes.write("a.md", text.into(), 5);
            folder.save(&mut notes, &proxy);
            folder.finish();
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
            matches!(said.try_recv(), Ok(Message::NoteKept))
        };
        // Lines may end in another way, and what it wrote itself is nothing new.
        assert!(!save("one\ntwo, three"));
        assert!(!save("one\ntwo, three, four"));
        for text in ["from a phone", "from the phone again"] {
            fs::write(&file, text).unwrap();
            assert!(save(&format!("typed after {text}")));
        }
        fs::write(&file, [0xff, 0xfe]).unwrap();
        assert!(save("typed after a picture"));
        fs::remove_file(&file).unwrap();
        assert!(!save("typed after it was deleted"));
        let says = |name: &str| fs::read(path.join(name)).unwrap();
        assert_eq!(says("a (other version).md"), b"from a phone");
        assert_eq!(says("a (other version 2).md"), b"from the phone again");
        assert_eq!(says("a (other version 3).md"), [0xff, 0xfe]);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 4);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_note_is_read_opened_and_deleted_as_it_was_written_last() {
        let (folder, proxy, said) = folder("order");
        let path = folder.path.clone();
        let mut notes = Notes::default();
        let go = folder.disk.hold(true);
        for text in ["one", "one and two"] {
            notes.write("a.md", text.into(), 5);
            folder.save(&mut notes, &proxy);
        }
        folder.find(&mut notes, proxy.clone());
        folder.show("a.md", false, proxy.clone());
        notes.write("b.md", "text".into(), 6);
        folder.save(&mut notes, &proxy);
        notes.remove("b.md");
        let trash: Trash = |path| fs::remove_file(path).map_err(|error| error.to_string());
        folder.delete("b.md", trash);
        go.send(()).unwrap();
        let next = || {
            said.recv_timeout(std::time::Duration::from_secs(20))
                .unwrap()
        };
        let Message::Notes {
            folder: from,
            notes,
        } = next()
        else {
            panic!("they are read first");
        };
        assert!(folder.is_at(&from));
        assert_eq!(notes[0].text, "one and two");
        let Message::NoteReady { path: ready, .. } = next() else {
            panic!("then the note is opened");
        };
        assert_eq!(Path::new(&ready), path.join("a.md"));
        folder.finish();
        assert!(path.join("a.md").exists() && !path.join("b.md").exists());
        fs::remove_dir_all(path).unwrap();
    }
}
