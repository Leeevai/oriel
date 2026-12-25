//! Small pictures kept on disk, decoded when they are first shown.

use oriel_draw::Picture;
use std::collections::{HashMap, VecDeque};

/// How many stay decoded.
const KEPT: usize = 300;
/// The longest side a small picture is kept at, in pixels.
const SIDE: usize = 96;

#[derive(Default)]
pub(crate) struct Thumbs {
    pictures: HashMap<String, Option<Picture>>,
    /// The paths in the order they came, so that the oldest go first.
    order: VecDeque<String>,
}

impl Thumbs {
    /// The picture in a file, if it can be read and decoded.
    pub fn get(&mut self, path: &str) -> Option<&Picture> {
        if !self.pictures.contains_key(path) {
            let picture = std::fs::read(path)
                .ok()
                .and_then(|bytes| Picture::decode(&bytes, SIDE));
            self.pictures.insert(path.to_string(), picture);
            self.order.push_back(path.to_string());
            while self.order.len() > KEPT {
                if let Some(oldest) = self.order.pop_front() {
                    self.pictures.remove(&oldest);
                }
            }
        }
        self.pictures.get(path).and_then(Option::as_ref)
    }

    /// Whether one was looked for and is still known.
    #[cfg(test)]
    pub fn has(&self, path: &str) -> bool {
        self.pictures.contains_key(path)
    }

    /// Lets go of what is not on the list.
    pub fn keep_only(&mut self, paths: impl Iterator<Item = String>) {
        let wanted: std::collections::HashSet<String> = paths.collect();
        self.pictures.retain(|path, _| wanted.contains(path));
        self.order.retain(|path| wanted.contains(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_nothing_and_is_not_read_again() {
        let mut thumbs = Thumbs::default();
        assert!(thumbs.get("/nonexistent/picture.png").is_none());
        assert_eq!(thumbs.pictures.len(), 1, "the answer is kept");
        thumbs.keep_only(std::iter::empty());
        assert!(thumbs.pictures.is_empty());
    }

    #[test]
    fn a_real_picture_is_decoded_once() {
        let folder = std::env::temp_dir().join(format!("oriel-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("dot.png");
        let pixmap = oriel_draw::Pixmap::from_pixels(4, 4, vec![0xff00_ff00; 16]);
        std::fs::write(&path, pixmap.to_png()).unwrap();
        let mut thumbs = Thumbs::default();
        let picture = thumbs.get(path.to_str().unwrap()).unwrap();
        assert_eq!(picture.pixels().width(), 4);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(
            thumbs.get(path.to_str().unwrap()).is_some(),
            "still there once decoded"
        );
    }
}
