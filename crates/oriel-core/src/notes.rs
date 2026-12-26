//! Notes, each of them in a text file of its own.

use crate::marks::{Fences, plain};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap},
};

/// How much of a line is looked at to say what a note is about.
const SHOWN: usize = 300;

/// One note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The name of its file.
    pub file: String,
    pub text: String,
    /// When it was changed last, in milliseconds since 1970.
    pub changed: u64,
}

impl Note {
    /// The first line that says something.
    pub fn title(&self) -> String {
        self.lines().next().unwrap_or_else(|| "Empty note".into())
    }

    /// The line after that. Empty if there is none.
    pub fn more(&self) -> String {
        self.lines().nth(1).unwrap_or_default()
    }

    /// The lines with something on them, without their marks.
    fn lines(&self) -> impl Iterator<Item = String> {
        let mut fences = Fences::default();
        let lines = self.text.lines().map(move |line| {
            let block = fences.next(line);
            let end = line.char_indices().nth(SHOWN).map(|(at, _)| at);
            plain(&line[..end.unwrap_or(line.len())], block)
        });
        lines.filter(|line| !line.is_empty())
    }
}

/// How many words a text has.
pub fn words(text: &str) -> usize {
    let words = text.split_whitespace();
    words
        .filter(|word| word.contains(char::is_alphanumeric))
        .count()
}

/// All notes, the one that was changed last comes first.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    list: Vec<Note>,
    /// The files of notes that were changed here since they were written.
    unsaved: BTreeSet<String>,
    /// What the files of notes said before those were changed here.
    before: HashMap<String, String>,
    /// Whether the files were read.
    known: bool,
    /// How often they are being read right now, and the files of notes for which that may
    /// come too late, since they were changed or removed here.
    expected: u32,
    newer: BTreeSet<String>,
}

impl Notes {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Note> {
        self.list.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether the files were read, so that these are all notes there are.
    pub fn are_known(&self) -> bool {
        self.known
    }

    pub fn get(&self, file: &str) -> Option<&Note> {
        self.list.iter().find(|note| note.file == file)
    }

    /// Changes the text of a note, or makes a new one if there is some text.
    pub fn write(&mut self, file: &str, text: String, now: u64) {
        match self.list.iter_mut().find(|note| note.file == file) {
            Some(note) if note.text == text => return,
            Some(note) => {
                let old = std::mem::replace(&mut note.text, text);
                self.before.entry(file.into()).or_insert(old);
                note.changed = now;
            }
            None if text.trim().is_empty() => return,
            None => self.list.push(Note {
                file: file.into(),
                text,
                changed: now,
            }),
        }
        self.unsaved.insert(file.into());
        self.touch(file);
        self.sort();
    }

    /// Takes a note out of the list.
    pub fn remove(&mut self, file: &str) -> Option<Note> {
        self.unsaved.remove(file);
        self.touch(file);
        let at = self.list.iter().position(|note| note.file == file)?;
        Some(self.list.remove(at))
    }

    /// Somebody begins to read the files, and [`Self::take_in`] gets what is in them.
    pub fn expect_files(&mut self) {
        self.expected += 1;
        self.newer.extend(self.unsaved.iter().cloned());
    }

    fn touch(&mut self, file: &str) {
        if self.expected > 0 {
            self.newer.insert(file.into());
        }
    }

    /// Takes in what was in the files. What was changed here since they began to be read,
    /// or is not written yet, stays as it is.
    pub fn take_in(&mut self, files: Vec<Note>) {
        let stays =
            |note: &Note| self.unsaved.contains(&note.file) || self.newer.contains(&note.file);
        self.list.retain(|note| stays(note));
        self.list
            .extend(files.into_iter().filter(|note| !stays(note)));
        self.before
            .retain(|file, _| self.unsaved.contains(file) || self.newer.contains(file));
        self.expected = self.expected.saturating_sub(1);
        if self.expected == 0 {
            self.newer.clear();
        }
        self.known = true;
        self.sort();
    }

    /// Whether something has to be written.
    pub fn has_unsaved(&self) -> bool {
        !self.unsaved.is_empty()
    }

    /// The notes that have to be written. They count as written from now on.
    pub fn take_unsaved(&mut self) -> Vec<Note> {
        let unsaved = std::mem::take(&mut self.unsaved);
        let list = self.list.iter();
        list.filter(|note| unsaved.contains(&note.file))
            .cloned()
            .collect()
    }

    /// What the file of a note said before the note was changed here, if there was one.
    pub fn before(&self, file: &str) -> Option<&str> {
        self.before.get(file).map(String::as_str)
    }

    /// Has a note written again, because that did not work.
    pub fn keep_unsaved(&mut self, file: &str) {
        if self.get(file).is_some() {
            self.unsaved.insert(file.into());
        }
    }

    /// The name of a file for a new note that begins like `start`.
    pub fn new_file(&self, start: &str) -> String {
        let name = |count: u32| match count {
            1 => format!("{start}.md"),
            _ => format!("{start} {count}.md"),
        };
        let mut names = (1..).map(name);
        names
            .find(|name| self.get(name).is_none())
            .unwrap_or_default()
    }

    fn sort(&mut self) {
        self.list
            .sort_by(|a, b| (Reverse(a.changed), &a.file).cmp(&(Reverse(b.changed), &b.file)));
    }
}

/// Whether a file with this name is a note.
pub fn is_note(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    let known = matches!(kind.as_deref(), Some("md" | "txt" | "markdown" | "text"));
    known && !name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(file: &str, text: &str, changed: u64) -> Note {
        Note {
            file: file.into(),
            text: text.into(),
            changed,
        }
    }

    fn files(notes: &Notes) -> Vec<&str> {
        notes.iter().map(|note| note.file.as_str()).collect()
    }

    #[test]
    fn the_first_lines_say_what_a_note_is_about() {
        let shopping = note("a.md", "\n# Shopping\n\n- [ ] Milk, 2 l\n- [x] Tea\n", 0);
        assert_eq!(shopping.title(), "Shopping");
        assert_eq!(shopping.more(), "Milk, 2 l");
        assert_eq!(words(&shopping.text), 6);
        let empty = note("b.md", " \n ---\n", 0);
        assert_eq!(empty.title() + &empty.more(), "Empty note");
        assert_eq!(words(&empty.text), 0);
        assert_eq!(note("c.md", "- 5 apples", 0).title(), "5 apples");
        let code = note(
            "d.md",
            "```rust\nlet *a = 1;\n```\n> **So** [it](https://a.org) is",
            0,
        );
        assert_eq!(code.title(), "let *a = 1;");
        assert_eq!(code.more(), "So it is");
    }

    #[test]
    fn what_changed_last_comes_first() {
        let mut notes = Notes::default();
        notes.write("a.md", "one".into(), 10);
        notes.write("b.md", "two".into(), 20);
        assert_eq!(files(&notes), ["b.md", "a.md"]);
        notes.write("a.md", "more".into(), 30);
        assert_eq!(files(&notes), ["a.md", "b.md"]);
        notes.write("b.md", "two".into(), 40);
        notes.write("c.md", " \n".into(), 40);
        assert_eq!(files(&notes), ["a.md", "b.md"], "nothing has changed");
        assert_eq!(notes.remove("a.md").unwrap().text, "more");
        assert_eq!(notes.remove("a.md"), None);
        assert_eq!(files(&notes), ["b.md"]);
    }

    #[test]
    fn unsaved_text_is_not_lost_when_files_are_read() {
        let mut notes = Notes::default();
        notes.write("a.md", "typed".into(), 10);
        notes.write("gone.md", "was written".into(), 5);
        assert_eq!(notes.take_unsaved().len(), 2);
        assert!(!notes.has_unsaved());
        notes.write("a.md", "typed again".into(), 20);
        let found = vec![note("a.md", "typed", 10), note("c.md", "new", 15)];
        assert!(!notes.are_known());
        notes.take_in(found);
        assert!(notes.are_known());
        assert_eq!(files(&notes), ["a.md", "c.md"]);
        assert_eq!(notes.get("a.md").unwrap().text, "typed again");
        let unsaved = notes.take_unsaved();
        assert_eq!(unsaved, [note("a.md", "typed again", 20)]);
        notes.keep_unsaved("a.md");
        notes.keep_unsaved("nothing.md");
        assert_eq!(notes.take_unsaved().len(), 1);
    }

    #[test]
    fn what_changes_while_files_are_read_is_newer() {
        let mut notes = Notes::default();
        let old = || {
            ["a.md", "b.md", "c.md"]
                .map(|file| note(file, "old", 5))
                .to_vec()
        };
        notes.take_in(old());
        notes.expect_files();
        notes.expect_files();
        notes.write("a.md", "typed".into(), 10);
        notes.remove("b.md");
        assert_eq!(
            notes.take_unsaved().len(),
            1,
            "it is on its way to the disk"
        );
        for _ in 0..2 {
            notes.take_in(old());
            assert_eq!(files(&notes), ["a.md", "c.md"]);
            assert_eq!(notes.get("a.md").unwrap().text, "typed");
        }
        // The next time, another program may have changed it.
        notes.take_in(old());
        assert_eq!(files(&notes), ["a.md", "b.md", "c.md"]);
        assert_eq!(notes.get("a.md").unwrap().text, "old");
    }

    #[test]
    fn it_is_known_what_a_file_said_before() {
        let mut notes = Notes::default();
        notes.take_in(vec![note("a.md", "old", 5)]);
        assert_eq!(notes.before("a.md"), None, "nobody changed it");
        notes.write("a.md", "older".into(), 10);
        notes.take_unsaved();
        notes.write("a.md", "older still".into(), 11);
        assert_eq!(notes.before("a.md"), Some("old"));
        // What was read while somebody typed was not taken in.
        notes.expect_files();
        notes.take_in(vec![note("a.md", "from a phone", 12)]);
        assert_eq!(notes.before("a.md"), Some("old"));
        notes.take_unsaved();
        notes.take_in(vec![note("a.md", "from a phone", 12)]);
        notes.write("a.md", "from a phone, too".into(), 13);
        assert_eq!(notes.before("a.md"), Some("from a phone"));
        notes.write("new.md", "text".into(), 14);
        assert_eq!(notes.before("new.md"), None, "there is no file yet");
    }

    #[test]
    fn new_files_have_names_of_their_own() {
        let mut notes = Notes::default();
        assert_eq!(notes.new_file("2026-12-25"), "2026-12-25.md");
        notes.write("2026-12-25.md", "one".into(), 0);
        notes.write("2026-12-25 2.md", "two".into(), 0);
        assert_eq!(notes.new_file("2026-12-25"), "2026-12-25 3.md");
    }

    #[test]
    fn only_text_files_are_notes() {
        for name in ["a.md", "B.TXT", "two words.markdown"] {
            assert!(is_note(name), "{name}");
        }
        for name in [".hidden.md", "photo.png", "md", "a.md.new", ""] {
            assert!(!is_note(name), "{name}");
        }
    }
}
