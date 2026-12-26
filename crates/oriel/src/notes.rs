//! The folder with the notes.

use crate::disk::Disk;
use oriel_core::notes::{Note, Notes, is_note};
use oriel_platform::{Message, Proxy, Trash};
use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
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
}

impl Folder {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            disk: Disk::default(),
            lost: Arc::default(),
        }
    }

    /// Goes to another folder.
    pub fn leave_for(&mut self, path: PathBuf) {
        // What happens to notes of the old one is of no use for these.
        (self.path, self.lost) = (path, Arc::default());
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
    /// [`Message::NotesLost`].
    pub fn save(&self, notes: &mut Notes, proxy: &Proxy) {
        for note in notes.take_unsaved() {
            let path = self.path.join(&note.file);
            let (all, proxy) = (self.lost.clone(), proxy.clone());
            let lost = move || {
                let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
                all.push(note.file);
                proxy.send(Message::NotesLost);
            };
            self.disk.write(&path, note.text, lost);
        }
    }

    /// Has what could not be written count as changed again. Returns whether there was any.
    pub fn take_back(&self, notes: &mut Notes) -> bool {
        let mut lost = self.lost.lock().unwrap_or_else(PoisonError::into_inner);
        for file in lost.drain(..) {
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
        // What is no proper text would be damaged by writing it back.
        let text = fs::read_to_string(folder.join(&file)).ok()?;
        Some(Note {
            file,
            text: text.replace("\r\n", "\n"),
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
