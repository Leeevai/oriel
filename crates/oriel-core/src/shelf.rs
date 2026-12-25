//! The file shelf: files dropped on the notch, waiting to be shared or dragged out.

use serde::{Deserialize, Serialize};

use crate::paths::file_name;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    pub id: u64,
    pub path: String,
    pub name: String,
    /// Size in bytes, `0` for folders and unknown files.
    pub size: u64,
    pub is_dir: bool,
    /// Unix milliseconds when the file was dropped.
    pub added: u64,
}

/// Files on the shelf, oldest first.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shelf {
    items: Vec<ShelfItem>,
    next_id: u64,
    max_items: usize,
}

impl Shelf {
    /// A shelf holding at most `max_items` files (at least one).
    pub fn new(max_items: usize) -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
            max_items: max_items.max(1),
        }
    }

    /// Adds a file. Returns `None` when the path is already on the shelf.
    /// When the shelf is full the oldest file makes room.
    pub fn add(&mut self, path: &str, size: u64, is_dir: bool, now: u64) -> Option<u64> {
        if path.is_empty() || self.items.iter().any(|i| i.path == path) {
            return None;
        }
        while self.items.len() >= self.max_items {
            self.items.remove(0);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(ShelfItem {
            id,
            path: path.to_string(),
            name: file_name(path),
            size,
            is_dir,
            added: now,
        });
        Some(id)
    }

    pub fn remove(&mut self, id: u64) -> Option<ShelfItem> {
        let index = self.items.iter().position(|i| i.id == id)?;
        Some(self.items.remove(index))
    }

    /// Takes off what is at some paths.
    pub fn remove_paths(&mut self, paths: &[String]) {
        self.items.retain(|item| !paths.contains(&item.path));
    }

    pub fn clear(&mut self) -> Vec<ShelfItem> {
        std::mem::take(&mut self.items)
    }

    pub fn items(&self) -> &[ShelfItem] {
        &self.items
    }

    pub fn paths(&self) -> Vec<String> {
        self.items.iter().map(|i| i.path.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn max_items(&self) -> usize {
        self.max_items
    }

    pub fn set_max_items(&mut self, max_items: usize) {
        self.max_items = max_items.max(1);
        while self.items.len() > self.max_items {
            self.items.remove(0);
        }
    }

    /// Total size of everything on the shelf in bytes.
    pub fn total_size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_names_files_and_rejects_duplicates() {
        let mut shelf = Shelf::new(10);
        assert_eq!(shelf.add("/tmp/report.pdf", 10, false, 1), Some(1));
        assert_eq!(shelf.add("/tmp/report.pdf", 10, false, 2), None);
        assert_eq!(shelf.add("", 0, false, 2), None);
        assert_eq!(shelf.items()[0].name, "report.pdf");
        assert_eq!(shelf.len(), 1);
        assert_eq!(shelf.total_size(), 10);
    }

    #[test]
    fn full_shelf_drops_the_oldest() {
        let mut shelf = Shelf::new(2);
        shelf.add("/a", 1, false, 1);
        shelf.add("/b", 1, false, 2);
        shelf.add("/c", 1, false, 3);
        assert_eq!(shelf.paths(), vec!["/b", "/c"]);
        shelf.set_max_items(1);
        assert_eq!(shelf.paths(), vec!["/c"]);
        assert_eq!(Shelf::new(0).max_items(), 1);
    }

    #[test]
    fn remove_and_clear() {
        let mut shelf = Shelf::new(5);
        let id = shelf.add("/a", 1, false, 1).unwrap();
        shelf.add("/b", 2, true, 2);
        assert!(shelf.remove(id).is_some());
        assert!(shelf.remove(id).is_none());
        assert_eq!(shelf.len(), 1);
        let cleared = shelf.clear();
        assert_eq!(cleared.len(), 1);
        assert!(cleared[0].is_dir);
        assert!(shelf.is_empty());
    }

    #[test]
    fn ids_keep_increasing() {
        let mut shelf = Shelf::new(5);
        let first = shelf.add("/a", 1, false, 1).unwrap();
        shelf.clear();
        let second = shelf.add("/a", 1, false, 1).unwrap();
        assert!(second > first);
    }
}
