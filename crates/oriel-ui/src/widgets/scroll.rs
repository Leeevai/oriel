//! Content that is larger than its area.

use crate::{Event, Id, Ui, motion::FRAME};
use oriel_draw::{Edges, Point, Rect};
use std::hash::Hash;

/// How far something is scrolled.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scroll {
    offset: f32,
    /// Where it is going. The notches of a wheel are smoothed out.
    target: f32,
    /// When it was last drawn.
    drawn: f64,
    /// When it last moved.
    moved: f64,
    /// Where the bar was grabbed, from its top.
    grab: Option<f32>,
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
                scroll.moved = self.now();
                self.event = None;
                self.redraw(area);
            }
        }
        if furthest > 0.0 {
            self.scroll_bar(id, area, height, &mut scroll);
        }
        self.memory.scrolls.insert(id, scroll);
        result
    }

    fn scroll_bar(&mut self, id: Id, area: Rect, height: f32, scroll: &mut Scroll) {
        let id = id.part("bar");
        let track = Rect::new(area.right() - 3.0, area.y + 4.0, 6.0, area.h - 8.0);
        let length = (track.h * area.h / height).max(24.0).min(track.h);
        let furthest = height - area.h;
        let room = (track.h - length).max(1.0);
        let top = track.y + room * scroll.offset / furthest;
        let response = self.interact(id, track.inset_xy(-3.0, 0.0));
        let grab = response.pressed.and(response.drag).map(|at| {
            let from_top = at.y - top;
            if (0.0..length).contains(&from_top) {
                from_top
            } else {
                length / 2.0
            }
        });
        scroll.grab = grab.or(scroll.grab).filter(|_| response.held);
        if let (Some(grab), Some(Point { y, .. })) = (scroll.grab, response.drag) {
            let to = ((y - grab - track.y) / room * furthest).clamp(0.0, furthest);
            (scroll.offset, scroll.target) = (to, to);
            self.redraw(area);
        }
        // It shows itself for a moment after moving.
        let active = response.hovered || response.held;
        let recent = self.now() - scroll.moved < 0.9 && scroll.moved > 0.0;
        let seen = self.ease_bool(id, active || recent, track);
        if recent && self.is_painting() {
            self.redraw_at(scroll.moved + 0.9, track);
        }
        if seen > 0.0 {
            let wide = self.ease_bool(id.part("wide"), active, track);
            let width = 3.0 + 2.0 * wide;
            let bar = Rect::new(track.right() - width, top, width, length);
            let color = self.look.text.faded(0.38 * seen);
            self.canvas.rounded(bar, width / 2.0, color);
        }
    }

    /// Scrolls so far that everything between two positions can be seen. They
    /// are measured from the top of the content.
    pub fn scroll_to(&mut self, id: impl Hash, area: Rect, from: f32, to: f32) {
        let scroll = self.memory.scrolls.entry(Id::new(id)).or_default();
        scroll.target = scroll.target.min(from).max(to - area.h);
        self.redraw(area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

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
            bench.now += 1.0 / 60.0;
        }
        assert_eq!(last, -30.0);
    }

    #[test]
    fn the_bar_can_be_dragged() {
        use crate::{Button, Modifiers};
        let mut bench = Bench::new(50, 40);
        let (button, held) = (Button::Primary, Modifiers::default());
        bench.send(Event::Moved(Point::new(48.0, 6.0)), list);
        bench.send(
            Event::Pressed {
                button,
                clicks: 1,
                held,
            },
            list,
        );
        bench.send(Event::Moved(Point::new(48.0, 39.0)), list);
        assert_eq!(bench.paint(list), -60.0);
        bench.send(Event::Released(button), list);
        bench.paint(|ui| ui.scroll_to("list", AREA, 5.0, 15.0));
        bench.look.pace = 0.0;
        assert_eq!(bench.paint(list), -5.0);
    }
}
