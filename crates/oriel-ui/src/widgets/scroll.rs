//! Content that is larger than its area.

use crate::{Event, Id, Ui, motion::FRAME};
use oriel_draw::{Edges, Rect};
use std::hash::Hash;

/// How far something is scrolled.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scroll {
    offset: f32,
    /// Where it is going. The notches of a wheel are smoothed out.
    target: f32,
    /// When it was last drawn.
    drawn: f64,
}

impl Ui<'_> {
    /// Shows content that is `height` high and can be scrolled if that is more
    /// than `area` has room for. `content` gets the area of all of it, most of
    /// which may be out of sight.
    pub fn scroll<R>(
        &mut self,
        id: impl Hash,
        area: Rect,
        height: f32,
        content: impl FnOnce(&mut Self, Rect) -> R,
    ) -> R {
        let id = Id::new(id);
        let furthest = (height - area.h).max(0.0);
        let mut scroll = self.memory.scrolls.get(&id).copied().unwrap_or_default();
        scroll.target = scroll.target.clamp(0.0, furthest);
        if self.is_painting() {
            let left = scroll.target - scroll.offset;
            if left.abs() > 0.5 && self.look.pace > 0.0 {
                let time = (self.now() - scroll.drawn).clamp(FRAME, 0.05) as f32;
                scroll.offset += left * (1.0 - (-18.0 * time).exp());
                self.redraw_at(self.now() + FRAME, area);
            } else {
                scroll.offset = scroll.target;
            }
            scroll.drawn = self.now();
        }
        scroll.offset = scroll.offset.clamp(0.0, furthest);
        self.memory.scrolls.insert(id, scroll);

        let scale = self.canvas.scale();
        let offset = (scroll.offset * scale).round() / scale;
        let whole = Rect::new(area.x, area.y - offset, area.w, height.max(area.h));
        let result = self.clipped(area, |ui| {
            if furthest > 0.0 {
                let edges = Edges {
                    top: scroll.offset.min(12.0),
                    bottom: (furthest - scroll.offset).min(12.0),
                    ..Edges::default()
                };
                ui.canvas.fade_edges(area, edges);
            }
            content(ui, whole)
        });

        // What is inside comes first: it may scroll itself, or have changed how
        // far this is scrolled.
        let mut scroll = self.memory.scrolls.get(&id).copied().unwrap_or(scroll);
        let pointed = self
            .memory
            .pointer
            .is_some_and(|pointer| area.contains(pointer));
        if let Some(Event::Scrolled { dy, exact, .. }) = self.event
            && pointed
            && furthest > 0.0
        {
            let to = (scroll.target - dy).clamp(0.0, furthest);
            if to != scroll.target {
                scroll.target = to;
                if exact {
                    scroll.offset = to;
                }
                self.event = None;
                self.redraw(area);
            }
        }
        self.memory.scrolls.insert(id, scroll);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;
    use oriel_draw::Point;

    const AREA: Rect = Rect::new(0.0, 0.0, 50.0, 40.0);

    fn list(ui: &mut Ui) -> f32 {
        ui.scroll("list", AREA, 100.0, |_, whole| whole.y)
    }

    fn turn(dy: f32, exact: bool) -> Event {
        Event::Scrolled { dx: 0.0, dy, exact }
    }

    #[test]
    fn content_stops_at_its_ends() {
        let mut bench = Bench::new(50, 40);
        bench.send(turn(-10.0, true), list);
        assert_eq!(bench.paint(list), 0.0, "the pointer is not on it");
        bench.send(Event::Moved(Point::new(20.0, 20.0)), list);
        for (dy, expected) in [(-10.0, -10.0), (-500.0, -60.0), (20.0, -40.0), (500.0, 0.0)] {
            bench.send(turn(dy, true), list);
            assert_eq!(bench.paint(list), expected);
        }
    }

    #[test]
    fn a_wheel_moves_smoothly() {
        let mut bench = Bench::new(50, 40);
        bench.send(Event::Moved(Point::new(20.0, 20.0)), list);
        bench.send(turn(-30.0, false), list);
        let mut last = 0.0;
        for _ in 0..60 {
            let at = bench.paint(list);
            assert!(at <= last, "it goes one way");
            last = at;
            bench.now += FRAME;
        }
        assert_eq!(last, -30.0);
    }
}
