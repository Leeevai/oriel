//! The marks that people type into notes: for headings, lists and boxes to tick.
//!
//! They are those of Markdown, so that notes look right in other programs too.

use std::ops::Range;

/// What a part of a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The signs before a heading.
    Sign,
    Heading,
    /// The sign before an item of a list.
    Bullet,
    /// A box to tick, with the sign before it.
    Box {
        ticked: bool,
    },
    /// What was ticked.
    Done,
}

/// A part of a text that a mark says something about. It is on one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub kind: Kind,
    /// Where it is, in bytes.
    pub range: Range<usize>,
}

/// Finds the parts that are not plain text, from the first to the last.
pub fn parts(text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let mut add = |kind, range: Range<usize>| {
            if !range.is_empty() {
                let range = start + range.start..start + range.end;
                parts.push(Part { kind, range });
            }
        };
        let end = line.trim_end().len();
        let indent = line.len() - line.trim_start().len();
        if let Some(signs) = heading(line) {
            add(Kind::Sign, 0..signs);
            add(Kind::Heading, signs..end.max(signs));
        } else if let Some(mark) = Mark::of(line) {
            match mark.ticked {
                Some(ticked) => {
                    add(Kind::Box { ticked }, indent..mark.length);
                    if ticked {
                        add(Kind::Done, mark.length..end.max(mark.length));
                    }
                }
                None if mark.number.is_none() => add(Kind::Bullet, indent..mark.length),
                None => {}
            }
        }
        start += line.len();
    }
    parts
}

/// What the items of lists begin with, each from the start of its line.
pub fn signs(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let lines = text.split_inclusive('\n').filter_map(|line| {
        let sign = Mark::of(line).map(|mark| start..start + mark.length);
        start += line.len();
        sign
    });
    lines.collect()
}

/// How long the signs of a heading are, with the space after them.
fn heading(line: &str) -> Option<usize> {
    let signs = line.bytes().take_while(|byte| *byte == b'#').count();
    let space = line[signs..].starts_with(' ');
    ((1..=6).contains(&signs) && space).then_some(signs + 1)
}

/// What a line of a list begins with.
struct Mark<'a> {
    /// How long it is, with the spaces before and after it.
    length: usize,
    indent: &'a str,
    /// `-`, `*` or `+`. Empty before a number, or for a box on its own.
    bullet: &'a str,
    number: Option<u32>,
    /// Whether the box is ticked, if there is one.
    ticked: Option<bool>,
}

impl<'a> Mark<'a> {
    fn of(line: &'a str) -> Option<Self> {
        let line = line.trim_end_matches(['\n', '\r']);
        let after_indent = line.trim_start();
        let indent = &line[..line.len() - after_indent.len()];
        let mut rest = after_indent;
        let mut bullet = "";
        let mut number = None;
        if let Some(after) = ["- ", "* ", "+ "]
            .iter()
            .find_map(|sign| rest.strip_prefix(sign))
        {
            bullet = &rest[..1];
            rest = after;
        } else if let Some((digits, after)) = rest.split_once(". ")
            && digits.len() < 5
            && let Ok(value) = digits.parse()
        {
            number = Some(value);
            rest = after;
        }
        let mut ticked = None;
        for (sign, state) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
            if let Some(after) = rest.strip_prefix(sign)
                && (after.is_empty() || after.starts_with(' '))
            {
                ticked = Some(state);
                rest = after.strip_prefix(' ').unwrap_or(after);
                break;
            }
        }
        let is_one = !bullet.is_empty() || number.is_some() || ticked.is_some();
        is_one.then_some(Self {
            length: line.len() - rest.len(),
            indent,
            bullet,
            number,
            ticked,
        })
    }

    /// What the next line of the list begins with.
    fn next(&self) -> String {
        let mut next = self.indent.to_owned();
        if let Some(number) = self.number {
            next += &format!("{}. ", number + 1);
        } else if !self.bullet.is_empty() {
            next += self.bullet;
            next.push(' ');
        }
        if self.ticked.is_some() {
            next += "[ ] ";
        }
        next
    }
}

/// How long the mark is that `line` begins with, and what the next line of the
/// list begins with. There is none if the line is not in a list.
pub fn list(line: &str) -> Option<(usize, String)> {
    Mark::of(line).map(|mark| (mark.length, mark.next()))
}

/// Where the sign is that says whether a box is ticked, and what it should be to
/// change that. `range` is that of the box.
pub fn tick(text: &str, range: Range<usize>) -> Option<(usize, &'static str)> {
    let at = range.start + text.get(range)?.find('[')? + 1;
    let sign = text.get(at..at + 1)?;
    Some((at, if sign == " " { "x" } else { " " }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts with what they say.
    fn found(text: &str) -> Vec<(Kind, &str)> {
        let parts = parts(text).into_iter();
        parts.map(|part| (part.kind, &text[part.range])).collect()
    }

    #[test]
    fn marks_are_at_the_start_of_lines() {
        let text = "## Two é \nplain # - [ ]\n  - point\n- [x] done\r\n* [ ] open\n[ ]\n1. one";
        let open = Kind::Box { ticked: false };
        let ticked = Kind::Box { ticked: true };
        let expected = [
            (Kind::Sign, "## "),
            (Kind::Heading, "Two é"),
            (Kind::Bullet, "- "),
            (ticked, "- [x] "),
            (Kind::Done, "done"),
            (open, "* [ ] "),
            (open, "[ ]"),
        ];
        assert_eq!(found(text), expected);
        let signs: Vec<_> = signs(text).into_iter().map(|sign| &text[sign]).collect();
        assert_eq!(signs, ["  - ", "- [x] ", "* [ ] ", "[ ]", "1. "]);
    }

    #[test]
    fn what_only_looks_like_a_mark_is_text() {
        for text in [
            "#tag",
            "-5 degrees",
            "[x]y",
            "####### seven",
            "3.14",
            "---",
            "",
        ] {
            assert!(found(text).is_empty(), "{text:?}");
        }
        assert_eq!(found("# "), [(Kind::Sign, "# ")]);
    }

    #[test]
    fn a_list_goes_on_in_the_next_line() {
        for (line, length, next) in [
            ("- milk", 2, "- "),
            ("  * [x] tea", 8, "  * [ ] "),
            ("9. salt", 3, "10. "),
            ("- [ ] ", 6, "- [ ] "),
            ("[X] on its own", 4, "[ ] "),
        ] {
            assert_eq!(list(line), Some((length, next.to_owned())), "{line}");
        }
        assert_eq!(list("milk"), None);
        assert_eq!(list("2026. was a year"), Some((6, "2027. ".into())));
        assert_eq!(list("12345. is no number of a list"), None);
    }

    #[test]
    fn boxes_are_ticked_in_their_place() {
        let text = "one\n- [ ] é\n- [x] two";
        let boxes: Vec<_> = parts(text)
            .into_iter()
            .filter(|part| matches!(part.kind, Kind::Box { .. }))
            .map(|part| tick(text, part.range))
            .collect();
        assert_eq!(boxes, [Some((7, "x")), Some((16, " "))]);
        assert_eq!(tick(text, 0..3), None);
        assert_eq!(tick(text, 90..95), None);
    }
}
