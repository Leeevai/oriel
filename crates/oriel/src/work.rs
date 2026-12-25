//! Where somebody works, for a panel that goes along from screen to screen.

/// Where somebody was when they were looked for last. The numbers are those of displays.
#[derive(Default)]
pub struct Work {
    /// Where the window in front was.
    front: Option<usize>,
    /// Where the pointer was.
    pointer: Option<usize>,
}

impl Work {
    /// Takes in where they are now. Says which display that is, unless neither the window
    /// in front nor the pointer went to another one.
    pub fn look(&mut self, front: Option<usize>, pointer: Option<usize>) -> Option<usize> {
        let before = std::mem::replace(self, Self { front, pointer });
        let other = |now: Option<usize>, before| now.filter(|_| now != before);
        other(front, before.front).or(other(pointer, before.pointer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_moved_last_is_followed() {
        let mut work = Work::default();
        assert_eq!(work.look(None, None), None, "nobody knows");
        assert_eq!(
            work.look(Some(0), Some(1)),
            Some(0),
            "that is where they type"
        );
        assert_eq!(work.look(Some(0), Some(1)), None);
        assert_eq!(
            work.look(Some(0), Some(0)),
            Some(0),
            "the pointer came back"
        );
        assert_eq!(work.look(Some(0), Some(1)), Some(1));
        assert_eq!(work.look(Some(1), Some(1)), Some(1), "so did a window");
        assert_eq!(work.look(None, Some(1)), None, "nothing is in front");
        assert_eq!(work.look(Some(1), None), Some(1));
    }
}
