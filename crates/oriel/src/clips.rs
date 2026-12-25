//! Keeps the clipboard history, and the pictures in it, as files.
//!
//! The history goes in a file named after the way it is kept: one for this
//! boot of the computer, or one for ever. Pictures go next to it, named by
//! what they contain, so the same picture is only kept once.

use oriel_core::{
    clipboard::{ClipContent, ClipboardHistory},
    settings::Keep,
};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// Where the history and its pictures are kept.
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
        fs::create_dir_all(&self.folder)?;
        let text = serde_json::to_string(history).map_err(io::Error::other)?;
        // The old file stays whole until the new one is complete.
        let fresh = file.with_extension("json.new");
        fs::write(&fresh, text)?;
        fs::rename(&fresh, file)
    }

    /// Removes the histories kept in other ways or for other boots, and the
    /// pictures that `history` does not have.
    pub fn tidy(&self, history: &ClipboardHistory) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        let shown: HashSet<&str> = history
            .iter()
            .filter_map(|entry| match &entry.content {
                ClipContent::Image {
                    path, thumbnail, ..
                } => Some([path.as_str(), thumbnail.as_str()]),
                _ => None,
            })
            .flatten()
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
        ClipContent::Text { text: text.into() }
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
}
