//! Titles that are too long.

use crate::{Id, Ui, motion::FRAME};
use oriel_draw::{Align, Edges, Rect, TextStyle};
use std::hash::Hash;

/// How long the text rests at both ends, in seconds.
const REST: f64 = 2.5;
/// How fast it moves, in units per second.
const SPEED: f64 = 32.0;
/// How often it goes there and back. After that it rests, which saves energy.
const TIMES: f64 = 2.0;

/// How far the text has moved `since` it appeared, and when that changes next.
/// `None` once it has moved often enough.
fn moved(since: f64, far: f64) -> Option<(f64, f64)> {
    let travel = far / SPEED;
    let round = 2.0 * (REST + travel);
    if since >= TIMES * round {
        return None;
    }
    let at = since % round;
    let left = |until: f64| until - at;
    Some(if at < REST {
        (0.0, left(REST))
    } else if at < REST + travel {
        ((at - REST) * SPEED, 0.0)
    } else if at < 2.0 * REST + travel {
        (far, left(2.0 * REST + travel))
    } else {
        ((round - at) * SPEED, 0.0)
    })
}

impl Ui<'_> {
    /// Writes one line of text. If it does not fit and `moves`, it goes to its
    /// end and back a few times, otherwise it is cut off.
    pub fn running_text(
        &mut self,
        id: impl Hash,
        area: Rect,
        text: &str,
        style: &TextStyle,
        moves: bool,
    ) {
        let width = self.canvas.measure(text, style, f32::MAX).w.ceil();
        let far = f64::from(width - area.w);
        let since = self.since(Id::new((id, text)));
        let moved = if far > 0.0 && moves && self.look.pace > 0.0 {
            moved(since, far)
        } else {
            None
        };
        let Some((offset, rests)) = moved else {
            self.text(area, text, style);
            return;
        };
        self.redraw_at(self.now() + rests.max(FRAME), area);
        let (offset, far) = (offset as f32, far as f32);
        self.clipped(area, |ui| {
            let edges = Edges {
                left: offset.min(12.0),
                right: (far - offset).min(12.0),
                ..Edges::default()
            };
            ui.canvas.fade_edges(area, edges);
            let whole = Rect {
                x: area.x - offset,
                w: width + 1.0,
                ..area
            };
            ui.text(whole, text, &style.align(Align::Left));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn goes_to_the_end_and_back_twice() {
        let far = SPEED * 3.0;
        let at = |since| moved(since, far).map(|(offset, _)| offset.round());
        assert_eq!(at(1.0), Some(0.0));
        assert_eq!(at(REST + 1.5), Some((far / 2.0).round()));
        assert_eq!(at(REST + 4.0), Some(far));
        assert_eq!(at(2.0 * REST + 4.5), Some((far / 2.0).round()));
        assert_eq!(at(2.0 * REST + 6.0 + 1.0), Some(0.0), "the second time");
        assert_eq!(at(4.0 * REST + 12.0), None);
        assert_eq!(
            moved(1.0, far),
            Some((0.0, REST - 1.0)),
            "nothing to draw while it rests"
        );
    }

    #[test]
    fn only_long_text_moves() {
        let mut bench = Bench::new(100, 20);
        let area = Rect::new(0.0, 0.0, 100.0, 20.0);
        let style = bench.look.text(12.0);
        let mut wakes = |text: &str, moves| {
            bench.paint(|ui| ui.running_text(1, area, text, &style, moves));
            !bench.memory.wakes.is_empty()
        };
        let long = "a title that is far too long for its place";
        assert!(wakes(long, true));
        assert!(!wakes(long, false));
        assert!(!wakes("short", true));
    }
}
