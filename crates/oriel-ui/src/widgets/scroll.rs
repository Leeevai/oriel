//! Content that is larger than its area.

use crate::{Event, Id, Ui, motion::FRAME};
use oriel_draw::{Edges, Point, Rect};
use std::hash::Hash;

/// How much is shown next to what the keyboard went to. Any row is less than that.
const NEXT: f32 = 48.0;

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

/// Which way content goes on.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Down,
    Across,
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
        self.scroll_along(Way::Down, Id::new(id), area, height, content)
    }

    /// The same for content that is `width` wide and goes from left to right.
    pub fn scroll_across<R>(
        &mut self,
        id: impl Hash,
        area: Rect,
        width: f32,
        content: impl FnOnce(&mut Self, Rect) -> R,
    ) -> R {
        self.scroll_along(Way::Across, Id::new(id), area, width, content)
    }

    fn scroll_along<R>(
        &mut self,
        way: Way,
        id: Id,
        area: Rect,
        length: f32,
        content: impl FnOnce(&mut Self, Rect) -> R,
    ) -> R {
        let room = match way {
            Way::Down => area.h,
            Way::Across => area.w,
        };
        let furthest = (length - room).max(0.0);
        let mut scroll = self.memory.scrolls.get(&id).copied().unwrap_or_default();
        scroll.target = scroll.target.clamp(0.0, furthest);
        if self.is_painting() {
            let left = scroll.target - scroll.offset;
            // A frame may be painted in parts, and those have to fit together.
            if scroll.drawn != self.now() {
                if left.abs() > 0.5 && self.look.pace > 0.0 {
                    let time = (self.now() - scroll.drawn).clamp(FRAME, 0.05) as f32;
                    scroll.offset += left * (1.0 - (-18.0 * time).exp());
                } else {
                    scroll.offset = scroll.target;
                }
                scroll.drawn = self.now();
            }
            if scroll.offset != scroll.target {
                self.redraw_at(self.now() + FRAME, area);
            }
        }
        scroll.offset = scroll.offset.clamp(0.0, furthest);
        self.memory.scrolls.insert(id, scroll);

        let scale = self.canvas.scale();
        let offset = (scroll.offset * scale).round() / scale;
        let (before, after) = (
            scroll.offset.min(12.0),
            (furthest - scroll.offset).min(12.0),
        );
        let (whole, edges) = match way {
            Way::Down => (
                Rect::new(area.x, area.y - offset, area.w, length.max(room)),
                Edges {
                    top: before,
                    bottom: after,
                    ..Edges::default()
                },
            ),
            Way::Across => (
                Rect::new(area.x - offset, area.y, length.max(room), area.h),
                Edges {
                    left: before,
                    right: after,
                    ..Edges::default()
                },
            ),
        };
        let known = self.memory.arrival.is_some();
        // The keyboard can be ahead of what is on its way into sight.
        let ahead = NEXT + (scroll.target - scroll.offset).abs();
        let reach = std::mem::replace(&mut self.reach, ahead);
        let result = self.clipped(area, |ui| {
            if furthest > 0.0 {
                ui.canvas.fade_edges(area, edges);
            }
            content(ui, whole)
        });
        self.reach = reach;
        if let (false, Some(at)) = (known, self.memory.arrival) {
            // Something in it has the keyboard now. What comes next should be seen too.
            let (from, to) = match way {
                Way::Down => (at.y - whole.y, at.bottom() - whole.y),
                Way::Across => (at.x - whole.x, at.right() - whole.x),
            };
            self.scroll_into(id, area, room, (from - NEXT).max(0.0), to + NEXT);
        }

        // What is inside comes first: it may scroll itself, or have changed how
        // far this is scrolled.
        let mut scroll = self.memory.scrolls.get(&id).copied().unwrap_or(scroll);
        let pointed = self
            .memory
            .pointer
            .is_some_and(|pointer| area.contains(pointer));
        if let Some(Event::Scrolled { dx, dy, exact }) = self.event
            && pointed
            && furthest > 0.0
        {
            let by = match way {
                Way::Down => dy,
                // A wheel only goes up and down.
                Way::Across if dx.abs() > dy.abs() => dx,
                Way::Across => dy,
            };
            let to = (scroll.target - by).clamp(0.0, furthest);
            // What is left of a swipe after the end was reached is not for the pages.
            let coasts = way == Way::Across && self.now() - scroll.moved < 0.3;
            if to != scroll.target || coasts {
                scroll.target = to;
                if exact {
                    scroll.offset = to;
                }
                scroll.moved = self.now();
                self.event = None;
                self.redraw(area);
            }
        }
        if furthest > 0.0 && way == Way::Down {
            self.scroll_bar(id, area, length, &mut scroll);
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
        self.scroll_into(Id::new(id), area, area.h, from, to);
    }

    /// The same for content that goes from left to right.
    pub fn scroll_across_to(&mut self, id: impl Hash, area: Rect, from: f32, to: f32) {
        self.scroll_into(Id::new(id), area, area.w, from, to);
    }

    /// Begins with some position in the middle of `area`, or as close to it as
    /// that can be. It is measured from the top of the content.
    pub(crate) fn start_scrolled(&mut self, id: impl Hash, area: Rect, middle: f32) {
        let offset = (middle - area.h / 2.0).max(0.0);
        let scroll = Scroll {
            offset,
            target: offset,
            ..Scroll::default()
        };
        self.memory.scrolls.insert(Id::new(id), scroll);
    }

    fn scroll_into(&mut self, id: Id, area: Rect, room: f32, from: f32, to: f32) {
        let scroll = self.memory.scrolls.entry(id).or_default();
        scroll.target = scroll.target.min(from).max(to - room);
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
    fn a_wheel_moves_content_that_goes_across() {
        let mut bench = Bench::new(50, 40);
        let row = |ui: &mut Ui| ui.scroll_across("row", AREA, 80.0, |_, whole| whole.x);
        bench.send(Event::Moved(Point::new(20.0, 20.0)), row);
        bench.send(turn(-12.0, true), row);
        assert_eq!(bench.paint(row), -12.0);
        let side = Event::Scrolled {
            dx: -100.0,
            dy: 3.0,
            exact: true,
        };
        bench.send(side.clone(), row);
        assert_eq!(bench.paint(row), -30.0, "it stops at the end");
        let left = |bench: &mut Bench| {
            bench.send(side.clone(), |ui| {
                row(ui);
                ui.event.is_some()
            })
        };
        assert!(!left(&mut bench), "the swipe is still going on");
        bench.now += 1.0;
        assert!(left(&mut bench), "a new one may turn the page");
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
    fn all_parts_of_a_frame_show_the_same_place() {
        let mut bench = Bench::new(50, 40);
        bench.send(Event::Moved(Point::new(20.0, 20.0)), list);
        bench.send(turn(-40.0, false), list);
        let mut places = vec![0.0];
        while places.last() != Some(&-40.0) {
            bench.now += 0.02;
            let place = bench.paint(list);
            assert!(place < places[places.len() - 1], "{places:?}, {place}");
            assert_eq!(bench.paint(list), place, "the other part");
            assert!(place == -40.0 || !bench.memory.wakes.is_empty());
            places.push(place);
        }
        assert!(places.len() > 5, "{places:?}");
    }

    #[test]
    fn the_keyboard_reaches_every_row_and_brings_it_into_sight() {
        let area = Rect::new(0.0, 0.0, 50.0, 90.0);
        let rows = |ui: &mut Ui| {
            ui.scroll("rows", area, 600.0, |ui, whole| {
                for n in 0..20 {
                    let row = Rect::new(0.0, whole.y + 30.0 * n as f32, 50.0, 30.0);
                    if ui.sees(row) {
                        let id = Id::new(n);
                        let mut response = ui.interact(id, row);
                        ui.focusable(id, row, &mut response);
                    }
                }
                whole.y
            })
        };
        // Once as fast as it goes, and once with a picture of every step.
        for paints in [false, true] {
            let mut bench = Bench::new(50, 90);
            for (shift, order) in [(false, 0..20), (true, 0..19)] {
                let mut order: Vec<i32> = order.collect();
                if shift {
                    order.reverse();
                }
                for n in order {
                    let held = crate::Modifiers {
                        shift,
                        ..Default::default()
                    };
                    let key = crate::Key::Tab;
                    bench.send(Event::Key { key, held }, rows);
                    while std::mem::take(&mut bench.memory.again) {
                        bench.send(Event::FilesLeft, rows);
                    }
                    assert_eq!(bench.memory.focus, Some(Id::new(n)));
                    for _ in 0..if paints { 30 } else { 0 } {
                        bench.now += 0.03;
                        bench.paint(rows);
                    }
                    let top = bench.paint(rows) + 30.0 * n as f32;
                    let seen = (0.0..=60.0).contains(&top);
                    assert!(seen || !paints, "{n} is at {top}");
                }
            }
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
