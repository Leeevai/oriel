//! Editing text: the cursor and the selection, without any drawing.

use oriel_core::marks;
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
    past: Vec<Change>,
    future: Vec<Change>,
}

/// Something that was replaced.
#[derive(Debug)]
struct Change {
    at: usize,
    removed: String,
    added: String,
    /// How much of both the person sees to. What comes after that only follows from it,
    /// such as the numbers of the next items in a list.
    own: [usize; 2],
}

/// Changes to remember for undoing.
const REMEMBERED: usize = 500;

impl Editor {
    /// An editor with the cursor at the end of `text`.
    pub fn at_end(text: &str) -> Self {
        Self::selecting(text.len(), text.len())
    }

    /// An editor with everything between two positions selected.
    pub fn selecting(anchor: usize, cursor: usize) -> Self {
        Self {
            cursor,
            anchor,
            ..Self::default()
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Both ends of the selection. The cursor is at the second one.
    pub fn ends(&self) -> (usize, usize) {
        (self.anchor, self.cursor)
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

    /// Changes a sign somewhere in the text into another one that is as long. The
    /// cursor stays where it is.
    pub fn change(&mut self, text: &mut String, at: usize, sign: &str) {
        let (cursor, anchor) = (self.cursor, self.anchor);
        self.replace(text, at..at + sign.len(), sign);
        (self.cursor, self.anchor) = (cursor, anchor);
    }

    /// Starts a new line. In a list or a quote, it begins with the same mark as this one,
    /// and the numbers of the items below go up. After an item that says nothing, the list
    /// ends instead.
    pub fn new_line(&mut self, text: &mut String) {
        let selection = self.selection();
        let start = target(text, selection.start, Motion::LineStart);
        let end = target(text, selection.end, Motion::LineEnd);
        let (line, rest) = (&text[start..selection.start], &text[selection.end..end]);
        match mark_of(text, start, line) {
            Some(mark) if mark.length == line.len() && rest.trim().is_empty() => {
                self.replace(text, start + mark.rest..end, "");
            }
            Some(mark) => self.go_on(text, end, &mark.next),
            None => self.insert(text, "\n"),
        }
    }

    /// Starts a new item with a `mark` in a list, on a line that ends at `end`.
    fn go_on(&mut self, text: &mut String, end: usize, mark: &str) {
        let selection = self.selection();
        let below = text.len().min(end + 1);
        let numbers = marks::numbers_after(mark, &text[below..]);
        let last = numbers.last().map_or(0, |(range, _)| below + range.end);
        let end = last.max(selection.end);
        let mut follows = text[selection.end..end].to_owned();
        let before = below - selection.end;
        for (range, number) in numbers.iter().rev() {
            follows.replace_range(before + range.start..before + range.end, number);
        }
        self.replace_along(text, selection, &format!("\n{mark}"), end, &follows);
    }

    /// Deletes the mark of a list or a quote if the cursor is right behind it. Returns
    /// whether it was.
    pub fn delete_mark(&mut self, text: &mut String) -> bool {
        let start = target(text, self.cursor, Motion::LineStart);
        let line = &text[start..self.cursor];
        let behind = |mark: &marks::Start| mark.length == line.len();
        let mark = mark_of(text, start, line).filter(behind);
        let Some(mark) = mark.filter(|_| self.selection().is_empty()) else {
            return false;
        };
        self.replace(text, start + mark.rest..self.cursor, "");
        true
    }

    fn replace(&mut self, text: &mut String, range: Range<usize>, new: &str) {
        let end = range.end;
        self.replace_along(text, range, new, end, "");
    }

    /// The same, but what comes after that, up to `end`, becomes what `follows`.
    fn replace_along(
        &mut self,
        text: &mut String,
        range: Range<usize>,
        new: &str,
        end: usize,
        follows: &str,
    ) {
        let added = [new, follows].concat();
        let removed = text[range.start..end].to_owned();
        text.replace_range(range.start..end, &added);
        self.remember(Change {
            at: range.start,
            removed,
            added,
            own: [range.len(), new.len()],
        });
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

    /// Takes back the last change. Returns whether there was one.
    pub fn undo(&mut self, text: &mut String) -> bool {
        let Some(change) = self.past.pop() else {
            return false;
        };
        if !swap(text, change.at, &change.added, &change.removed) {
            return self.forget();
        }
        self.select(change.at..change.at + change.own[0]);
        self.future.push(change);
        true
    }

    /// Makes a change again that was taken back.
    pub fn redo(&mut self, text: &mut String) -> bool {
        let Some(change) = self.future.pop() else {
            return false;
        };
        if !swap(text, change.at, &change.removed, &change.added) {
            return self.forget();
        }
        self.place(change.at + change.own[1], false);
        self.past.push(change);
        true
    }

    /// Forgets all changes, because the text is another one now.
    fn forget(&mut self) -> bool {
        self.past.clear();
        self.future.clear();
        false
    }

    fn remember(&mut self, change: Change) {
        self.future.clear();
        // Letters typed one after another are taken back together, word by word.
        if let Some(last) = self.past.last_mut() {
            let is_all = last.own[1] == last.added.len();
            let follows = is_all && last.at + last.own[1] == change.at && change.removed.is_empty();
            let letter = change.added.chars().count() == 1 && !change.added.contains('\n');
            let new_word = last.added.ends_with(' ') && change.added != " ";
            if follows && letter && !new_word && !last.added.is_empty() {
                last.added += &change.added;
                last.own[1] = last.added.len();
                return;
            }
        }
        if self.past.len() == REMEMBERED {
            self.past.remove(0);
        }
        self.past.push(change);
    }
}

/// What the `line` that begins at `start` in a text begins with, up to the cursor. In code,
/// that is nothing.
fn mark_of(text: &str, start: usize, line: &str) -> Option<marks::Start> {
    marks::Start::of(line).filter(|_| !marks::is_code(text, start))
}

/// Puts `new` in the place of `old`. Returns whether `old` was there: something
/// else may have changed the text.
fn swap(text: &mut String, at: usize, old: &str, new: &str) -> bool {
    let range = at..at + old.len();
    let there = text.get(range.clone()) == Some(old);
    if there {
        text.replace_range(range, new);
    }
    there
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

    /// Runs `edit` on a text in which `|` marks the cursor and `^` the other
    /// end of the selection, and returns the result in the same form.
    fn after(marked: &str, edit: impl FnOnce(&mut Editor, &mut String)) -> String {
        let mut text = marked.to_owned();
        let anchor = text.find('^').inspect(|at| _ = text.remove(*at));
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
                '^',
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
            after("^abc| d", |editor, text| editor.insert(text, "x")),
            "x| d"
        );
    }

    #[test]
    fn deleting_goes_by_what_people_see() {
        let back = |editor: &mut Editor, text: &mut String| editor.delete(text, Motion::Left);
        assert_eq!(after("family 👨‍👩‍👧|!", back), "family |!");
        assert_eq!(after("cafe\u{301}|", back), "caf|");
        assert_eq!(after("|abc", back), "|abc");
        assert_eq!(after("a^bc|d", back), "a|d");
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
        assert_eq!(after("a^bc|d", go(Motion::Left, false)), "a|bcd");
        assert_eq!(after("a^bc|d", go(Motion::Right, false)), "abc|d");
        assert_eq!(after("a^bc|d", go(Motion::Right, true)), "a^bcd|");
        assert_eq!(after("ab|cd", go(Motion::Start, true)), "|ab^cd");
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
        assert_eq!(after("|say hello there", word(6)), "say ^hello| there");
        assert_eq!(after("|say hello", word(9)), "say ^hello|");
        assert_eq!(after("|", word(0)), "|");
        let line = |at| move |editor: &mut Editor, text: &mut String| editor.select_line(text, at);
        assert_eq!(after("|one\ntwo\nthree", line(5)), "one\n^two|\nthree");
    }

    #[test]
    fn typing_is_taken_back_word_by_word() {
        let mut editor = Editor::default();
        let mut text = String::new();
        for letter in ["h", "i", " ", "y", "o", "u"] {
            editor.insert(&mut text, letter);
        }
        assert!(editor.undo(&mut text));
        assert_eq!(text, "hi ");
        assert!(editor.undo(&mut text));
        assert_eq!(text, "");
        assert!(!editor.undo(&mut text));
        assert!(editor.redo(&mut text) && editor.redo(&mut text));
        assert_eq!(show(&editor, &text), "hi you|");
        assert!(!editor.redo(&mut text));
    }

    #[test]
    fn a_new_line_goes_on_with_a_list() {
        let new_line = Editor::new_line;
        assert_eq!(after("- milk|", new_line), "- milk\n- |");
        assert_eq!(after("- [x] mi|lk", new_line), "- [x] mi\n- [ ] |lk");
        assert_eq!(after("1. one|\n", new_line), "1. one\n2. |\n");
        assert_eq!(after("|- milk", new_line), "\n|- milk");
        assert_eq!(after("text|", new_line), "text\n|");
        assert_eq!(after("- one\n- |", new_line), "- one\n|", "the list ends");
        assert_eq!(after("  - [ ] |  \nend", new_line), "|\nend");
        assert_eq!(after("> so|", new_line), "> so\n> |");
        assert_eq!(after("> - so\n> - |", new_line), "> - so\n> |");
        assert_eq!(after("> |", new_line), "|");
        assert_eq!(after("---|", new_line), "---\n|", "a line is no list");
        assert_eq!(after("```\n- a|", new_line), "```\n- a\n|", "it is code");
    }

    #[test]
    fn numbers_go_up_below_a_new_item() {
        let new_line = Editor::new_line;
        assert_eq!(
            after("1. a|\n2. b\n   c\n3. d\n\n4. e", new_line),
            "1. a\n2. |\n3. b\n   c\n4. d\n\n4. e"
        );
        assert_eq!(
            after("8. ^a| b\n9. é\n10. c", new_line),
            "8. \n9. | b\n10. é\n11. c"
        );
        let other = "1. a|\n1. b";
        assert_eq!(after(other, new_line), "1. a\n2. |\n1. b");

        // All of that is taken back in one step, with the cursor where it was.
        let mut text = String::from("9. ab\n10. c\nd");
        let mut editor = Editor::selecting(4, 4);
        editor.new_line(&mut text);
        assert_eq!(show(&editor, &text), "9. a\n10. |b\n11. c\nd");
        assert!(editor.undo(&mut text));
        assert_eq!(show(&editor, &text), "9. a|b\n10. c\nd");
        assert!(editor.redo(&mut text));
        assert_eq!(show(&editor, &text), "9. a\n10. |b\n11. c\nd");
        // What is typed after the last number is a step of its own.
        editor.place(text.len() - "11. c\nd".len() + 2, false);
        editor.insert(&mut text, "0");
        assert_eq!(text, "9. a\n10. b\n110. c\nd");
        assert!(editor.undo(&mut text));
        assert_eq!(show(&editor, &text), "9. a\n10. b\n11|. c\nd");
    }

    #[test]
    fn a_mark_is_deleted_in_one_step() {
        let delete = |editor: &mut Editor, text: &mut String| _ = editor.delete_mark(text);
        assert_eq!(after("a\n- [ ] |milk", delete), "a\n|milk");
        assert_eq!(after("- |", delete), "|");
        assert_eq!(after("> - |milk", delete), "> |milk");
        for text in ["- m|ilk", "|- milk", "- [|] milk", "text|", "```\n- |a"] {
            assert_eq!(after(text, delete), text);
        }
    }

    #[test]
    fn a_sign_changes_without_the_cursor() {
        let change = |editor: &mut Editor, text: &mut String| editor.change(text, 3, "x");
        assert_eq!(after("- [ ] mi|lk", change), "- [x] mi|lk");
        let back = |editor: &mut Editor, text: &mut String| {
            editor.change(text, 3, "x");
            editor.undo(text);
        };
        assert_eq!(after("- [ ] milk|", back), "- [^ |] milk");
    }

    #[test]
    fn changes_of_another_text_are_forgotten() {
        let mut editor = Editor::default();
        let mut text = String::new();
        editor.insert(&mut text, "searching");
        // Escape empties the field without the editor.
        text.clear();
        editor.fit(&text);
        assert!(!editor.undo(&mut text) && !editor.redo(&mut text));
        assert_eq!(show(&editor, &text), "|");
        editor.insert(&mut text, "é");
        editor.undo(&mut text);
        text.push('ü');
        editor.fit(&text);
        assert!(editor.redo(&mut text), "it still fits in");
        assert_eq!(text, "éü");
    }

    #[test]
    fn undoing_brings_a_selection_back() {
        let mut editor = Editor::selecting(1, 5);
        let mut text = String::from("hello");
        editor.insert(&mut text, "i");
        assert_eq!(text, "hi");
        editor.undo(&mut text);
        assert_eq!(show(&editor, &text), "h^ello|");
        editor.insert(&mut text, "!");
        assert!(
            !editor.redo(&mut text),
            "a new change ends what can be done again"
        );
    }
}
