//! Editing text: the cursor and the selection, without any drawing.

use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Somewhere the cursor can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// To the previous character, as people see it.
    Left,
    Right,
    /// To the start of the word, or of the previous one.
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    /// To the start of the text.
    Start,
    End,
}

/// The cursor in a text that is kept somewhere else. Positions are byte offsets.
#[derive(Debug, Default)]
pub struct Editor {
    cursor: usize,
    /// The other end of the selection. The same as the cursor if there is none.
    anchor: usize,
}

impl Editor {
    /// An editor with the cursor at the end of `text`.
    pub fn at_end(text: &str) -> Self {
        Self::selecting(text.len(), text.len())
    }

    /// An editor with everything between two positions selected.
    pub fn selecting(anchor: usize, cursor: usize) -> Self {
        Self { cursor, anchor }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    /// Makes sure that all positions are inside `text`, in case something else changed it.
    pub fn fit(&mut self, text: &str) {
        for at in [&mut self.cursor, &mut self.anchor] {
            *at = (*at).min(text.len());
            while !text.is_char_boundary(*at) {
                *at -= 1;
            }
        }
    }

    /// Puts the cursor somewhere. With `select`, everything on the way is selected.
    pub fn place(&mut self, at: usize, select: bool) {
        self.cursor = at;
        if !select {
            self.anchor = at;
        }
    }

    /// Selects a part of the text.
    pub fn select(&mut self, range: Range<usize>) {
        (self.anchor, self.cursor) = (range.start, range.end);
    }

    /// Moves the cursor.
    pub fn go(&mut self, text: &str, motion: Motion, select: bool) {
        let selection = self.selection();
        let to = match motion {
            // Without Shift, the arrow keys go to the end of a selection first.
            Motion::Left if !select && !selection.is_empty() => selection.start,
            Motion::Right if !select && !selection.is_empty() => selection.end,
            _ => target(text, self.cursor, motion),
        };
        self.place(to, select);
    }

    /// Types `new` in place of the selection.
    pub fn insert(&mut self, text: &mut String, new: &str) {
        self.replace(text, self.selection(), new);
    }

    /// Deletes the selection, or everything up to where `motion` leads.
    pub fn delete(&mut self, text: &mut String, motion: Motion) {
        let mut range = self.selection();
        if range.is_empty() {
            let to = target(text, self.cursor, motion);
            range = self.cursor.min(to)..self.cursor.max(to);
        }
        if !range.is_empty() {
            self.replace(text, range, "");
        }
    }

    fn replace(&mut self, text: &mut String, range: Range<usize>, new: &str) {
        text.replace_range(range.clone(), new);
        self.place(range.start + new.len(), false);
    }

    /// Selects the word at a position, or the space between two words.
    pub fn select_word(&mut self, text: &str, at: usize) {
        let mut words = text
            .split_word_bound_indices()
            .map(|(from, word)| from..from + word.len());
        let last = text.len();
        if let Some(word) = words.find(|word| word.contains(&at) || word.end == last) {
            self.select(word);
        }
    }

    /// Selects the line at a position.
    pub fn select_line(&mut self, text: &str, at: usize) {
        self.select(target(text, at, Motion::LineStart)..target(text, at, Motion::LineEnd));
    }
}

/// Where a motion leads from a position.
fn target(text: &str, from: usize, motion: Motion) -> usize {
    let (before, after) = text.split_at(from);
    match motion {
        Motion::Left => from - before.graphemes(true).next_back().map_or(0, str::len),
        Motion::Right => from + after.graphemes(true).next().map_or(0, str::len),
        Motion::WordLeft => {
            let mut words = before.split_word_bound_indices().rev();
            words
                .find(|(_, word)| !word.trim().is_empty())
                .map_or(0, |(at, _)| at)
        }
        Motion::WordRight => {
            let mut words = after.split_word_bound_indices();
            let word = words.find(|(_, word)| !word.trim().is_empty());
            word.map_or(text.len(), |(at, word)| from + at + word.len())
        }
        Motion::LineStart => before.rfind('\n').map_or(0, |at| at + 1),
        Motion::LineEnd => after.find('\n').map_or(text.len(), |at| from + at),
        Motion::Start => 0,
        Motion::End => text.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `edit` on a text in which `|` marks the cursor and `[` the other
    /// end of the selection, and returns the result in the same form.
    fn after(marked: &str, edit: impl FnOnce(&mut Editor, &mut String)) -> String {
        let mut text = marked.to_owned();
        let anchor = text.find('[').inspect(|at| _ = text.remove(*at));
        let cursor = text.find('|').inspect(|at| _ = text.remove(*at)).unwrap();
        let mut editor = Editor::selecting(anchor.unwrap_or(cursor), cursor);
        edit(&mut editor, &mut text);
        show(&editor, &text)
    }

    fn show(editor: &Editor, text: &str) -> String {
        let mut shown = text.to_owned();
        shown.insert(editor.cursor, '|');
        if editor.anchor != editor.cursor {
            shown.insert(
                editor.anchor + usize::from(editor.anchor > editor.cursor),
                '[',
            );
        }
        shown
    }

    #[test]
    fn typing_replaces_the_selection() {
        assert_eq!(
            after("ab|c", |editor, text| editor.insert(text, "é")),
            "abé|c"
        );
        assert_eq!(
            after("[abc| d", |editor, text| editor.insert(text, "x")),
            "x| d"
        );
    }

    #[test]
    fn deleting_goes_by_what_people_see() {
        let back = |editor: &mut Editor, text: &mut String| editor.delete(text, Motion::Left);
        assert_eq!(after("family 👨‍👩‍👧|!", back), "family |!");
        assert_eq!(after("cafe\u{301}|", back), "caf|");
        assert_eq!(after("|abc", back), "|abc");
        assert_eq!(after("a[bc|d", back), "a|d");
        let forward = |editor: &mut Editor, text: &mut String| editor.delete(text, Motion::Right);
        assert_eq!(after("a|bc", forward), "a|c");
    }

    #[test]
    fn arrows_leave_a_selection_at_its_end() {
        let go = |motion, select| {
            move |editor: &mut Editor, text: &mut String| {
                editor.go(text, motion, select);
            }
        };
        assert_eq!(after("a[bc|d", go(Motion::Left, false)), "a|bcd");
        assert_eq!(after("a[bc|d", go(Motion::Right, false)), "abc|d");
        assert_eq!(after("a[bc|d", go(Motion::Right, true)), "a[bcd|");
        assert_eq!(after("ab|cd", go(Motion::Start, true)), "|ab[cd");
        assert_eq!(after("ab|cd", go(Motion::End, false)), "abcd|");
    }

    #[test]
    fn positions_stay_inside_a_text_that_changed() {
        let mut editor = Editor::selecting(2, 9);
        editor.fit("aé");
        assert_eq!((editor.cursor, editor.anchor), (3, 1));
    }

    #[test]
    fn moves_by_words_and_lines() {
        let go = |motion| {
            move |editor: &mut Editor, text: &mut String| {
                editor.go(text, motion, false);
            }
        };
        assert_eq!(
            after("one two  |three", go(Motion::WordLeft)),
            "one |two  three"
        );
        assert_eq!(
            after("one|  two three", go(Motion::WordRight)),
            "one  two| three"
        );
        assert_eq!(
            after("one\ntw|o\nthree", go(Motion::LineStart)),
            "one\n|two\nthree"
        );
        assert_eq!(
            after("one\ntw|o\nthree", go(Motion::LineEnd)),
            "one\ntwo|\nthree"
        );
        assert_eq!(after("  |", go(Motion::WordLeft)), "|  ");
    }

    #[test]
    fn a_double_click_selects_a_word() {
        let word = |at| move |editor: &mut Editor, text: &mut String| editor.select_word(text, at);
        assert_eq!(after("|say hello there", word(6)), "say [hello| there");
        assert_eq!(after("|say hello", word(9)), "say [hello|");
        assert_eq!(after("|", word(0)), "|");
        let line = |at| move |editor: &mut Editor, text: &mut String| editor.select_line(text, at);
        assert_eq!(after("|one\ntwo\nthree", line(5)), "one\n[two|\nthree");
    }
}
