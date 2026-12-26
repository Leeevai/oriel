//! Clipboard history: entries, deduplication, pinning and search.
//!
//! The history keeps entries in memory, newest first. Images and the formatting
//! of text are stored as files; the history only keeps where they are, so that an
//! unbounded history stays cheap.

use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::{
    kind::{Group, Kind},
    paths::file_name,
};

/// What a clipboard entry holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClipContent {
    Text {
        text: String,
        /// Path of the stored file with its formatting, if it had any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        styles: Option<String>,
    },
    Image {
        width: u32,
        height: u32,
        /// Size of the stored image file in bytes.
        size: u64,
        /// Path of the stored image file.
        path: String,
        /// Path of a small copy, at most a hundred pixels on its longest side.
        thumbnail: String,
        /// Hash of the raw image bytes, computed by whoever stored the file.
        digest: u64,
    },
    Files {
        paths: Vec<String>,
    },
}

impl ClipContent {
    /// Text without formatting.
    pub fn plain(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            styles: None,
        }
    }

    /// The stored files that belong to it.
    pub fn stored(&self) -> impl Iterator<Item = &str> {
        let files = match self {
            Self::Text { styles, .. } => [styles.as_ref(), None],
            Self::Image {
                path, thumbnail, ..
            } => [Some(path), Some(thumbnail)],
            Self::Files { .. } => [None, None],
        };
        files.into_iter().flatten().map(String::as_str)
    }

    /// A stable hash used to detect duplicates. Text is the same whatever its
    /// formatting.
    pub fn digest(&self) -> u64 {
        match self {
            ClipContent::Text { text, .. } => {
                let mut hasher = DefaultHasher::new();
                "text".hash(&mut hasher);
                text.hash(&mut hasher);
                hasher.finish()
            }
            ClipContent::Image { digest, .. } => *digest,
            ClipContent::Files { paths } => {
                let mut hasher = DefaultHasher::new();
                "files".hash(&mut hasher);
                paths.hash(&mut hasher);
                hasher.finish()
            }
        }
    }

    /// A short, single-line description for lists.
    pub fn preview(&self, max_chars: usize) -> String {
        match self {
            ClipContent::Text { text, .. } => {
                // Only as far as it is needed: this can be megabytes of text.
                let words = text.split_whitespace();
                let spaced = words.flat_map(|word| std::iter::once(' ').chain(word.chars()));
                let mut chars = spaced.skip(1);
                let mut out: String = chars.by_ref().take(max_chars).collect();
                if chars.next().is_some() {
                    out.push('…');
                }
                out
            }
            ClipContent::Image { width, height, .. } => format!("Image {width}×{height}"),
            ClipContent::Files { paths } => match paths.as_slice() {
                [] => "No files".to_string(),
                [one] => file_name(one),
                many => format!("{} files", many.len()),
            },
        }
    }

    /// Whether the content is empty and should not be recorded.
    pub fn is_empty(&self) -> bool {
        match self {
            ClipContent::Text { text, .. } => text.trim().is_empty(),
            ClipContent::Image { width, height, .. } => *width == 0 || *height == 0,
            ClipContent::Files { paths } => paths.is_empty(),
        }
    }

    /// Whether a word in lower case is somewhere in it.
    fn has(&self, word: &str) -> bool {
        match self {
            ClipContent::Text { text, .. } => has_word(text, word),
            ClipContent::Image { .. } => "image picture".contains(word),
            ClipContent::Files { paths } => paths.iter().any(|path| has_word(path, word)),
        }
    }
}

/// Whether a word in lower case is somewhere in a text, however it is written there.
/// This goes through everything that was ever copied, so it does not make a copy of
/// each text first.
fn has_word(text: &str, word: &str) -> bool {
    if !word.is_ascii() {
        return text.to_lowercase().contains(word);
    }
    let (text, word) = (text.as_bytes(), word.as_bytes());
    let Some((first, rest)) = word.split_first() else {
        return true;
    };
    memchr::memchr2_iter(*first, first.to_ascii_uppercase(), text).any(|at| {
        let behind = &text[at + 1..];
        let same = behind.get(..rest.len());
        same.is_some_and(|same| same.eq_ignore_ascii_case(rest))
    })
}

/// One item in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub id: u64,
    pub content: ClipContent,
    /// Unix milliseconds when the entry was first captured.
    pub created: u64,
    /// Unix milliseconds when the entry was last captured or copied back.
    pub last_used: u64,
    pub pinned: bool,
    /// Whether the application it came from marked it as a secret, such as a password.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// Application the content came from, when known.
    pub source_app: Option<String>,
    pub preview: String,
    #[serde(skip)]
    pub digest: u64,
    /// What it is. This is found out again when a history is read.
    #[serde(skip)]
    pub kind: Kind,
}

/// Number of characters kept in previews.
pub const PREVIEW_CHARS: usize = 160;

/// Newest-first clipboard history with optional size cap.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardHistory {
    entries: VecDeque<ClipEntry>,
    next_id: u64,
    /// Maximum number of unpinned entries kept; `0` means unlimited.
    max_entries: usize,
    #[serde(skip)]
    revision: u64,
    /// What went because there was no more room.
    #[serde(skip)]
    dropped: Vec<ClipEntry>,
}

/// A number that no history has had before.
fn new_revision() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What happened when content was pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    /// A new entry was created.
    Added(u64),
    /// An existing entry with the same content moved to the front.
    Refreshed(u64),
    /// The content was empty and ignored.
    Ignored,
}

impl ClipboardHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            next_id: 1,
            max_entries,
            revision: new_revision(),
            dropped: Vec::new(),
        }
    }

    /// A number that changes whenever the entries do. No two histories share it,
    /// so what was worked out for one is never taken for another.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Records `content`, deduplicating against existing entries.
    pub fn push(&mut self, content: ClipContent, source_app: Option<String>, now: u64) -> Push {
        if content.is_empty() {
            return Push::Ignored;
        }
        self.revision = new_revision();
        let digest = content.digest();
        if let Some(index) = self.entries.iter().position(|e| e.digest == digest) {
            let mut entry = self.entries.remove(index).expect("index from position");
            // It may have another formatting now.
            entry.content = content;
            entry.last_used = now;
            if entry.source_app.is_none() {
                entry.source_app = source_app;
            }
            let id = entry.id;
            self.entries.push_front(entry);
            return Push::Refreshed(id);
        }
        let id = self.next_id;
        self.next_id += 1;
        let preview = content.preview(PREVIEW_CHARS);
        let kind = Kind::of(&content);
        self.entries.push_front(ClipEntry {
            id,
            kind,
            content,
            created: now,
            last_used: now,
            pinned: false,
            secret: false,
            source_app,
            preview,
            digest,
        });
        self.trim();
        Push::Added(id)
    }

    /// Drops the oldest unpinned entries beyond the cap.
    fn trim(&mut self) {
        if self.max_entries == 0 {
            return;
        }
        let mut unpinned = self.entries.iter().filter(|e| !e.pinned).count();
        while unpinned > self.max_entries {
            if let Some(index) = self.entries.iter().rposition(|e| !e.pinned) {
                self.dropped.extend(self.entries.remove(index));
                unpinned -= 1;
            } else {
                break;
            }
        }
    }

    /// Changes the cap and trims if needed.
    pub fn set_max_entries(&mut self, max_entries: usize) {
        self.max_entries = max_entries;
        self.revision = new_revision();
        self.trim();
    }

    /// The entries that made room for others since the last time.
    pub fn take_dropped(&mut self) -> Vec<ClipEntry> {
        std::mem::take(&mut self.dropped)
    }

    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub fn get(&self, id: u64) -> Option<&ClipEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Marks an entry as used now and moves it to the front.
    pub fn touch(&mut self, id: u64, now: u64) -> bool {
        let Some(index) = self.entries.iter().position(|e| e.id == id) else {
            return false;
        };
        let mut entry = self.entries.remove(index).expect("index from position");
        entry.last_used = now;
        self.entries.push_front(entry);
        self.revision = new_revision();
        true
    }

    pub fn remove(&mut self, id: u64) -> Option<ClipEntry> {
        let index = self.entries.iter().position(|e| e.id == id)?;
        self.revision = new_revision();
        self.entries.remove(index)
    }

    /// Puts entries back that were taken out, newest first, each to where it was. What
    /// was copied again meanwhile is there already.
    pub fn restore(&mut self, mut gone: Vec<ClipEntry>) {
        self.revision = new_revision();
        let there = self.entries.iter().enumerate();
        let there: HashMap<u64, usize> = there.map(|(at, entry)| (entry.digest, at)).collect();
        gone.retain(|entry| {
            let known = there.get(&entry.digest);
            if let Some(&at) = known {
                self.entries[at].pinned |= entry.pinned;
            }
            known.is_none()
        });
        let age = |entry: &ClipEntry| (entry.last_used, entry.id);
        let mut gone = gone.into_iter().peekable();
        for entry in std::mem::take(&mut self.entries) {
            while let Some(newer) = gone.next_if(|other| age(other) > age(&entry)) {
                self.entries.push_back(newer);
            }
            self.entries.push_back(entry);
        }
        self.entries.extend(gone);
        self.trim();
    }

    /// Remembers that an entry is a secret.
    pub fn mark_secret(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.secret = true;
        }
    }

    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(entry) => {
                entry.pinned = pinned;
                self.revision = new_revision();
                self.trim();
                true
            }
            None => false,
        }
    }

    /// Removes every entry, or every unpinned entry when `keep_pinned` is set.
    /// Returns the removed entries so their files can be deleted.
    pub fn clear(&mut self, keep_pinned: bool) -> Vec<ClipEntry> {
        self.revision = new_revision();
        if keep_pinned {
            let (kept, removed): (Vec<_>, Vec<_>) = self.entries.drain(..).partition(|e| e.pinned);
            self.entries = kept.into();
            removed
        } else {
            self.entries.drain(..).collect()
        }
    }

    /// Entries newest first; with `pinned_first`, pinned entries come before the rest.
    pub fn entries(&self, pinned_first: bool) -> Vec<&ClipEntry> {
        let mut out: Vec<&ClipEntry> = self.entries.iter().collect();
        if pinned_first {
            out.sort_by_key(|e| !e.pinned);
        }
        out
    }

    /// Finds entries that have every word of `query` in their content or in the
    /// name of the app they came from, and that belong to `group` if there is one.
    /// Returns where they are, for [`at`](Self::at), newest first.
    pub fn find(&self, query: &str, group: Option<Group>, pinned_first: bool) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.entries.len()).collect();
        if let Some(group) = group {
            found.retain(|&index| self.entries[index].kind.group() == group);
        }
        self.narrow(&mut found, query);
        if pinned_first {
            found.sort_by_key(|&index| !self.entries[index].pinned);
        }
        found
    }

    /// Leaves only what has every word of `query` in it. While somebody types a word,
    /// only what had the letters before can have the next one too.
    pub fn narrow(&self, found: &mut Vec<usize>, query: &str) {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        found.retain(|&index| {
            let Some(entry) = self.entries.get(index) else {
                return false;
            };
            let app = entry.source_app.as_deref().unwrap_or_default();
            let mut words = words.iter();
            words.all(|word| has_word(app, word) || entry.content.has(word))
        });
    }

    /// The entry at a place, which is only good until the history changes.
    pub fn at(&self, index: usize) -> Option<&ClipEntry> {
        self.entries.get(index)
    }

    /// The groups that have at least one entry.
    pub fn groups(&self) -> Vec<Group> {
        let has = |group: &Group| {
            self.entries
                .iter()
                .any(|entry| entry.kind.group() == *group)
        };
        Group::ALL.into_iter().filter(has).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ClipEntry> {
        self.entries.iter()
    }

    /// Works out what is not stored, after a history was read.
    pub fn rehash(&mut self) {
        self.revision = new_revision();
        for entry in &mut self.entries {
            entry.digest = entry.content.digest();
            entry.kind = Kind::of(&entry.content);
        }
        let max_id = self.entries.iter().map(|e| e.id).max().unwrap_or(0);
        if self.next_id <= max_id {
            self.next_id = max_id + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> ClipContent {
        ClipContent::plain(s)
    }

    fn files(paths: &[&str]) -> ClipContent {
        ClipContent::Files {
            paths: paths.iter().map(|p| p.to_string()).collect(),
        }
    }

    fn image(digest: u64) -> ClipContent {
        ClipContent::Image {
            width: 10,
            height: 20,
            size: 100,
            path: format!("/tmp/{digest}.png"),
            thumbnail: "/tmp/thumbs/1.png".into(),
            digest,
        }
    }

    #[test]
    fn push_adds_newest_first() {
        let mut h = ClipboardHistory::new(0);
        assert_eq!(h.push(text("one"), None, 1), Push::Added(1));
        assert_eq!(h.push(text("two"), None, 2), Push::Added(2));
        let ids: Vec<u64> = h.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![2, 1]);
    }

    #[test]
    fn push_ignores_empty_content() {
        let mut h = ClipboardHistory::new(0);
        assert_eq!(h.push(text("   \n"), None, 1), Push::Ignored);
        assert_eq!(h.push(files(&[]), None, 1), Push::Ignored);
        assert!(h.is_empty());
    }

    #[test]
    fn duplicates_move_to_front_and_keep_their_id() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("one"), None, 1);
        h.push(text("two"), None, 2);
        assert_eq!(
            h.push(text("one"), Some("Notes".into()), 3),
            Push::Refreshed(1)
        );
        let front = h.iter().next().unwrap();
        assert_eq!(front.id, 1);
        assert_eq!(front.created, 1);
        assert_eq!(front.last_used, 3);
        assert_eq!(front.source_app.as_deref(), Some("Notes"));
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn the_same_text_has_the_formatting_of_its_last_copy() {
        let styled = |styles: &str| ClipContent::Text {
            text: "one".into(),
            styles: Some(styles.into()),
        };
        let mut h = ClipboardHistory::new(0);
        h.push(styled("/tmp/1.styles"), None, 1);
        assert_eq!(h.push(styled("/tmp/2.styles"), None, 2), Push::Refreshed(1));
        let stored = |h: &ClipboardHistory| -> Vec<String> {
            let entry = h.iter().next().unwrap();
            entry.content.stored().map(str::to_owned).collect()
        };
        assert_eq!(stored(&h), ["/tmp/2.styles"]);
        assert_eq!(h.push(text("one"), None, 3), Push::Refreshed(1));
        assert!(stored(&h).is_empty());
        assert_eq!(image(7).stored().count(), 2);
    }

    #[test]
    fn images_deduplicate_by_digest() {
        let mut h = ClipboardHistory::new(0);
        assert_eq!(h.push(image(7), None, 1), Push::Added(1));
        assert_eq!(h.push(image(7), None, 2), Push::Refreshed(1));
        assert_eq!(h.push(image(8), None, 3), Push::Added(2));
    }

    #[test]
    fn cap_drops_oldest_unpinned() {
        let mut h = ClipboardHistory::new(2);
        h.push(text("a"), None, 1);
        h.push(text("b"), None, 2);
        h.push(text("c"), None, 3);
        let previews: Vec<&str> = h.iter().map(|e| e.preview.as_str()).collect();
        assert_eq!(previews, vec!["c", "b"]);
        h.set_max_entries(1);
        let dropped = h.take_dropped();
        let dropped: Vec<&str> = dropped.iter().map(|e| e.preview.as_str()).collect();
        assert_eq!(
            dropped,
            vec!["a", "b"],
            "somebody may have to clean up after them"
        );
        assert!(h.take_dropped().is_empty());
    }

    #[test]
    fn pinned_entries_survive_the_cap() {
        let mut h = ClipboardHistory::new(2);
        h.push(text("a"), None, 1);
        assert!(h.set_pinned(1, true));
        h.push(text("b"), None, 2);
        h.push(text("c"), None, 3);
        h.push(text("d"), None, 4);
        let previews: Vec<&str> = h.iter().map(|e| e.preview.as_str()).collect();
        assert_eq!(previews, vec!["d", "c", "a"]);
    }

    #[test]
    fn unlimited_history_keeps_everything() {
        let mut h = ClipboardHistory::new(0);
        for i in 0..1000 {
            h.push(text(&format!("entry {i}")), None, i);
        }
        assert_eq!(h.len(), 1000);
        h.set_max_entries(10);
        assert_eq!(h.len(), 10);
    }

    #[test]
    fn remove_and_get() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("a"), None, 1);
        assert!(h.get(1).is_some());
        assert!(h.remove(1).is_some());
        assert!(h.get(1).is_none());
        assert!(h.remove(1).is_none());
        assert!(!h.set_pinned(1, true));
    }

    #[test]
    fn touch_moves_to_front() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("a"), None, 1);
        h.push(text("b"), None, 2);
        assert!(h.touch(1, 9));
        assert_eq!(h.iter().next().unwrap().id, 1);
        assert_eq!(h.get(1).unwrap().last_used, 9);
        assert!(!h.touch(42, 9));
    }

    #[test]
    fn every_change_gives_a_new_number() {
        let mut h = ClipboardHistory::new(0);
        let mut last = h.revision();
        let mut changed =
            |h: &ClipboardHistory| std::mem::replace(&mut last, h.revision()) != h.revision();
        assert_ne!(ClipboardHistory::new(0).revision(), h.revision());
        h.push(text("a"), None, 1);
        assert!(changed(&h));
        h.push(text(" "), None, 1);
        assert!(!changed(&h), "nothing was added");
        h.push(text("a"), None, 2);
        assert!(changed(&h), "it moved to the front");
        h.touch(1, 3);
        assert!(changed(&h));
        h.set_pinned(1, true);
        assert!(changed(&h));
        h.remove(7);
        assert!(!changed(&h), "there is no such entry");
        h.remove(1);
        assert!(changed(&h));
        h.clear(false);
        assert!(changed(&h));
    }

    #[test]
    fn clear_can_keep_pinned() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("a"), None, 1);
        h.push(text("b"), None, 2);
        h.set_pinned(2, true);
        let removed = h.clear(true);
        assert_eq!(removed.len(), 1);
        assert_eq!(h.len(), 1);
        assert_eq!(h.clear(false).len(), 1);
        assert!(h.is_empty());
    }

    #[test]
    fn what_was_taken_out_goes_back_to_where_it_was() {
        let mut h = ClipboardHistory::new(0);
        for (time, name) in ["a", "b", "c", "d"].iter().enumerate() {
            h.push(text(name), None, time as u64);
        }
        let before = h.clone();
        let names = |h: &ClipboardHistory| -> String {
            h.iter().map(|entry| entry.preview.as_str()).collect()
        };
        for id in 1..=4 {
            let gone = h.remove(id).unwrap();
            h.restore(vec![gone]);
            assert_eq!(names(&h), "dcba", "{id}");
        }
        h.set_pinned(2, true);
        let gone = h.clear(true);
        h.push(text("e"), None, 9);
        h.restore(gone);
        assert_eq!(names(&h), "edcba");
        assert_ne!(h.revision(), before.revision());
    }

    #[test]
    fn what_was_copied_again_is_not_there_twice() {
        let mut h = ClipboardHistory::new(2);
        h.push(text("a"), None, 1);
        h.set_pinned(1, true);
        let gone = h.remove(1).unwrap();
        h.push(text("a"), None, 2);
        h.restore(vec![gone]);
        assert_eq!(h.len(), 1);
        assert!(h.iter().all(|entry| entry.pinned && entry.id == 2));
        // The limit counts here too.
        h.push(text("b"), None, 3);
        let gone = h.remove(3).unwrap();
        h.push(text("c"), None, 4);
        h.push(text("d"), None, 5);
        h.restore(vec![gone]);
        assert_eq!((h.len(), h.get(3).is_none()), (3, true));
    }

    #[test]
    fn only_secrets_are_written_as_secrets() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("a"), None, 1);
        assert!(!serde_json::to_string(&h).unwrap().contains("secret"));
        h.mark_secret(1);
        let again = serde_json::to_string(&h).unwrap();
        let again: ClipboardHistory = serde_json::from_str(&again).unwrap();
        assert!(again.get(1).is_some_and(|entry| entry.secret));
    }

    #[test]
    fn entries_can_put_pinned_first() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("a"), None, 1);
        h.push(text("b"), None, 2);
        h.push(text("c"), None, 3);
        h.set_pinned(1, true);
        let plain: Vec<u64> = h.entries(false).iter().map(|e| e.id).collect();
        assert_eq!(plain, vec![3, 2, 1]);
        let pinned: Vec<u64> = h.entries(true).iter().map(|e| e.id).collect();
        assert_eq!(pinned, vec![1, 3, 2]);
    }

    #[test]
    fn words_are_found_in_any_order_and_case_and_in_the_name_of_the_app() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("Hello World"), Some("Safari".into()), 1);
        h.push(files(&["/Users/me/Report.PDF"]), None, 2);
        h.push(image(1), None, 3);
        for (query, found) in [
            ("world", vec![2]),
            ("report", vec![1]),
            ("safari", vec![2]),
            ("IMAGE", vec![0]),
            ("nothing", vec![]),
            ("  ", vec![0, 1, 2]),
            ("world hello", vec![2]),
            ("safari hello", vec![2]),
            ("hello report", vec![]),
        ] {
            assert_eq!(h.find(query, None, false), found, "{query:?}");
        }
        assert_eq!(h.at(1).unwrap().id, 2);
        assert!(h.at(3).is_none());
    }

    #[test]
    fn words_are_found_however_they_are_written() {
        for (text, word, there) in [
            ("The LANTERN", "lantern", true),
            ("llama", "lama", true),
            ("lante", "lantern", false),
            ("anything", "", true),
            ("", "a", false),
            ("ÜBERFAHRT um acht", "überfahrt", true),
            ("ÜBERFAHRT um acht", "acht", true),
            ("überfahrt", "uber", false),
        ] {
            assert_eq!(has_word(text, word), there, "{word:?} in {text:?}");
        }
    }

    #[test]
    fn one_kind_of_thing_can_be_looked_for() {
        let mut h = ClipboardHistory::new(0);
        h.push(text("https://example.org/boats"), None, 1);
        h.push(text("two boats"), None, 2);
        h.push(files(&["/boats.txt"]), None, 3);
        h.set_pinned(1, true);
        assert_eq!(h.find("boats", Some(Group::Links), true), [2]);
        assert_eq!(h.find("boats", Some(Group::Text), true), [1]);
        assert_eq!(h.find("boats", None, true), [2, 0, 1], "pinned first");
        assert!(h.find("", Some(Group::Code), true).is_empty());
        let mut found = h.find("boa", None, true);
        h.narrow(&mut found, "boats");
        assert_eq!(found, [2, 0, 1], "the order stays");
        assert_eq!(h.groups(), [Group::Text, Group::Links, Group::Files]);
    }

    #[test]
    fn previews_are_short_single_lines() {
        let long = "word ".repeat(100);
        let content = text(&long);
        let preview = content.preview(PREVIEW_CHARS);
        assert!(preview.ends_with('…'));
        assert_eq!(preview.chars().count(), PREVIEW_CHARS + 1);
        assert_eq!(text("a\n\n  b\tc").preview(10), "a b c");
        assert_eq!(image(1).preview(10), "Image 10×20");
        assert_eq!(files(&["/a/b/c.txt"]).preview(10), "c.txt");
        assert_eq!(files(&["C:\\x\\y.doc"]).preview(10), "y.doc");
        assert_eq!(files(&["/a", "/b"]).preview(10), "2 files");
    }

    #[test]
    fn serialization_round_trips_and_rehashes() {
        let mut h = ClipboardHistory::new(5);
        h.push(text("a"), None, 1);
        h.push(files(&["/x"]), None, 2);
        let json = serde_json::to_string(&h).unwrap();
        let mut back: ClipboardHistory = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back.iter().next().unwrap().digest, 0);
        back.rehash();
        assert_eq!(back.iter().next().unwrap().kind, Kind::Files);
        assert_eq!(back.push(text("a"), None, 3), Push::Refreshed(1));
        assert_eq!(back.push(text("b"), None, 4), Push::Added(3));
    }
}
