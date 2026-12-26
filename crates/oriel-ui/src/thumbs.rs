//! Small pictures that are kept on disk. The program reads them once they are shown.

use oriel_draw::Picture;
use std::collections::{HashMap, HashSet, VecDeque};

/// How many stay in memory.
const KEPT: usize = 300;

#[derive(Default)]
pub(crate) struct Thumbs {
    /// Pictures by their paths, or nothing until they have been read. Then, there is still
    /// no picture if that did not work.
    pictures: HashMap<String, Option<Option<Picture>>>,
    /// The paths in the order they came, so that the oldest go first.
    order: VecDeque<String>,
    /// Those that nobody was asked to read yet.
    wanted: Vec<String>,
}

impl Thumbs {
    /// The picture in a file, if there is one. Nothing until that is known.
    pub fn get(&mut self, path: &str) -> Option<Option<&Picture>> {
        if !self.pictures.contains_key(path) {
            self.pictures.insert(path.to_string(), None);
            self.wanted.push(path.to_string());
            self.order.push_back(path.to_string());
            while self.order.len() > KEPT {
                if let Some(oldest) = self.order.pop_front() {
                    self.pictures.remove(&oldest);
                }
            }
        }
        let read = self.pictures.get(path)?.as_ref()?;
        Some(read.as_ref())
    }

    /// The files that somebody has to read now.
    pub fn take_wanted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.wanted)
    }

    /// Takes in a picture that was read, or that there is none, unless it was let go since.
    pub fn take_in(&mut self, path: &str, picture: Option<Picture>) {
        if let Some(place) = self.pictures.get_mut(path) {
            *place = Some(picture);
        }
    }

    /// Whether one was looked for and is still known.
    #[cfg(test)]
    pub fn has(&self, path: &str) -> bool {
        self.pictures.contains_key(path)
    }

    /// Lets go of what is not on the list.
    pub fn keep_only(&mut self, paths: impl Iterator<Item = String>) {
        let kept: HashSet<String> = paths.collect();
        self.pictures.retain(|path, _| kept.contains(path));
        self.order.retain(|path| kept.contains(path));
        self.wanted.retain(|path| kept.contains(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::Pixmap;

    #[test]
    fn a_picture_is_asked_for_once() {
        let mut thumbs = Thumbs::default();
        for path in ["/a.png", "/a.png", "/none.png"] {
            assert!(thumbs.get(path).is_none(), "nobody has read it");
        }
        assert_eq!(thumbs.take_wanted(), ["/a.png", "/none.png"]);
        thumbs.take_in("/a.png", Some(Picture::new(Pixmap::new(4, 4))));
        thumbs.take_in("/none.png", None);
        let picture = thumbs.get("/a.png").flatten().unwrap();
        assert_eq!(picture.pixels().width(), 4);
        assert!(thumbs.get("/none.png").is_some_and(|none| none.is_none()));
        assert!(thumbs.take_wanted().is_empty());
    }

    #[test]
    fn what_was_let_go_does_not_come_back() {
        let mut thumbs = Thumbs::default();
        thumbs.get("/a.png");
        thumbs.get("/b.png");
        thumbs.keep_only(["/b.png".to_string()].into_iter());
        assert_eq!(thumbs.take_wanted(), ["/b.png"]);
        thumbs.take_in("/a.png", None);
        assert!(!thumbs.has("/a.png") && thumbs.has("/b.png"));
        for number in 0..KEPT {
            thumbs.get(&number.to_string());
        }
        assert!(!thumbs.has("/b.png") && thumbs.pictures.len() == KEPT);
    }
}
