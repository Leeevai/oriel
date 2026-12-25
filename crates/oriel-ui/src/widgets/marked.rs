//! Text with the marks of Markdown, as it is laid out.

use crate::{Id, Ui, spoken::FAR};
use oriel_core::marks::{self, Block, Fences, Kind, Part};
use oriel_draw::{Color, Face, Fonts, Paragraph, Point, Rect, TextStyle};
use std::{borrow::Cow, ops::Range};

/// How much is laid out above and below what can be seen, at the least. The Tab key
/// goes to boxes that are out of sight.
const AROUND: f32 = 64.0;

/// How far code is from both ends of what is behind it, as a multiple of its size.
const INSET: f32 = 0.6;

/// Text as it is shown, line by line.
///
/// Only lines that can be seen are laid out, with some around them. The height of all
/// others is guessed until they come into sight, so that the longest text opens and
/// changes as quickly as a short one.
#[derive(Default)]
pub(crate) struct Marked {
    pub(super) text: String,
    pub(super) style: Option<Style>,
    /// Never empty once there is a text.
    lines: Vec<Line>,
    /// Where the cursor is, if it is in the text.
    pub(super) cursor: Option<usize>,
    /// What stays where it is while something changes.
    held: [Held; 2],
    /// The link that a menu is about.
    pub(super) offered: String,
    /// The key of the line that comes next.
    next: u32,
    /// The frame in which it was painted last.
    pub frame: u32,
}

/// What all lines are laid out with.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub(super) text: TextStyle,
    pub(super) width: Option<f32>,
    scale: f32,
    /// Whether marks are read.
    marks: bool,
    /// Changes when there are other fonts.
    fonts: u32,
}

/// A line of the text, which can need several rows.
#[derive(Default)]
pub(super) struct Line {
    /// Tells it from the others, also when it moves or is changed.
    pub(super) key: u32,
    /// Where it is in the text, without what ends it.
    pub(super) range: Range<usize>,
    pub(super) block: Block,
    pub(super) top: f32,
    pub(super) height: f32,
    laid_out: Option<Box<LaidOut>>,
}

pub(super) struct LaidOut {
    pub(super) paragraph: Paragraph,
    /// How far it is from the left.
    pub(super) left: f32,
    pub(super) read: marks::Line,
    /// Where the signs are that something else is shown for.
    pub(super) signs: Vec<(Part, Rect)>,
    /// The rows of code, with its signs, of words that are struck, and of an item that
    /// was ticked.
    pub(super) code: Vec<Rect>,
    pub(super) struck: Vec<Rect>,
    pub(super) done: Vec<Rect>,
    /// The rows of each link, with its signs, and of its words alone.
    pub(super) links: Vec<[Vec<Rect>; 2]>,
    /// Whether a ticked box is shown as it was typed.
    typed: bool,
}

/// A line that something is scrolled to.
#[derive(Clone, Copy, Default)]
struct Held {
    line: usize,
    /// Where it began, and how high it was. That is nothing for a line that was changed.
    top: f32,
    height: f32,
}

impl Style {
    pub fn new(ui: &mut Ui, text: &TextStyle, marks: bool, width: Option<f32>) -> Self {
        let text = TextStyle {
            // Every part gets its own when it is drawn.
            color: Color::BLACK,
            ..text.lines(0)
        };
        Self {
            text,
            width,
            scale: ui.canvas.scale(),
            marks,
            fonts: ui.canvas.fonts().version(),
        }
    }

    /// About how high a line will be.
    fn guess(&self, line: &str) -> f32 {
        let row = (self.text.size * self.text.leading * self.scale).round() / self.scale;
        // Letters that take more bytes are wider, as in Chinese.
        let length = (line.len() + line.chars().count()) as f32 * 0.25 * self.text.size;
        let rows = self.width.map_or(1.0, |width| (length / width).ceil());
        row * rows.max(1.0)
    }

    /// Lays out a line. A box that is ticked is as wide as any other, unless it is to be
    /// shown as it was `typed`.
    fn lay_out(&self, fonts: &mut Fonts, line: &str, block: Block, typed: bool) -> LaidOut {
        let read = if self.marks {
            marks::Line::read(line, block)
        } else {
            marks::Line::default()
        };
        let faces = read
            .parts
            .iter()
            .map(|part| (part.range.clone(), face(part.kind, block)));
        let faces: Vec<_> = faces.filter(|(_, face)| *face != Face::default()).collect();
        let sign = 0..read.sign;
        let signs = std::slice::from_ref(&sign);
        let signs = if sign.is_empty() { &[] } else { signs };
        let shown = match ticked(&read) {
            Some(range) if !typed => with_equal_box(line, range),
            _ => Cow::Borrowed(line),
        };
        let left = if block == Block::Text {
            0.0
        } else {
            INSET * self.text.size
        };
        let width = self.width.map(|width| width - 2.0 * left);
        let paragraph = Paragraph::new(fonts, &shown, &faces, signs, &self.text, width, self.scale);
        let rows = |range: Range<usize>| {
            let rows = paragraph.marks(range).into_iter();
            rows.map(|row| row.shifted(left, 0.0)).collect::<Vec<_>>()
        };
        let (mut signs, mut code, mut struck) = (Vec::new(), Vec::new(), Vec::new());
        for part in &read.parts {
            match part.kind {
                Kind::Words(look) => {
                    if look.code && block == Block::Text {
                        code.extend(rows(with_ticks(line, &part.range)));
                    }
                    if look.struck {
                        struck.extend(rows(part.range.clone()));
                    }
                }
                Kind::Sign | Kind::Number => {}
                _ => {
                    let row = rows(part.range.clone()).into_iter().next();
                    signs.extend(row.map(|row| (part.clone(), row)));
                }
            }
        }
        let done = if read.done {
            rows(read.sign..line.len())
        } else {
            Vec::new()
        };
        let links = read.links.iter().map(|link| {
            let is_word = |part: &&Part| matches!(part.kind, Kind::Words(look) if look.link);
            let words = read.parts.iter().filter(is_word);
            let words = words.filter(|part| link.range.contains(&part.range.start));
            let words = words.flat_map(|part| rows(part.range.clone()));
            [rows(link.range.clone()), words.collect()]
        });
        let links = links.collect();
        LaidOut {
            paragraph,
            left,
            read,
            signs,
            code,
            struck,
            done,
            links,
            typed,
        }
    }
}

/// How the letters of a part of a line look.
fn face(kind: Kind, block: Block) -> Face {
    let look = match kind {
        Kind::Words(look) => look,
        _ => marks::Look::default(),
    };
    Face {
        bold: look.bold,
        italic: look.italic,
        code: look.code || block != Block::Text,
    }
}

/// Where the box is that begins an item which was ticked.
fn ticked(read: &marks::Line) -> Option<Range<usize>> {
    let is_ticked = |part: &&Part| part.kind == (Kind::Box { ticked: true });
    let part = read.parts.iter().find(is_ticked);
    part.map(|part| part.range.clone())
}

/// Code with the signs around it.
fn with_ticks(line: &str, code: &Range<usize>) -> Range<usize> {
    let (before, after) = (&line[..code.start], &line[code.end..]);
    let start = before.trim_end_matches('`').len();
    let end = line.len() - after.trim_start_matches('`').len();
    start..end
}

impl Marked {
    /// Takes in what the text is now. Lines that are as before stay laid out.
    pub fn follow(&mut self, text: &str, cursor: Option<usize>, style: Style) {
        self.cursor = cursor;
        let is_new = self.text != text || self.lines.is_empty();
        if is_new {
            self.take_in(text, &style);
        }
        if self.style != Some(style) {
            self.style = Some(style);
            for line in &mut self.lines {
                line.laid_out = None;
                line.height = style.guess(&text[line.range.clone()]);
            }
        } else if !is_new {
            return;
        }
        self.place(0);
    }

    fn take_in(&mut self, text: &str, style: &Style) {
        let old = std::mem::take(&mut self.lines);
        let mut start = 0;
        let mut fences = Fences::default();
        for line in text.split('\n') {
            let words = line.strip_suffix('\r').unwrap_or(line);
            self.next = self.next.wrapping_add(1);
            self.lines.push(Line {
                key: self.next,
                range: start..start + words.len(),
                block: if style.marks {
                    fences.next(words)
                } else {
                    Block::Text
                },
                ..Line::default()
            });
            start += line.len() + 1;
        }
        let same = |(old, new): &(&Line, &Line)| {
            old.block == new.block && self.text[old.range.clone()] == text[new.range.clone()]
        };
        let front = old.iter().zip(&self.lines).take_while(same).count();
        let ends = old[front..]
            .iter()
            .rev()
            .zip(self.lines[front..].iter().rev());
        let back = ends.take_while(same).count();
        // Where a line is now that was there before. What was changed is in between.
        let (behind, now) = (old.len() - back, self.lines.len() - back);
        let moved = |at: usize| match at {
            _ if at < front => Some(at),
            _ if at >= behind => Some(at - behind + now),
            _ => None,
        };
        for held in &mut self.held {
            if let Some(line) = moved(held.line) {
                held.line = line;
            } else {
                (held.line, held.height) = (front.min(self.lines.len() - 1), 0.0);
            }
        }
        for line in &mut self.lines[front..now] {
            line.height = style.guess(&text[line.range.clone()]);
        }
        if front < behind && front < now {
            self.lines[front].key = old[front].key;
        }
        for (at, line) in old.into_iter().enumerate() {
            if let Some(at) = moved(at) {
                let range = self.lines[at].range.clone();
                self.lines[at] = Line { range, ..line };
            }
        }
        text.clone_into(&mut self.text);
    }

    /// Puts every line below the one before it, from the one at `first` on.
    fn place(&mut self, first: usize) {
        let before = first.checked_sub(1).map(|before| &self.lines[before]);
        let mut top = before.map_or(0.0, |line| line.top + line.height);
        for line in &mut self.lines[first..] {
            line.top = top;
            top += line.height;
        }
    }

    /// Changes something. Returns also where `places` are then, which stay with the line
    /// that they are in.
    fn hold<R>(&mut self, places: [f32; 2], change: impl FnOnce(&mut Self) -> R) -> (R, [f32; 2]) {
        self.held = places.map(|place| {
            let line = self.line_at(place);
            let (top, height) = self
                .lines
                .get(line)
                .map_or((0.0, 0.0), |line| (line.top, line.height));
            Held { line, top, height }
        });
        let result = change(self);
        let mut places = places;
        for (place, held) in places.iter_mut().zip(self.held) {
            let Some(line) = self.lines.get(held.line) else {
                continue;
            };
            let within = *place - held.top;
            *place = if held.height == line.height || held.height == 0.0 {
                line.top + within
            } else {
                line.top + within / held.height * line.height
            };
        }
        (result, places)
    }

    /// How high all of it is.
    pub fn height(&self) -> f32 {
        self.lines.last().map_or(0.0, |line| line.top + line.height)
    }

    /// How wide all of it is that is laid out.
    pub fn width(&self) -> f32 {
        let widths = self.laid_out().map(|(_, known)| known.paragraph.size().w);
        widths.fold(0.0, f32::max)
    }

    fn line_at(&self, height: f32) -> usize {
        let above = self.lines.partition_point(|line| line.top <= height);
        above.saturating_sub(1)
    }

    fn line_of(&self, offset: usize) -> usize {
        let before = |line: &Line| line.range.start <= offset;
        self.lines.partition_point(before).saturating_sub(1)
    }

    /// Lays out a line, and those that begin or end at most so far `above` and `below`
    /// it.
    fn lay_out(&mut self, fonts: &mut Fonts, at: usize, above: f32, below: f32) {
        let mut first = None;
        let mut left = above;
        for index in (0..at).rev() {
            if left <= 0.0 {
                break;
            }
            first = self.lay_out_line(fonts, index).then_some(index).or(first);
            left -= self.lines[index].height;
        }
        let mut left = below;
        for index in at..self.lines.len() {
            if left <= 0.0 && index > at {
                break;
            }
            if self.lay_out_line(fonts, index) {
                first = first.or(Some(index));
            }
            if index > at {
                left -= self.lines[index].height;
            }
        }
        if let Some(first) = first {
            self.place(first);
        }
    }

    /// Returns whether the line has another height than before.
    fn lay_out_line(&mut self, fonts: &mut Fonts, index: usize) -> bool {
        let (Some(style), Some(line)) = (self.style, self.lines.get_mut(index)) else {
            return false;
        };
        let words = &self.text[line.range.clone()];
        let cursor = self.cursor.and_then(|at| at.checked_sub(line.range.start));
        let typed = |known: &LaidOut| {
            let range = ticked(&known.read).zip(cursor);
            range.is_some_and(|(range, at)| at > range.start && at < range.end)
        };
        let same = |known: &LaidOut| known.typed == typed(known);
        if line.laid_out.as_deref().is_some_and(same) {
            return false;
        }
        let mut laid_out = style.lay_out(fonts, words, line.block, false);
        if typed(&laid_out) {
            laid_out = style.lay_out(fonts, words, line.block, true);
        }
        let height = laid_out.paragraph.size().h;
        line.laid_out = Some(Box::new(laid_out));
        let changed = line.height != height;
        line.height = height;
        changed
    }

    /// Drops what is far from the areas that begin at `tops` and have some `height`.
    fn forget(&mut self, tops: [f32; 2], height: f32) {
        let cursor = self.cursor.map(|at| self.line_of(at));
        let room = height + AROUND;
        for (at, line) in self.lines.iter_mut().enumerate() {
            let is_near =
                |top: &f32| line.top + line.height > top - room && line.top < top + height + room;
            if !tops.iter().any(is_near) && cursor != Some(at) {
                line.laid_out = None;
            }
        }
    }

    /// Where the cursor is drawn when it is before the character at `offset`.
    pub fn cursor(&mut self, fonts: &mut Fonts, offset: usize) -> Rect {
        let at = self.line_of(offset);
        self.lay_out(fonts, at, 0.0, 0.0);
        let Some(line) = self.lines.get(at) else {
            return Rect::default();
        };
        let within = offset.min(line.range.end) - line.range.start;
        let place = |known: &LaidOut| known.paragraph.cursor(within).shifted(known.left, 0.0);
        let place = line.laid_out.as_deref().map_or(Rect::default(), place);
        place.shifted(0.0, line.top)
    }

    /// The offset of the character boundary closest to `point`.
    pub fn offset_at(&mut self, fonts: &mut Fonts, point: Point) -> usize {
        let mut at = self.line_at(point.y);
        loop {
            // The height of what is there may only be guessed.
            self.lay_out(fonts, at, 0.0, 0.0);
            let now = self.line_at(point.y);
            if now == at {
                break;
            }
            at = now;
        }
        let Some(line) = self.lines.get(at) else {
            return 0;
        };
        let within = |known: &LaidOut| {
            let point = Point::new(point.x - known.left, point.y - line.top);
            known.paragraph.offset_at(point)
        };
        line.range.start + line.laid_out.as_deref().map_or(0, within)
    }

    /// Where the cursor comes one row up or down from `offset`. It keeps to a `column`,
    /// which begins where it is.
    pub fn step(
        &mut self,
        fonts: &mut Fonts,
        offset: usize,
        column: &mut Option<f32>,
        up: bool,
    ) -> usize {
        // The rows beside it have to be where they will be.
        let at = self.line_of(offset);
        self.lay_out(fonts, at, 1.0, 1.0);
        let cursor = self.cursor(fonts, offset);
        let x = *column.get_or_insert(cursor.x);
        let y = cursor.center().y + if up { -cursor.h } else { cursor.h };
        if y < 0.0 {
            0
        } else if y > self.height() {
            self.text.len()
        } else {
            self.offset_at(fonts, Point::new(x, y))
        }
    }

    /// Every line that is laid out.
    pub(super) fn laid_out(&self) -> impl Iterator<Item = (&Line, &LaidOut)> {
        let lines = self.lines.iter();
        lines.filter_map(|line| Some((line, line.laid_out.as_deref()?)))
    }

    /// The areas behind the characters in `range`, for what is laid out.
    pub fn marks(&self, range: Range<usize>) -> Vec<Rect> {
        let inside = |line: &Line| {
            let part = range.start.max(line.range.start)..range.end.min(line.range.end);
            part.start.checked_sub(line.range.start)?;
            (!part.is_empty()).then(|| part.start - line.range.start..part.end - line.range.start)
        };
        let marks = self.laid_out().filter_map(|(line, known)| {
            let marks = known.paragraph.marks(inside(line)?).into_iter();
            Some(marks.map(|mark| mark.shifted(known.left, line.top)))
        });
        marks.flatten().collect()
    }
}

impl Ui<'_> {
    /// Shows a text with several lines in an area that scrolls. `content` gets it with
    /// the place where it begins.
    pub(super) fn lines<R>(
        &mut self,
        id: Id,
        area: Rect,
        (text, cursor): (&str, Option<usize>),
        style: Style,
        content: impl FnOnce(&mut Self, &mut Marked, Point) -> R,
    ) -> R {
        let mut marked = self.memory.marked.remove(&id).unwrap_or_default();
        self.hold(id, &mut marked, |_, marked| {
            marked.follow(text, cursor, style)
        });
        self.see_lines(id, area, &mut marked);
        let height = marked.height();
        let result = self.scroll(id, area, height, |ui, whole| {
            // It may just have moved on.
            ui.see_lines(id, area, &mut marked);
            let scale = ui.canvas.scale();
            let tops = ui.scrolled(id);
            let top = (tops[0] * scale).round() / scale;
            let origin = Point::new(whole.x, area.y - top);
            let result = ui.hold(id, &mut marked, |ui, marked| content(ui, marked, origin));
            if ui.is_painting() {
                marked.forget(tops, area.h);
            }
            result
        });
        self.keep_lines(id, marked);
        result
    }

    /// Lays out the lines that can be seen, and those that will be soon.
    fn see_lines(&mut self, id: Id, area: Rect, marked: &mut Marked) {
        let least = if self.far { FAR } else { AROUND };
        let around = least.max(area.h / 2.0);
        self.hold(id, marked, |ui, marked| {
            for Held { line, .. } in marked.held {
                marked.lay_out(ui.canvas.fonts(), line, around, area.h + around);
            }
        });
    }

    /// Scrolls to the cursor after something has changed.
    pub(super) fn show_cursor(
        &mut self,
        id: Id,
        area: Rect,
        (text, cursor): (&str, usize),
        style: Style,
    ) {
        let mut marked = self.memory.marked.remove(&id).unwrap_or_default();
        let place = self.hold(id, &mut marked, |ui, marked| {
            marked.follow(text, Some(cursor), style);
            // Whatever will be beside it has to have its height by then.
            let (fonts, line) = (ui.canvas.fonts(), marked.line_of(cursor));
            marked.lay_out(fonts, line, area.h, area.h);
            marked.cursor(fonts, cursor)
        });
        self.keep_lines(id, marked);
        self.scroll_to(id, area, place.y, place.bottom());
    }

    /// Changes something about a text. What can be seen of it stays where it is, also
    /// when lines above that have another height then.
    fn hold<R>(
        &mut self,
        id: Id,
        marked: &mut Marked,
        change: impl FnOnce(&mut Self, &mut Marked) -> R,
    ) -> R {
        let before = self.scrolled(id);
        let (result, after) = marked.hold(before, |marked| change(self, marked));
        if after != before {
            self.move_scrolled(id, after);
        }
        result
    }

    /// Keeps a text as it is laid out until the next pass.
    pub(super) fn keep_lines(&mut self, id: Id, mut marked: Marked) {
        marked.frame = self.memory.frame;
        self.memory.marked.insert(id, marked);
    }
}

/// A line with nothing in the box at `range`, so that ticking it moves nothing.
fn with_equal_box(line: &str, range: Range<usize>) -> Cow<'_, str> {
    let mut line = Cow::Borrowed(line);
    if let Some((at, sign)) = marks::tick(&line, range) {
        line.to_mut().replace_range(at..at + 1, sign);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Event, Key, Modifiers, bench::Bench, widgets::Field};

    const AREA: Rect = Rect::new(0.0, 0.0, 200.0, 100.0);
    /// What scrolls in there.
    const ROOM: f32 = 84.0;

    /// What the items of lists begin with.
    fn signs(text: &str) -> Vec<Range<usize>> {
        let mut start = 0;
        let lines = text.split('\n').filter_map(|line| {
            let sign = marks::Line::read(line, Block::Text).sign;
            let from = start;
            start += line.len() + 1;
            (sign > 0).then_some(from..from + sign)
        });
        lines.collect()
    }

    /// Lines of many lengths, some of them with letters whose width is hard to guess.
    fn long() -> String {
        let line = |at: usize| match at % 7 {
            0 => String::new(),
            1 => format!("- [ ] {}", "ill ".repeat(at % 40)),
            2 => format!("{at} {}", "WWW MMM ".repeat(at % 11)),
            _ => format!("Line {at}"),
        };
        let lines: Vec<_> = (0..2000).map(line).collect();
        lines.join("\n")
    }

    /// Shows the text after an event, and paints it.
    fn show(bench: &mut Bench, event: Option<Event>, text: &mut String) {
        let field = Field {
            lines: true,
            marks: true,
            ..Field::default()
        };
        if let Some(event) = event {
            let edited = bench.send(event, |ui| ui.field("text", AREA, text, field));
            *text = edited.text.unwrap_or(std::mem::take(text));
        }
        bench.paint(|ui| ui.field("text", AREA, text, field));
    }

    fn click(bench: &mut Bench, x: f32, y: f32, text: &mut String) {
        let (button, held) = (Button::Primary, Modifiers::default());
        let pressed = Event::Pressed {
            button,
            clicks: 1,
            held,
        };
        let moved = Event::Moved(Point::new(x, y));
        for event in [moved, pressed, Event::Released(button)] {
            show(bench, Some(event), text);
        }
    }

    fn opened(text: &mut String) -> Bench {
        let mut bench = Bench::new(200, 100);
        bench.look.pace = 0.0;
        show(&mut bench, None, text);
        bench
    }

    fn id() -> Id {
        Id::new("text").part("lines")
    }

    fn top(bench: &mut Bench) -> f32 {
        // Nothing notices this event, and the pointer stays where it is.
        let event = Event::Released(Button::Secondary);
        bench.send(event, |ui| ui.scrolled(id())[0])
    }

    fn turn(dy: f32) -> Event {
        Event::Scrolled {
            dx: 0.0,
            dy,
            exact: true,
        }
    }

    fn key(key: Key, control: bool) -> Event {
        let mac = cfg!(target_os = "macos");
        let held = Modifiers {
            command: control && mac,
            control: control && !mac,
            ..Modifiers::default()
        };
        Event::Key { key, held }
    }

    /// Goes to the end of the text, or to its start.
    fn jump(bench: &mut Bench, text: &mut String, to_end: bool) {
        let mac = cfg!(target_os = "macos");
        let to = match to_end {
            true if mac => Key::Down,
            true => Key::End,
            false if mac => Key::Up,
            false => Key::Home,
        };
        show(bench, Some(key(to, true)), text);
    }

    #[test]
    fn only_what_is_near_is_laid_out() {
        let mut text = long();
        let mut bench = opened(&mut text);
        let count = |bench: &Bench| bench.memory.marked[&id()].laid_out().count();
        assert!((5..30).contains(&count(&bench)), "{}", count(&bench));
        click(&mut bench, 100.0, 50.0, &mut text);
        for to_end in [true, false, true] {
            jump(&mut bench, &mut text, to_end);
            let height = bench.memory.marked[&id()].height();
            let expected = if to_end { height - ROOM } else { 0.0 };
            assert_eq!(top(&mut bench), expected);
            assert!((5..40).contains(&count(&bench)), "{}", count(&bench));
        }
    }

    #[test]
    fn heights_are_right_once_a_line_was_seen() {
        let mut text = long();
        let mut bench = opened(&mut text);
        show(
            &mut bench,
            Some(Event::Moved(Point::new(50.0, 50.0))),
            &mut text,
        );
        for _ in 0..1000 {
            show(&mut bench, Some(turn(-80.0)), &mut text);
        }
        let expected = Bench::new(200, 100).paint(|ui| {
            let style = ui.look.text(12.5);
            let signs = signs(&text);
            let (width, fonts) = (Some(180.0), ui.canvas.fonts());
            Paragraph::new(fonts, &text, &[], &signs, &style, width, 1.0)
        });
        let marked = &bench.memory.marked[&id()];
        assert_eq!(marked.height(), expected.size().h);
        for line in &marked.lines {
            assert_eq!(line.top, expected.cursor(line.range.start).y);
        }
        let height = marked.height();
        assert_eq!(top(&mut bench), height - ROOM);
    }

    #[test]
    fn what_is_seen_stays_where_it_is() {
        let mut text = long();
        let mut bench = opened(&mut text);
        // On the bar, and on the text as well, for the wheel.
        let at = Point::new(187.0, 50.0);
        show(&mut bench, Some(Event::Moved(at)), &mut text);
        // To somewhere in the middle, where nothing was laid out before.
        let press = Event::Pressed {
            button: Button::Primary,
            clicks: 1,
            held: Modifiers::default(),
        };
        show(&mut bench, Some(press), &mut text);
        show(
            &mut bench,
            Some(Event::Released(Button::Primary)),
            &mut text,
        );
        show(&mut bench, None, &mut text);
        let mut before = top(&mut bench);
        assert!(before > 10_000.0, "{before}");
        for _ in 0..300 {
            let marked = &bench.memory.marked[&id()];
            let line = marked.line_at(before);
            let place = marked.lines[line].top - before;
            show(&mut bench, Some(turn(10.0)), &mut text);
            before = top(&mut bench);
            let moved = bench.memory.marked[&id()].lines[line].top - before;
            assert!((moved - place - 10.0).abs() < 0.01, "{place} {moved}");
        }
    }

    #[test]
    fn typing_lays_out_a_single_line() {
        let mut text = long();
        let mut bench = opened(&mut text);
        let place = |bench: &Bench, line: usize| {
            let line = &bench.memory.marked[&id()].lines[line];
            let known = line.laid_out.as_deref().map(std::ptr::from_ref);
            (line.key, known)
        };
        show(
            &mut bench,
            Some(Event::Moved(Point::new(100.0, 30.0))),
            &mut text,
        );
        let press = Event::Pressed {
            button: Button::Primary,
            clicks: 1,
            held: Modifiers::default(),
        };
        show(&mut bench, Some(press), &mut text);
        show(
            &mut bench,
            Some(Event::Released(Button::Primary)),
            &mut text,
        );
        show(&mut bench, None, &mut text);
        let before = [0, 1, 2, 3, 4].map(|line| place(&bench, line));
        assert!(before.iter().all(|(_, known)| known.is_some()));
        // The cursor is in the second line.
        show(&mut bench, Some(Event::Typed("x".into())), &mut text);
        let after = [0, 1, 2, 3, 4].map(|line| place(&bench, line));
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1].0, before[1].0, "it is the same line");
        assert_eq!(after[2..], before[2..]);
        // Lines that move stay what they are.
        show(&mut bench, Some(key(Key::Enter, false)), &mut text);
        assert_eq!([3, 4, 5].map(|line| place(&bench, line)), after[2..]);
    }

    #[test]
    fn the_cursor_goes_through_all_rows() {
        let text = "one\n\nWWW MMM WWW MMM WWW MMM WWW MMM WWW MMM WWW MMM\r\nlast";
        let mut bench = Bench::new(200, 100);
        bench.paint(|ui| {
            let mut marked = Marked::default();
            let style = Style::new(ui, &ui.look.text(12.5), true, Some(100.0));
            marked.follow(text, None, style);
            let fonts = ui.canvas.fonts();
            let (mut at, mut column, mut rows) = (0, None, vec![0.0]);
            while at < text.len() {
                at = marked.step(fonts, at, &mut column, false);
                rows.push(marked.cursor(fonts, at).y);
            }
            let row = marked.lines[0].height;
            let count = (marked.height() / row).round() as usize;
            assert!(count > 5);
            // The last step is to the end of the last row.
            assert_eq!(rows.len(), count + 1);
            for (index, y) in rows[..count].iter().enumerate() {
                assert_eq!(*y, index as f32 * row);
            }
            column = None;
            for index in (0..count - 1).rev() {
                at = marked.step(fonts, at, &mut column, true);
                assert_eq!(marked.cursor(fonts, at).y, index as f32 * row);
            }
            assert_eq!(marked.step(fonts, 2, &mut None, true), 0);
        });
    }
}
