//! Text that turns into other text.

use crate::{Id, Ui, motion::FRAME};
use oriel_draw::{Rect, TextStyle};
use std::hash::Hash;

/// How long one text takes to make room for the next, in seconds.
const CHANGE: f32 = 0.32;
/// How far text moves meanwhile.
const STEP: f32 = 9.0;

/// Text that was there, and what took its place.
pub(crate) struct Changing {
    now: String,
    before: String,
    /// When it changed.
    since: f64,
    pub(crate) frame: u32,
}

impl Ui<'_> {
    /// Writes one line like [`running_text`](Self::running_text). Other text comes
    /// up from below, while the old one leaves at the top.
    pub fn changing_text(
        &mut self,
        id: impl Hash,
        area: Rect,
        text: &str,
        style: &TextStyle,
        moves: bool,
    ) {
        let id = Id::new(id);
        let (now, frame) = (self.now(), self.memory.frame);
        let seconds = CHANGE * self.look.pace;
        let painting = self.is_painting();
        let known = self.memory.changing.entry(id).or_insert_with(|| Changing {
            now: text.to_string(),
            before: String::new(),
            since: f64::MIN,
            frame,
        });
        known.frame = frame;
        if known.now != text && painting {
            known.before = std::mem::replace(&mut known.now, text.to_string());
            known.since = now;
        }
        let share = if seconds > 0.0 {
            ((now - known.since) as f32 / seconds).min(1.0)
        } else {
            1.0
        };
        if share >= 1.0 {
            known.before.clear();
        }
        if share >= 1.0 || !painting {
            self.running_text(id, area, text, style, moves);
            return;
        }
        let before = known.before.clone();
        self.redraw_at(now + FRAME, area);
        // The old text is gone before the new one has arrived.
        let left = 1.0 - share;
        let (come, go) = (1.0 - left * left * left, (share * 1.8).min(1.0));
        let above = Rect {
            y: area.y - STEP * go,
            ..area
        };
        let below = Rect {
            y: area.y + STEP * (1.0 - come),
            ..area
        };
        self.clipped(area, |ui| {
            ui.faded(1.0 - go, |ui| ui.text(above, &before, style));
            ui.faded(come * share, |ui| {
                ui.running_text(id, below, text, style, moves);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, bench::Bench};

    const AREA: Rect = Rect::new(0.0, 0.0, 80.0, 20.0);

    fn ink(bench: &Bench) -> u64 {
        let pixels = bench.target.pixels().iter();
        pixels.map(|pixel| u64::from(pixel >> 24)).sum()
    }

    fn write(text: &str) -> impl Fn(&mut Ui) {
        move |ui: &mut Ui| {
            let style = ui.look.bold(13.0);
            ui.changing_text("title", AREA, text, &style, true);
        }
    }

    #[test]
    fn events_do_not_take_the_old_text_away() {
        let halfway = |events: usize| {
            let mut bench = Bench::new(80, 20);
            bench.paint(write("one"));
            bench.paint(write("two"));
            bench.now += 0.05;
            for _ in 0..events {
                bench.send(Event::Left, write("two"));
            }
            bench.paint(write("two"));
            bench.target
        };
        assert_eq!(halfway(2), halfway(0));
    }

    #[test]
    fn one_text_turns_into_the_next() {
        let mut bench = Bench::new(80, 20);
        bench.paint(write("one"));
        let one = bench.target.clone();
        assert!(bench.memory.wakes.is_empty(), "it is there at once");
        bench.paint(write("two"));
        assert!(!bench.memory.wakes.is_empty(), "it changes");
        assert_eq!(bench.target, one, "and starts from the old one");
        bench.now += 0.12;
        bench.paint(write("two"));
        assert!(ink(&bench) > 0);
        bench.now += 1.0;
        bench.paint(write("two"));
        assert!(bench.memory.wakes.is_empty());
        let two = bench.target.clone();
        assert_ne!(two, one);
        let mut fresh = Bench::new(80, 20);
        fresh.paint(write("two"));
        assert_eq!(fresh.target, two, "nothing of the old one is left");
    }
}
