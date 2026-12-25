//! The marks of Markdown that people type into notes: for headings, lists, boxes to
//! tick, quotes, links, code and words that stand out.
//!
//! They only say how a text is shown. It stays as it was typed, and every mark is on
//! one line but for those around several lines of code.

use std::{collections::HashMap, ops::Range};

/// What a line is, which depends on those before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Block {
    #[default]
    Text,
    /// The signs that begin several lines of code.
    Open,
    /// One of these lines.
    Code,
    /// The signs that end them.
    Close,
}

/// Knows whether the next line is code, from all lines before it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fences {
    /// The sign that began the code, and how many of them there were.
    open: Option<(u8, usize)>,
}

impl Fences {
    /// Says what the next line is.
    pub fn next(&mut self, line: &str) -> Block {
        let line = line.trim();
        let sign = line.bytes().next().filter(|sign| b"`~".contains(sign));
        let count = |sign| line.bytes().take_while(|byte| *byte == sign).count();
        let fence = sign.map(|sign| (sign, count(sign)));
        let fence = fence.filter(|(_, count)| *count >= 3);
        match (self.open, fence) {
            (None, Some((sign, count))) => {
                // With another one behind it, that is code in a line of text.
                if sign == b'`' && line[count..].contains('`') {
                    return Block::Text;
                }
                self.open = fence;
                Block::Open
            }
            (Some((sign, least)), Some((same, count)))
                if same == sign && count >= least && count == line.len() =>
            {
                self.open = None;
                Block::Close
            }
            (Some(_), _) => Block::Code,
            (None, None) => Block::Text,
        }
    }
}

/// How words look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    pub code: bool,
    pub link: bool,
}

/// What a part of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Signs that say how the words beside them look.
    Sign,
    /// Words that do not look like all others.
    Words(Look),
    /// The sign before an item of a list.
    Bullet,
    /// The number before one.
    Number,
    /// A box to tick, with the sign before it.
    Box { ticked: bool },
    /// The sign before what somebody else said.
    Quote,
    /// A line across the page.
    Rule,
}

/// A part of a line that is no plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub kind: Kind,
    /// Where it is in the line, in bytes.
    pub range: Range<usize>,
}

/// Something to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Where it is in the line, with all of its signs.
    pub range: Range<usize>,
    pub address: String,
}

/// What there is to know about a line to show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// From the first to the last. None of them is on another one.
    pub parts: Vec<Part>,
    pub links: Vec<Link>,
    /// How long the signs are that the rest of the line stays beside when it needs
    /// several rows.
    pub sign: usize,
    /// Whether it is an item that was ticked.
    pub done: bool,
    /// Whether somebody else said it.
    pub quoted: bool,
}

impl Line {
    /// Reads a line, without the characters that end it.
    pub fn read(line: &str, block: Block) -> Self {
        let mut read = Self::default();
        let all = 0..line.len();
        match block {
            Block::Text => read.text(line),
            Block::Open | Block::Close => read.add(Kind::Sign, all),
            Block::Code => {
                let look = Look {
                    code: true,
                    ..Look::default()
                };
                read.add(Kind::Words(look), all);
            }
        }
        read
    }

    fn add(&mut self, kind: Kind, range: Range<usize>) {
        if !range.is_empty() {
            self.parts.push(Part { kind, range });
        }
    }

    fn text(&mut self, line: &str) {
        let mut at = 0;
        while let Some(length) = quote(&line[at..]) {
            self.add(Kind::Quote, at..at + length);
            at += length;
            self.quoted = true;
        }
        self.sign = at;
        let rest = &line[at..];
        if is_rule(rest) {
            self.add(Kind::Rule, at..line.len());
            return;
        }
        let mut look = Look::default();
        if let Some(signs) = heading(rest) {
            self.add(Kind::Sign, at..at + signs);
            at += signs;
            look.bold = true;
        } else if let Some(mark) = Mark::of(rest) {
            let sign = at + mark.indent.len()..at + mark.length;
            let kind = match (mark.ticked, mark.number) {
                (Some(ticked), _) => Kind::Box { ticked },
                (None, Some(_)) => Kind::Number,
                (None, None) => Kind::Bullet,
            };
            self.add(kind, sign);
            at += mark.length;
            self.sign = at;
            self.done = mark.ticked == Some(true);
        }
        let mut words = Words::new(line, at, look);
        words.read();
        words.write(self);
    }
}

/// How long the sign of a quote is, with the spaces around it.
fn quote(line: &str) -> Option<usize> {
    let after = line.trim_start_matches(' ').strip_prefix('>')?;
    let after = after.strip_prefix(' ').unwrap_or(after);
    Some(line.len() - after.len())
}

/// Whether nothing is there but three or more of the signs for a line.
fn is_rule(line: &str) -> bool {
    let mut signs = line.bytes().filter(|byte| !b" \t".contains(byte));
    let Some(first) = signs.next().filter(|sign| b"-*_".contains(sign)) else {
        return false;
    };
    let mut count = 1;
    signs.all(|sign| {
        count += 1;
        sign == first
    }) && count >= 3
}

/// How long the signs of a heading are, with the space after them.
fn heading(line: &str) -> Option<usize> {
    let signs = line.bytes().take_while(|byte| *byte == b'#').count();
    let space = line[signs..].starts_with(' ');
    ((1..=6).contains(&signs) && space).then_some(signs + 1)
}

/// What an item of a list begins with.
struct Mark<'a> {
    /// How long it is, with the spaces before and after it.
    length: usize,
    indent: &'a str,
    /// `-`, `*` or `+`. Empty before a number, or for a box on its own.
    bullet: &'a str,
    /// With what is between it and the words.
    number: Option<(u32, &'a str)>,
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
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, after) = rest.split_at(digits);
        let ends = [". ", ") "];
        let end = ends.into_iter().find(|end| after.starts_with(end));
        let number = digits.parse().ok().filter(|_| digits.len() < 5).zip(end);
        if let Some((_, end)) = number {
            rest = &after[end.len()..];
        } else if ["- ", "* ", "+ "].iter().any(|sign| rest.starts_with(sign)) {
            (bullet, rest) = (&rest[..1], &rest[2..]);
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
        if let Some((number, end)) = self.number {
            next += &format!("{}{end}", number + 1);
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

/// What a line begins with that goes on in the next one: that of a list or a quote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// How long it is.
    pub length: usize,
    /// How much of it is left once the last of its marks is taken away.
    pub rest: usize,
    /// What the next line begins with.
    pub next: String,
}

impl Start {
    /// That of `line`, if there is one.
    pub fn of(line: &str) -> Option<Self> {
        let (mut length, mut rest) = (0, 0);
        while let Some(more) = quote(&line[length..]) {
            rest = length;
            length += more;
        }
        let mut next = line[..length].to_owned();
        if length > 0 && !next.ends_with(' ') {
            next.push(' ');
        }
        let words = &line[length..];
        if let Some(mark) = Mark::of(words).filter(|_| !is_rule(words)) {
            rest = length;
            length += mark.length;
            next += &mark.next();
        }
        (length > 0).then_some(Self { length, rest, next })
    }
}

/// Whether the line at a position in `text` is code, so that marks mean nothing there.
pub fn is_code(text: &str, at: usize) -> bool {
    let mut fences = Fences::default();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let block = fences.next(line);
        start += line.len();
        if at < start || start == text.len() && !line.ends_with('\n') {
            return block == Block::Code;
        }
    }
    // The last line is empty.
    fences.next("") == Block::Code
}

/// The numbers of a list that come after a new item, each with its place in `after`,
/// the lines below that item. They go up by one where they went on from `new`.
pub fn numbers_after(new: &str, after: &str) -> Vec<(Range<usize>, String)> {
    let mut changes = Vec::new();
    let number = |line: &str| {
        let quoted = Start::of(line).map_or(0, |start| start.rest);
        let mark = Mark::of(&line[quoted..])?;
        let (number, _) = mark.number?;
        let at = quoted + mark.indent.len();
        let digits = line[at..].bytes().take_while(u8::is_ascii_digit).count();
        Some((number, at, at + digits))
    };
    let Some((mut last, column, _)) = number(new) else {
        return changes;
    };
    let mut start = 0;
    for line in after.split_inclusive('\n') {
        let line_end = line.trim_end();
        let indent = line_end.len() - line_end.trim_start().len();
        match number(line) {
            Some((found, at, end)) if at == column => {
                if found != last {
                    break;
                }
                last += 1;
                changes.push((start + at..start + end, last.to_string()));
            }
            // What belongs to an item is further to the right.
            _ if indent > column => {}
            _ => break,
        }
        start += line.len();
    }
    changes
}

/// A line of text without its marks. There is none for lines that only have marks.
pub fn plain(line: &str, block: Block) -> String {
    let read = Line::read(line, block);
    let mut plain = String::with_capacity(line.len());
    let mut at = 0;
    let hidden = |part: &&Part| !matches!(part.kind, Kind::Words(_) | Kind::Number);
    for part in read.parts.iter().filter(hidden) {
        plain += &line[at..part.range.start];
        at = part.range.end;
    }
    plain += &line[at..];
    plain.trim().to_owned()
}

/// Where the sign is that says whether a box is ticked, and what it should be to
/// change that. `range` is that of the box.
pub fn tick(text: &str, range: Range<usize>) -> Option<(usize, &'static str)> {
    let at = range.start + text.get(range)?.find('[')? + 1;
    let sign = text.get(at..at + 1)?;
    Some((at, if sign == " " { "x" } else { " " }))
}

/// How characters look, one bit for each thing.
const BOLD: usize = 0;
const ITALIC: usize = 1;
const STRUCK: usize = 2;
const CODE: usize = 3;
const LINK: usize = 4;
const SIGN: usize = 5;
const LOOKS: usize = 6;

/// Reads the words of a line. It looks at every character a few times at most,
/// whatever is typed.
struct Words<'a> {
    line: &'a str,
    /// Where they begin.
    start: usize,
    at: usize,
    /// How all of them look.
    look: Look,
    /// Where something begins or ends, with what that is.
    edges: Vec<(usize, usize, i32)>,
    links: Vec<Link>,
    /// Signs that may begin something: one of them, two, or more, for `*`, `_` and `~`.
    open: [[Vec<Run>; 3]; 3],
    /// Where a bracket was opened.
    brackets: Vec<usize>,
}

/// Several of the same sign.
#[derive(Clone, Copy)]
struct Run {
    /// Where those are that are not used yet.
    start: usize,
    count: usize,
}

impl Run {
    fn size(self) -> usize {
        self.count.min(3) - 1
    }
}

impl<'a> Words<'a> {
    fn new(line: &'a str, at: usize, look: Look) -> Self {
        Self {
            line,
            start: at,
            at,
            look,
            edges: Vec::new(),
            links: Vec::new(),
            open: Default::default(),
            brackets: Vec::new(),
        }
    }

    fn mark(&mut self, what: usize, range: Range<usize>) {
        if !range.is_empty() {
            self.edges.push((range.start, what, 1));
            self.edges.push((range.end, what, -1));
        }
    }

    fn read(&mut self) {
        let ticks = Ticks::of(self.line, self.start);
        while let Some(&byte) = self.line.as_bytes().get(self.at) {
            match byte {
                b'\\' => self.escape(),
                b'`' => self.code(&ticks),
                b'*' | b'_' | b'~' => self.emphasis(byte),
                b'[' => {
                    self.brackets.push(self.at);
                    self.at += 1;
                }
                b']' => self.end_link(),
                b'<' => self.address_in_brackets(),
                b'h' | b'H' | b'm' | b'M' if self.address() => {}
                _ => self.at += 1,
            }
        }
    }

    /// A sign after this one is only itself.
    fn escape(&mut self) {
        let next = self.line.as_bytes().get(self.at + 1);
        if next.is_some_and(u8::is_ascii_punctuation) {
            self.mark(SIGN, self.at..self.at + 1);
            self.at += 1;
        }
        self.at += 1;
    }

    /// Code goes on up to as many of the signs as it began with.
    fn code(&mut self, ticks: &Ticks) {
        let from = self.at;
        let count = run(self.line, from);
        self.at += count;
        if let Some(end) = ticks.next(count, self.at) {
            self.mark(SIGN, from..from + count);
            self.mark(CODE, from + count..end);
            self.mark(SIGN, end..end + count);
            self.at = end + count;
        }
    }

    fn emphasis(&mut self, sign: u8) {
        let start = self.at;
        let mut run = Run {
            start,
            count: run(self.line, start),
        };
        self.at += run.count;
        let (before, after) = (
            self.line[..start].chars().next_back(),
            self.line[self.at..].chars().next(),
        );
        let is_space = |next: Option<char>| next.is_none_or(char::is_whitespace);
        // Signs in the middle of a word belong to it, as in `snake_case` and `2*3`.
        let opens = !is_space(after) && !is_joined(before);
        let inside = is_joined(after) && (sign == b'_' || run.count == 1);
        let closes = !is_space(before) && !inside;
        if sign == b'~' && run.count != 2 {
            return;
        }
        let kind = match sign {
            b'*' => 0,
            b'_' => 1,
            _ => 2,
        };
        while closes && run.count > 0 {
            let Some((opened, used)) = self.opened(kind, run) else {
                break;
            };
            let what = match (sign, used) {
                (b'~', _) => STRUCK,
                (_, 2) => BOLD,
                _ => ITALIC,
            };
            let end = opened.start + opened.count;
            self.mark(SIGN, end - used..end);
            self.mark(what, end..run.start);
            self.mark(SIGN, run.start..run.start + used);
            run.start += used;
            run.count -= used;
            let left = Run {
                count: opened.count - used,
                ..opened
            };
            if left.count > 0 {
                self.open[kind][left.size()].push(left);
            }
        }
        if opens && run.count > 0 {
            self.open[kind][run.size()].push(run);
        }
    }

    /// Finds the last signs that these end, and how many of both that takes. Two are
    /// not half of something: while the second one is typed, nothing is italic.
    fn opened(&mut self, kind: usize, run: Run) -> Option<(Run, usize)> {
        let sizes = match run.count {
            1 => [0, 2],
            2 => [1, 2],
            _ => [0, 1],
        };
        let sizes = sizes.into_iter().chain((run.count > 2).then_some(2));
        let last = |size: usize| self.open[kind][size].last().map(|run| (run.start, size));
        let (_, size) = sizes.filter_map(last).max()?;
        let opened = self.open[kind][size].pop()?;
        // What was opened after it is not ended by anything.
        self.forget_after(opened.start);
        Some((opened, opened.count.min(run.count).min(2)))
    }

    fn forget_after(&mut self, start: usize) {
        for open in self.open.iter_mut().flatten() {
            while open.last().is_some_and(|run| run.start > start) {
                open.pop();
            }
        }
    }

    /// The end of the words of a link, if its address follows.
    fn end_link(&mut self) {
        let end = self.at;
        self.at += 1;
        let Some(start) = self.brackets.pop() else {
            return;
        };
        let Some((address, length)) = target(&self.line[end + 1..]) else {
            return;
        };
        self.at += length;
        // A picture has one more sign.
        let before = self.line[..start].ends_with('!');
        let from = start - usize::from(before);
        self.mark(SIGN, from..start + 1);
        self.mark(LINK, start + 1..end);
        self.mark(SIGN, end..self.at);
        // There is no link in a link.
        self.brackets.clear();
        self.forget_after(start);
        while self
            .links
            .last()
            .is_some_and(|link| link.range.start > start)
        {
            self.links.pop();
        }
        self.links.push(Link {
            range: from..self.at,
            address,
        });
    }

    /// An address between `<` and `>`.
    fn address_in_brackets(&mut self) {
        let from = self.at + 1;
        self.at = from;
        let rest = &self.line[from..];
        if !is_address(rest) {
            return;
        }
        let end = rest.find(|sign: char| sign == '>' || sign == '<' || sign.is_whitespace());
        let is_one = |end: &usize| rest[*end..].starts_with('>') && is_whole(&rest[..*end]);
        if let Some(end) = end.filter(is_one) {
            self.mark(SIGN, from - 1..from);
            self.mark(LINK, from..from + end);
            self.mark(SIGN, from + end..from + end + 1);
            self.at = from + end + 1;
            self.links.push(Link {
                range: from - 1..self.at,
                address: rest[..end].to_owned(),
            });
        }
    }

    /// An address on its own. Returns whether there is one.
    fn address(&mut self) -> bool {
        let from = self.at;
        let before = self.line[self.start..from].chars().next_back();
        if is_joined(before) || !is_address(&self.line[from..]) {
            return false;
        }
        let rest = near(&self.line[from..]);
        let in_link = !self.brackets.is_empty();
        let ends = |sign: char| {
            sign.is_whitespace()
                || sign.is_control()
                || "<>\"`".contains(sign)
                || in_link && sign == ']'
                || is_wide(sign)
        };
        let end = rest.find(ends).unwrap_or(rest.len());
        let address = without_end(&rest[..end]);
        if !is_whole(address) {
            return false;
        }
        let range = from..from + address.len();
        self.at = range.end;
        self.mark(LINK, range.clone());
        self.links.push(Link {
            range,
            address: address.to_owned(),
        });
        true
    }

    /// Writes down the parts that were found.
    fn write(mut self, line: &mut Line) {
        // At the same place, what ends comes before what begins.
        self.edges.sort_unstable_by_key(|(at, _, by)| (*at, *by));
        let mut on = [0; LOOKS];
        let mut start = self.start;
        let mut edges = self.edges.iter().peekable();
        while start < self.line.len() {
            while let Some((_, what, by)) = edges.next_if(|(at, ..)| *at <= start) {
                on[*what] += by;
            }
            let end = edges.peek().map_or(self.line.len(), |(at, ..)| *at);
            let look = Look {
                bold: self.look.bold || on[BOLD] > 0,
                italic: on[ITALIC] > 0,
                struck: on[STRUCK] > 0,
                code: on[CODE] > 0,
                link: on[LINK] > 0,
            };
            let kind = if on[SIGN] > 0 {
                Some(Kind::Sign)
            } else {
                (look != Look::default()).then_some(Kind::Words(look))
            };
            if let Some(kind) = kind {
                match line.parts.last_mut() {
                    Some(last) if last.kind == kind && last.range.end == start => {
                        last.range.end = end;
                    }
                    _ => line.add(kind, start..end),
                }
            }
            start = end;
        }
        line.links = self.links;
    }
}

/// Where in a line there are how many of the signs for code.
struct Ticks(HashMap<usize, Vec<usize>>);

impl Ticks {
    fn of(line: &str, from: usize) -> Self {
        let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut at = from;
        while let Some(next) = line[at..].find('`') {
            at += next;
            let count = run(line, at);
            found.entry(count).or_default().push(at);
            at += count;
        }
        Self(found)
    }

    /// The first place from `at` on with that many of them.
    fn next(&self, count: usize, at: usize) -> Option<usize> {
        let places = self.0.get(&count)?;
        let next = places.partition_point(|place| *place < at);
        places.get(next).copied()
    }
}

/// How many of the sign at a position follow each other.
fn run(line: &str, at: usize) -> usize {
    let bytes = &line.as_bytes()[at..];
    let is_same = |byte: &&u8| **byte == bytes[0];
    bytes.iter().take_while(is_same).count()
}

/// Whether a character makes one word with what is beside it. Some languages have no
/// spaces between words.
fn is_joined(sign: Option<char>) -> bool {
    sign.is_some_and(|sign| {
        let spaceless = matches!(sign, '\u{e00}'..='\u{eff}' | '\u{2e80}'..='\u{d7af}')
            || matches!(sign, '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}' | '\u{20000}'..);
        sign.is_alphanumeric() && !spaceless
    })
}

/// Punctuation that only Chinese, Japanese and Korean have. No address goes on there.
fn is_wide(sign: char) -> bool {
    matches!(sign, '\u{3000}'..='\u{3020}' | '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}')
}

/// Whether something begins like an address that may be opened.
fn is_address(text: &str) -> bool {
    let known = ["https://", "http://", "mailto:"];
    known.iter().any(|start| {
        let same = text.get(..start.len());
        same.is_some_and(|same| same.eq_ignore_ascii_case(start))
    })
}

/// The part of a text in which an address that begins there ends. Nobody types a longer
/// one, and what turns out to be none is read again.
fn near(text: &str) -> &str {
    let end = text.char_indices().nth(2000);
    end.map_or(text, |(at, _)| &text[..at])
}

/// Whether an address has something after how it begins, and no signs that belong in none.
/// With a quotation mark, the program that opens it could take it for more than that.
fn is_whole(address: &str) -> bool {
    if address.contains(|sign: char| sign == '"' || sign.is_control()) {
        return false;
    }
    let after = address.split_once(':').map_or("", |(_, after)| after);
    let is_mail = !after.starts_with('/');
    after.contains(char::is_alphanumeric) && (!is_mail || after.contains('@'))
}

/// An address without what belongs to the sentence around it.
fn without_end(address: &str) -> &str {
    let count = |sign| address.matches(sign).count();
    let mut round = count(')').saturating_sub(count('('));
    let mut square = count(']').saturating_sub(count('['));
    address.trim_end_matches(|last| {
        let left = match last {
            ')' => &mut round,
            ']' => &mut square,
            _ => return "?!.,:;*_~'’”…".contains(last),
        };
        let is_end = *left > 0;
        *left = left.saturating_sub(1);
        is_end
    })
}

/// The address in `(…)` after the words of a link, and how long all of that is.
fn target(text: &str) -> Option<(String, usize)> {
    let inside = text.strip_prefix('(')?;
    let trimmed = inside.trim_start_matches(' ');
    let bracket = trimmed.starts_with('<');
    let from = &trimmed[usize::from(bracket)..];
    if !is_address(from) {
        return None;
    }
    let mut depth = 0;
    let ends = |sign: char| {
        depth += i32::from(sign == '(') - i32::from(sign == ')');
        depth < 0 && !bracket || sign == '>' && bracket || sign.is_whitespace()
    };
    let end = near(from).find(ends)?;
    let address = &from[..end];
    let mut after = &from[end..];
    if bracket {
        after = after.strip_prefix('>')?;
    }
    after = after.trim_start_matches(' ');
    if let Some(quoted) = after.strip_prefix('"') {
        // A title, which nobody sees.
        after = quoted[quoted.find('"')? + 1..].trim_start_matches(' ');
    }
    let after = after.strip_prefix(')')?;
    is_whole(address).then(|| (address.to_owned(), text.len() - after.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Look = Look {
        bold: false,
        italic: false,
        struck: false,
        code: false,
        link: false,
    };
    const BOLD: Kind = Kind::Words(Look {
        bold: true,
        ..PLAIN
    });
    const ITALIC: Kind = Kind::Words(Look {
        italic: true,
        ..PLAIN
    });
    const BOTH: Kind = Kind::Words(Look {
        bold: true,
        italic: true,
        ..PLAIN
    });
    const STRUCK: Kind = Kind::Words(Look {
        struck: true,
        ..PLAIN
    });
    const CODE: Kind = Kind::Words(Look {
        code: true,
        ..PLAIN
    });
    const LINK: Kind = Kind::Words(Look {
        link: true,
        ..PLAIN
    });

    /// The parts of a line with what they say.
    fn found(line: &str) -> Vec<(Kind, &str)> {
        let parts = Line::read(line, Block::Text).parts.into_iter();
        parts.map(|part| (part.kind, &line[part.range])).collect()
    }

    /// The words that stand out, without their signs.
    fn words(line: &str) -> Vec<(Kind, &str)> {
        let mut found = found(line);
        found.retain(|(kind, _)| *kind != Kind::Sign);
        found
    }

    fn addresses(line: &str) -> Vec<String> {
        let links = Line::read(line, Block::Text).links.into_iter();
        links.map(|link| link.address).collect()
    }

    fn blocks(text: &str) -> Vec<Block> {
        let mut fences = Fences::default();
        text.split('\n').map(|line| fences.next(line)).collect()
    }

    #[test]
    fn lines_begin_with_marks() {
        let open = Kind::Box { ticked: false };
        let ticked = Kind::Box { ticked: true };
        for (line, expected, sign) in [
            ("## Two é ", vec![(Kind::Sign, "## "), (BOLD, "Two é ")], 0),
            ("plain # - [ ]", vec![], 0),
            ("  - point", vec![(Kind::Bullet, "- ")], 4),
            ("- [x] done", vec![(ticked, "- [x] ")], 6),
            ("* [ ] open", vec![(open, "* [ ] ")], 6),
            ("[ ]", vec![(open, "[ ]")], 3),
            ("12. twelve", vec![(Kind::Number, "12. ")], 4),
            ("3) three", vec![(Kind::Number, "3) ")], 3),
            ("> said", vec![(Kind::Quote, "> ")], 2),
            (
                ">> - far",
                vec![
                    (Kind::Quote, ">"),
                    (Kind::Quote, "> "),
                    (Kind::Bullet, "- "),
                ],
                5,
            ),
            ("---", vec![(Kind::Rule, "---")], 0),
            (
                "> * * *",
                vec![(Kind::Quote, "> "), (Kind::Rule, "* * *")],
                2,
            ),
            ("# ", vec![(Kind::Sign, "# ")], 0),
        ] {
            assert_eq!(found(line), expected, "{line}");
            assert_eq!(Line::read(line, Block::Text).sign, sign, "{line}");
        }
        assert!(Line::read("- [x] done", Block::Text).done);
        assert!(Line::read("> said", Block::Text).quoted);
    }

    #[test]
    fn what_only_looks_like_a_mark_is_text() {
        for line in [
            "#tag",
            "-5 degrees",
            "[x]y",
            "####### seven",
            "3.14",
            "12345. is no number of a list",
            "--",
            "-- -x",
            "snake_case_names and _private_names",
            "2 * 3 * 4",
            "2*3*4 = 24",
            "*",
            "**",
            "a ** b",
            "* ",
            "f(*args, **others)",
            "**not yet*",
            "~5 to ~6 ~~~",
            "a ` b",
            "[words] (https://example.org)",
            "[words](notes.md)",
            "[words](javascript:alert(1))",
            "<b>",
            "",
        ] {
            let found = found(line);
            let is_bullet = found == [(Kind::Bullet, "* ")] && line == "* ";
            let is_link = line == "[words] (https://example.org)";
            assert!(
                found.is_empty() || is_bullet || is_link,
                "{line:?} {found:?}"
            );
        }
    }

    #[test]
    fn words_stand_out() {
        assert_eq!(
            found("a **b c** d"),
            [(Kind::Sign, "**"), (BOLD, "b c"), (Kind::Sign, "**")]
        );
        for (line, expected) in [
            ("*one* and _two_", vec![(ITALIC, "one"), (ITALIC, "two")]),
            ("__init__", vec![(BOLD, "init")]),
            ("~~gone~~", vec![(STRUCK, "gone")]),
            ("***both***", vec![(BOTH, "both")]),
            ("***both* one**", vec![(BOTH, "both"), (BOLD, " one")]),
            ("***both** one*", vec![(BOTH, "both"), (ITALIC, " one")]),
            ("**a *b* c**", vec![(BOLD, "a "), (BOTH, "b"), (BOLD, " c")]),
            ("**a *b**", vec![(BOLD, "a *b")]),
            ("**API**s", vec![(BOLD, "API")]),
            ("(*so*), \"_and_\"", vec![(ITALIC, "so"), (ITALIC, "and")]),
            ("_snake_case_", vec![(ITALIC, "snake_case")]),
            ("中文**粗体。**后面", vec![(BOLD, "粗体。")]),
            ("*a* 2*3 *b*", vec![(ITALIC, "a"), (ITALIC, "b")]),
            ("*a 2*3 b*", vec![(ITALIC, "a 2*3 b")]),
            ("\\*a\\* *b*", vec![(ITALIC, "b")]),
        ] {
            assert_eq!(words(line), expected, "{line}");
        }
        assert_eq!(words("# A *b*"), [(BOLD, "A "), (BOTH, "b")]);
        assert_eq!(words("- [x] *b*")[1..], [(ITALIC, "b")]);
    }

    #[test]
    fn marks_mean_nothing_in_code() {
        for (line, expected) in [
            ("`a *b* c`", vec![(CODE, "a *b* c")]),
            ("``a ` b``", vec![(CODE, "a ` b")]),
            ("*a `b*` c*", vec![(ITALIC, "a "), (ITALIC, " c")]),
            ("`a", vec![]),
            ("`https://example.org`", vec![(CODE, "https://example.org")]),
        ] {
            let mut words = words(line);
            words.retain(|(kind, _)| line.starts_with('`') || *kind == ITALIC);
            assert_eq!(words, expected, "{line}");
        }
        assert!(addresses("`https://example.org`").is_empty());
    }

    #[test]
    fn links_have_an_address() {
        let line = "See [the *map*](https://example.org/a_b_(c) \"Map\").";
        let link = |italic| {
            Kind::Words(Look {
                link: true,
                italic,
                ..PLAIN
            })
        };
        assert_eq!(words(line), [(link(false), "the "), (link(true), "map")]);
        assert_eq!(addresses(line), ["https://example.org/a_b_(c)"]);
        let read = Line::read(line, Block::Text);
        assert_eq!(&line[read.links[0].range.clone()], &line[4..line.len() - 1]);
        for (line, shown, address) in [
            ("<https://a.org>", "https://a.org", "https://a.org"),
            (
                "(https://a.org/x_y_z).",
                "https://a.org/x_y_z",
                "https://a.org/x_y_z",
            ),
            (
                "https://a.org/b_(c)!",
                "https://a.org/b_(c)",
                "https://a.org/b_(c)",
            ),
            ("**HTTP://a.org**", "HTTP://a.org", "HTTP://a.org"),
            ("是https://a.org。", "https://a.org", "https://a.org"),
            ("mailto:a@b.org, ok", "mailto:a@b.org", "mailto:a@b.org"),
            ("![cat](https://a.org/c.png)", "cat", "https://a.org/c.png"),
            ("[a](<https://a.org/(>)", "a", "https://a.org/("),
            (
                "[https://b.org](https://a.org)",
                "https://b.org",
                "https://a.org",
            ),
            ("[see https://a.org]", "https://a.org", "https://a.org"),
        ] {
            let links = words(line);
            let shows = |(kind, words): &(Kind, &str)| {
                matches!(kind, Kind::Words(look) if look.link) && *words == shown
            };
            assert!(links.iter().any(shows), "{line} {links:?}");
            assert_eq!(addresses(line), [address], "{line}");
        }
        assert_eq!(words("https://a.org"), [(LINK, "https://a.org")]);
        // These are not in any address, but what is before them may be one.
        for line in [
            "https://a.org/\"b",
            "[a](https://a.org/\"b)",
            "<https://a.org/\"b>",
            "https://a.org/\u{1}b",
        ] {
            assert_eq!(addresses(line), ["https://a.org/"], "{line}");
        }
    }

    #[test]
    fn only_addresses_that_may_be_opened_are_links() {
        for line in [
            "file:///etc/hosts",
            "[a](file:///etc/hosts)",
            "<javascript:alert(1)>",
            "<https://>",
            "xhttps://a.org",
            "https://",
            "mailto:nobody",
            "[a](https://a.org",
            "\\[a](notes.md)",
        ] {
            let addresses = addresses(line);
            let same = line == "[a](https://a.org" && addresses == ["https://a.org"];
            assert!(addresses.is_empty() || same, "{line}");
        }
    }

    #[test]
    fn parts_follow_each_other() {
        // Every mix of signs, to be sure that no part is on another one.
        let signs = [
            "*",
            "**",
            "_",
            "`",
            "[",
            "](https://a.b)",
            "~~",
            " ",
            "a",
            "é",
            "\\",
            "<",
        ];
        for number in 0..signs.len().pow(4) {
            let sign = |at: u32| signs[number / signs.len().pow(at) % signs.len()];
            let line: String = (0..4).map(sign).chain(["x", sign(1), sign(0)]).collect();
            let read = Line::read(&line, Block::Text);
            let mut end = 0;
            for part in &read.parts {
                assert!(
                    part.range.start >= end && part.range.end > part.range.start,
                    "{line}"
                );
                assert!(line.get(part.range.clone()).is_some(), "{line}");
                end = part.range.end;
            }
            assert!(end <= line.len(), "{line}");
        }
    }

    #[test]
    fn long_lines_are_read_quickly() {
        for sign in [
            "*a ",
            "**a",
            "a*",
            "_a",
            "`",
            "``a`",
            "[",
            "[a](https://b",
            "mailto:",
            "<",
        ] {
            let line = sign.repeat(50_000 / sign.len());
            let start = std::time::Instant::now();
            Line::read(&line, Block::Text);
            assert!(start.elapsed().as_secs() < 5, "{sign}");
        }
    }

    #[test]
    fn code_goes_on_to_the_end_of_its_fence() {
        use Block::{Close, Code, Open, Text};
        assert_eq!(
            blocks("a\n```rust\n# b\n``\n~~~\n````\nc"),
            [Text, Open, Code, Code, Code, Close, Text]
        );
        assert_eq!(blocks("~~~\n```\n~~~\n```"), [Open, Code, Close, Open]);
        assert_eq!(blocks("```a```\nb"), [Text, Text]);
        let line = Line::read("  *a* https://a.org", Block::Code);
        assert_eq!(line.parts.len(), 1);
        assert!(line.links.is_empty());
        let text = "a\n```\nb\n```\nc\n```\n";
        let inside: Vec<_> = (0..=text.len()).filter(|at| is_code(text, *at)).collect();
        assert_eq!(inside, [6, 7, text.len()]);
    }

    #[test]
    fn a_list_goes_on_in_the_next_line() {
        for (line, length, rest, next) in [
            ("- milk", 2, 0, "- "),
            ("  * [x] tea", 8, 0, "  * [ ] "),
            ("9. salt", 3, 0, "10. "),
            ("9) salt", 3, 0, "10) "),
            ("- [ ] ", 6, 0, "- [ ] "),
            ("[X] on its own", 4, 0, "[ ] "),
            ("> said", 2, 0, "> "),
            (">said", 1, 0, "> "),
            ("> - milk", 4, 2, "> - "),
            ("> > said", 4, 2, "> > "),
            ("2026. was a year", 6, 0, "2027. "),
        ] {
            let next = next.to_owned();
            let expected = Start { length, rest, next };
            assert_eq!(Start::of(line), Some(expected), "{line}");
        }
        for line in ["milk", "12345. is no number of a list", "- - -", "---"] {
            assert_eq!(Start::of(line), None, "{line}");
        }
    }

    #[test]
    fn numbers_go_up_after_a_new_item() {
        let after = |new: &str, after: &str| {
            let mut text = after.to_owned();
            for (range, number) in numbers_after(new, after).into_iter().rev() {
                text.replace_range(range, &number);
            }
            text
        };
        assert_eq!(
            after("2. ", "2. b\n   more\n3. c\nd\n4. e"),
            "3. b\n   more\n4. c\nd\n4. e"
        );
        assert_eq!(after("> 9. ", "> 9. b\n> 10. c"), "> 10. b\n> 11. c");
        assert_eq!(after("2. ", "02. b"), "3. b");
        for same in ["1. b\n1. c", "5. b", "  2. b", "- b", "", "\n2. b"] {
            assert_eq!(after("2. ", same), same);
        }
        assert_eq!(after("- ", "2. b"), "2. b");
    }

    #[test]
    fn a_line_can_be_read_without_its_marks() {
        for (line, words) in [
            ("# The **plan**", "The plan"),
            ("- [x] ~~Milk~~ and `tea`", "Milk and tea"),
            ("> See [the map](https://example.org)", "See the map"),
            ("1. One", "1. One"),
            ("snake_case * 2", "snake_case * 2"),
            ("---", ""),
        ] {
            assert_eq!(plain(line, Block::Text), words, "{line}");
        }
        assert_eq!(plain("```rust", Block::Open), "");
        assert_eq!(plain("  *a*", Block::Code), "*a*");
    }

    #[test]
    fn boxes_are_ticked_in_their_place() {
        let text = "one\n- [ ] é\n- [x] two";
        assert_eq!(tick(text, 4..10), Some((7, "x")));
        assert_eq!(tick(text, 13..19), Some((16, " ")));
        assert_eq!(tick(text, 0..3), None);
        assert_eq!(tick(text, 90..95), None);
    }
}
