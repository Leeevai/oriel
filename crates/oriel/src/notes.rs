//! The folder with the notes.

use crate::files;
use oriel_core::notes::{Note, Notes, is_note};
use oriel_platform::{Message, Proxy};
use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// How many notes are read: those that were changed last.
const MOST: usize = 500;
/// Larger files are not shown, in bytes.
const LARGEST: u64 = 256 * 1024;

/// Reads the notes on another thread, because the folder may be a slow one.
pub fn find(folder: PathBuf, proxy: Proxy) {
    std::thread::Builder::new()
        .name("notes".into())
        .spawn(move || proxy.send(Message::Notes(read(&folder))))
        .ok();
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

/// Writes the notes that were changed. Returns whether all of them could be.
pub fn save(folder: &Path, notes: &mut Notes) -> bool {
    for note in notes.take_unsaved() {
        let path = folder.join(&note.file);
        if let Err(error) = files::write(&path, &note.text) {
            eprintln!("oriel: could not write {}: {error}", path.display());
            notes.keep_unsaved(&note.file);
        }
    }
    !notes.has_unsaved()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("oriel-notes-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::remove_dir_all(&folder).ok();
        folder
    }

    #[test]
    fn notes_are_files_in_a_folder() {
        let folder = folder("files");
        assert!(read(&folder).is_empty(), "there is no folder yet");
        let mut notes = Notes::default();
        notes.write("one.md", "first".into(), 5);
        assert!(save(&folder, &mut notes));
        fs::write(folder.join("two.txt"), "a\r\nb").unwrap();
        fs::write(folder.join("picture.png"), "no text").unwrap();
        fs::write(folder.join("broken.txt"), [0xff, 0xfe, 0x00]).unwrap();
        fs::create_dir(folder.join("folder.md")).unwrap();
        let mut found = read(&folder);
        found.sort_by(|a, b| a.file.cmp(&b.file));
        let texts: Vec<_> = found.iter().map(|note| note.text.as_str()).collect();
        assert_eq!(texts, ["first", "a\nb"]);
        assert!(found[0].changed > 1_700_000_000_000, "it is a new file");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_could_not_be_written_is_tried_again() {
        let folder = folder("failing");
        // A file is where the folder should be.
        fs::write(&folder, "in the way").unwrap();
        let mut notes = Notes::default();
        notes.write("one.md", "text".into(), 5);
        assert!(!save(&folder, &mut notes));
        fs::remove_file(&folder).unwrap();
        assert!(save(&folder, &mut notes));
        assert_eq!(fs::read_to_string(folder.join("one.md")).unwrap(), "text");
        fs::remove_dir_all(folder).unwrap();
    }
}
