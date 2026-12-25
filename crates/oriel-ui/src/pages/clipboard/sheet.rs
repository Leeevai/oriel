//! A text of any length, of which only what can be seen is laid out.

use crate::{Id, Ui};
use oriel_draw::{Edges, Paragraph, Point, Rect, TextStyle};
use std::ops::Range;

/// How much is laid out at once, in bytes.
const PART: usize = 1200;
/// How much more is laid out than can be seen, so that one swipe does not come to the end
/// of it. It is a multiple of what can be.
const AHEAD: f32 = 3.0;
/// What is scrolled.
const SCROLL: &str = "clip-sheet";

/// A text, and how it is written.
#[derive(Clone, Copy)]
pub(super) struct Writing<'a> {
    pub text: &'a str,
    /// A number that other texts do not have.
    pub digest: u64,
    pub style: &'a TextStyle,
    pub width: f32,
}

impl Writing<'_> {
    fn lay(&self, ui: &mut Ui, range: Range<usize>) -> Paragraph {
        let scale = ui.canvas.scale();
        let (text, width) = (&self.text[range], Some(self.width));
        Paragraph::new(ui.canvas.fonts(), text, &[], &[], self.style, width, scale)
    }

    /// Where the part ends that begins at `start`, and where the next one begins. A line
    /// that is longer than a part goes on in the next one.
    fn part(&self, start: usize) -> (usize, usize) {
        let limit = start + PART;
        if limit >= self.text.len() {
            return (self.text.len(), self.text.len());
        }
        let whole = |at: &usize| self.text.is_char_boundary(*at);
        let limit = (start..=limit).rev().find(whole).unwrap_or(limit);
        let Some(end) = self.text[start..limit].rfind('\n') else {
            return (limit, limit);
        };
        let line = &self.text[start..start + end];
        (start + line.trim_end_matches('\r').len(), start + end + 1)
    }
}

struct Part {
    range: Range<usize>,
    /// How much of it is shown, in bytes. The rest begins the next part.
    shown: usize,
    top: f32,
    height: f32,
    /// Only while it is in sight.
    laid: Option<Paragraph>,
}

/// What was laid out of a text.
#[derive(Default)]
pub(super) struct Sheet {
    key: Option<Id>,
    parts: Vec<Part>,
    /// Up to where in the text that goes, and how high it is.
    end: usize,
    height: f32,
    /// The lowest place that was in sight.
    seen: f32,
}

impl Sheet {
    /// Lays the text out down to a height, or to its end. Returns how high it is then.
    pub fn reach(&mut self, ui: &mut Ui, writing: Writing, height: f32) -> f32 {
        let numbers = [writing.width, writing.style.size, ui.canvas.scale()].map(f32::to_bits);
        let fonts = ui.canvas.fonts().version();
        let key = Some(Id::new((writing.digest, numbers, fonts)));
        if self.key != key {
            *self = Self {
                key,
                ..Self::default()
            };
            ui.memory.scrolls.remove(&Id::new(SCROLL));
        }
        while self.height < height && self.end < writing.text.len() {
            self.add(ui, writing);
        }
        self.height
    }

    fn add(&mut self, ui: &mut Ui, writing: Writing) {
        let start = self.end;
        let (end, next) = writing.part(start);
        let laid = writing.lay(ui, start..end);
        let last = laid.cursor(end - start);
        let mut part = Part {
            range: start..end,
            shown: end - start,
            top: self.height,
            height: last.bottom(),
            laid: None,
        };
        self.end = next;
        if next == end && end < writing.text.len() && last.y > 0.0 {
            // The last row is not full yet, so the next part begins with it.
            let at = |x| laid.offset_at(Point::new(x, last.center().y));
            let row = at(0.0).min(at(writing.width));
            if row > 0 {
                (part.shown, part.height) = (row, last.y);
                self.end = start + row;
            }
        }
        part.laid = Some(laid);
        self.height += part.height;
        self.parts.push(part);
    }

    /// Draws what is between two heights, with the top of the text at `origin`.
    pub fn draw(&mut self, ui: &mut Ui, writing: Writing, origin: Point, seen: Range<f32>) {
        if ui.describes() {
            self.say(ui, writing, origin);
        }
        if !ui.is_painting() {
            return;
        }
        for part in &mut self.parts {
            if part.top + part.height <= seen.start || part.top >= seen.end {
                part.laid = None;
                continue;
            }
            let range = part.range.clone();
            let laid = part.laid.get_or_insert_with(|| writing.lay(ui, range));
            let origin = Point::new(origin.x, origin.y + part.top);
            let (shown, color) = (part.shown, writing.style.color);
            ui.canvas
                .paragraph(origin, laid, |at| (at < shown).then_some(color));
        }
    }

    /// Has a screen reader read it, part after part.
    fn say(&self, ui: &mut Ui, writing: Writing, origin: Point) {
        for part in &self.parts {
            let place = Rect::new(origin.x, origin.y + part.top, writing.width, part.height);
            if ui.sees(place) {
                let start = part.range.start;
                ui.describe_text(&writing.text[start..start + part.shown], place);
            }
        }
    }

    /// Shows the text in a place where it can be scrolled.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, writing: Writing) {
        let ahead = self.seen.max(area.h) + AHEAD * area.h;
        let height = self.reach(ui, writing, ahead);
        ui.scroll(SCROLL, area, height, |ui, full| {
            let top = area.y - full.y;
            self.seen = top + area.h;
            self.draw(ui, writing, Point::new(full.x, full.y), top..top + area.h);
        });
    }

    /// Shows the beginning of the text.
    pub fn glance(&mut self, ui: &mut Ui, area: Rect, writing: Writing) {
        let height = self.reach(ui, writing, area.h + 1.0);
        ui.clipped(area, |ui| {
            let bottom = (height - area.h).clamp(0.0, 12.0);
            let edges = Edges {
                bottom,
                ..Edges::default()
            };
            ui.canvas.fade_edges(area, edges);
            self.draw(ui, writing, Point::new(area.x, area.y), 0.0..area.h);
        });
    }

    /// How high the text is, as far as it was laid out.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Scrolls by so much of what can be seen.
    pub fn turn(&self, ui: &mut Ui, area: Rect, share: f32) {
        let top = self.seen - area.h;
        let from = if share < 0.0 { top } else { self.seen };
        let to = from + share * area.h;
        ui.scroll_to(
            SCROLL,
            area,
            from.min(to).max(0.0),
            from.max(to).min(self.height),
        );
    }

    /// How many parts are laid out right now.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.parts.iter().filter(|part| part.laid.is_some()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;
    use oriel_draw::Color;

    const STYLE: TextStyle = TextStyle::new(12.5, Color::WHITE).lines(0);
    const AREA: Rect = Rect::new(0.0, 0.0, 200.0, 100.0);

    fn writing(text: &str) -> Writing<'_> {
        Writing {
            text,
            digest: 1,
            style: &STYLE,
            width: AREA.w,
        }
    }

    #[test]
    fn the_parts_of_a_text_look_like_all_of_it() {
        let words = "Somebody had to look at every single stone, and nobody minded. ";
        let lines = "  one\n\ntwo\r\n";
        for text in [
            words.repeat(90),
            lines.repeat(400),
            words.repeat(30) + "\n" + &lines.repeat(150) + &words.repeat(40),
            "0123456789abcdefghijkl".repeat(200),
            "夜に駆ける".repeat(300),
        ] {
            let text = text.trim_end();
            let mut sheet = Sheet::default();
            let writing = writing(text);
            let (height, whole) = Bench::new(200, 100).paint(|ui| {
                let whole = writing.lay(ui, 0..text.len());
                (sheet.reach(ui, writing, f32::MAX), whole.size().h)
            });
            assert!(sheet.parts.len() > 1);
            assert!(
                (height - whole).abs() < 0.5,
                "{height} and {whole}: {text:.20}"
            );
            let mut next = 0;
            for part in &sheet.parts {
                let between = &text[next..part.range.start];
                assert!(["", "\n", "\r\n"].contains(&between), "{between:?}");
                next = part.range.start + part.shown;
            }
            assert_eq!(next, text.len());
        }
    }

    #[test]
    fn ten_megabytes_are_only_read_as_far_as_they_are_seen() {
        let text =
            "Everything that is here is copied, and nobody reads all of it. ".repeat(160_000);
        let (mut sheet, writing) = (Sheet::default(), writing(&text));
        let mut bench = Bench::new(200, 100);
        bench.paint(|ui| sheet.show(ui, AREA, writing));
        assert!(sheet.end < 20 * PART && sheet.kept() <= 2);
        for _ in 0..30 {
            bench.send(crate::Event::Left, |ui| sheet.turn(ui, AREA, 0.9));
            for _ in 0..40 {
                bench.now += 0.05;
                bench.paint(|ui| sheet.show(ui, AREA, writing));
            }
        }
        assert!(sheet.seen > 25.0 * AREA.h, "{}", sheet.seen);
        assert!(sheet.end < 40 * PART && sheet.kept() <= 2);
        // Another one begins at its top.
        let other = Writing {
            digest: 2,
            ..writing
        };
        bench.paint(|ui| sheet.show(ui, AREA, other));
        assert_eq!(sheet.seen, AREA.h);
    }
}
