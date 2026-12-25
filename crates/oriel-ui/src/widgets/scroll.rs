//! Content that is larger than its area.

use crate::{Event, Id, Key, Modifiers, Ui, motion::FRAME, ui::NEXT};
use oriel_draw::{Edges, Point, Rect};
use std::hash::Hash;

/// How far an arrow key scrolls.
const LINE: f32 = 44.0;
/// How far content fades at an edge where it goes on. That is about a row, so that also
/// one that ends right there says so.
const FADE: f32 = 36.0;
/// How long the bar can be seen after its content came or moved, in seconds.
const SHOWS: f64 = 0.9;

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

/// What a key would scroll.
pub(crate) struct Offer {
    id: Id,
    area: Rect,
    by: f32,
    furthest: f32,
    /// Whether the keyboard acts on something in it.
    keyed: bool,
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
        self.scroll_along(Way::Down, Id::new(id), area, height, None, content)
    }

    /// The same, but a part of the content does not fade where it is right at an edge. It
    /// comes with how much that counts, from 0 to 1.
    pub(crate) fn scroll_around<R>(
        &mut self,
        id: Id,
        area: Rect,
        height: f32,
        part: Option<(Rect, f32)>,
        content: impl FnOnce(&mut Self, Rect) -> R,
    ) -> R {
        self.scroll_along(Way::Down, Id::new(id), area, height, part, content)
    }

    /// The same for content that is `width` wide and goes from left to right.
    pub fn scroll_across<R>(
        &mut self,
        id: impl Hash,
        area: Rect,
        width: f32,
        content: impl FnOnce(&mut Self, Rect) -> R,
    ) -> R {
        self.scroll_along(Way::Across, Id::new(id), area, width, None, content)
    }

    fn scroll_along<R>(
        &mut self,
        way: Way,
        id: Id,
        area: Rect,
        length: f32,
        part: Option<(Rect, f32)>,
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
            let first = scroll.drawn != self.now();
            if self.look.pace == 0.0 || (first && left.abs() <= 0.5) {
                scroll.offset = scroll.target;
            } else if first {
                let time = (self.now() - scroll.drawn).clamp(FRAME, 0.05) as f32;
                scroll.offset += left * (1.0 - (-18.0 * time).exp());
            }
            scroll.drawn = self.now();
            if scroll.offset != scroll.target {
                self.redraw_at(self.now() + FRAME, area);
            }
        }
        scroll.offset = scroll.offset.clamp(0.0, furthest);
        self.memory.scrolls.insert(id, scroll);

        let offset = self.scrolled_by(&scroll);
        let fade = fade(room);
        let (mut before, mut after) = (
            scroll.offset.min(fade),
            (furthest - scroll.offset).min(fade),
        );
        if let Some((part, share)) = part {
            let near = |fade: f32, far: f32| fade + share * (fade.min(far.abs()) - fade);
            before = near(before, part.y - scroll.offset);
            after = near(after, scroll.offset + room - part.bottom());
        }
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
        let (result, keyed) = self.with_keys(|ui| {
            ui.clipped(area, |ui| {
                if furthest > 0.0 {
                    ui.canvas.fade_edges(area, edges);
                }
                content(ui, whole)
            })
        });
        self.reach = reach;
        if let (false, Some(at)) = (known, self.memory.arrival) {
            // Something in it has the keyboard now, or has just opened.
            let (from, to) = match way {
                Way::Down => (at.y - whole.y, at.bottom() - whole.y),
                Way::Across => (at.x - whole.x, at.right() - whole.x),
            };
            self.scroll_into(id, area, room, from.max(0.0), to);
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
        if furthest > 0.0 {
            self.offer_keys(way, id, area, furthest, keyed);
            self.scroll_bar(way, id, area, length, &mut scroll);
        }
        self.memory.scrolls.insert(id, scroll);
        result
    }

    /// Draws the bar beside the content, or below what goes from left to right.
    fn scroll_bar(&mut self, way: Way, id: Id, area: Rect, length: f32, scroll: &mut Scroll) {
        let id = id.part("bar");
        let (track, room) = match way {
            Way::Down => {
                let track = Rect::new(area.right() - 3.0, area.y + 4.0, 6.0, area.h - 8.0);
                (track, area.h)
            }
            Way::Across => {
                let track = Rect::new(area.x + 4.0, area.bottom() - 3.0, area.w - 8.0, 6.0);
                (track, area.w)
            }
        };
        // From here on, everything is measured along the track.
        let (all, near) = match way {
            Way::Down => (track.h, track.inset_xy(-3.0, 0.0)),
            Way::Across => (track.w, track.inset_xy(0.0, -3.0)),
        };
        let along = |at: Point| match way {
            Way::Down => at.y - track.y,
            Way::Across => at.x - track.x,
        };
        let size = (all * room / length).max(24.0).min(all);
        let furthest = length - room;
        let free = (all - size).max(1.0);
        let start = free * scroll.offset / furthest;
        let response = self.interact(id, near);
        let grab = response.pressed.and(response.drag).map(|at| {
            let from_start = along(at) - start;
            if (0.0..size).contains(&from_start) {
                from_start
            } else {
                size / 2.0
            }
        });
        scroll.grab = grab.or(scroll.grab).filter(|_| response.held);
        if let (Some(grab), Some(at)) = (scroll.grab, response.drag) {
            let to = ((along(at) - grab) / free * furthest).clamp(0.0, furthest);
            (scroll.offset, scroll.target) = (to, to);
            self.redraw(area);
        }
        // It shows itself for a moment after moving, and when it was not there before.
        let active = response.hovered || response.held;
        let came = self.now() - self.since(id);
        let ends = came.max(scroll.moved) + SHOWS;
        let recent = self.now() < ends;
        let seen = self.ease_bool(id, active || recent, track);
        if recent && self.is_painting() {
            self.redraw_at(ends, track);
        }
        if seen > 0.0 {
            let wide = self.ease_bool(id.part("wide"), active, track);
            let width = 3.0 + 2.0 * wide;
            let bar = match way {
                Way::Down => Rect::new(track.right() - width, track.y + start, width, size),
                Way::Across => Rect::new(track.x + start, track.bottom() - width, size, width),
            };
            let color = self.look.text.faded(0.38 * seen);
            self.canvas.rounded(bar, width / 2.0, color);
        }
    }

    /// Notes what the arrow keys and their neighbours would scroll, if nothing else
    /// wants them. `keyed` is whether the keyboard acts on something in it.
    fn offer_keys(&mut self, way: Way, id: Id, area: Rect, furthest: f32, keyed: bool) {
        let Some(Event::Key { key, held }) = self.event else {
            return;
        };
        if held != Modifiers::default() {
            return;
        }
        let room = match way {
            Way::Down => area.h,
            Way::Across => area.w,
        };
        // Some of what was seen before stays there.
        let page = (room - 2.0 * fade(room)).max(LINE);
        let by = match (key, way) {
            (Key::Up, Way::Down) | (Key::Left, Way::Across) => -LINE,
            (Key::Down, Way::Down) | (Key::Right, Way::Across) => LINE,
            (Key::PageUp, _) => -page,
            (Key::PageDown, _) => page,
            (Key::Home, _) => -furthest,
            (Key::End, _) => furthest,
            _ => return,
        };
        // What the keyboard is in comes first, and otherwise what is largest.
        let better = self.offer.as_ref().is_none_or(|other| {
            let larger = area.w * area.h > other.area.w * other.area.h;
            !other.keyed && (keyed || larger)
        });
        if better {
            self.offer = Some(Offer {
                id,
                area,
                by,
                furthest,
                keyed,
            });
        }
    }

    /// Scrolls with a key that nothing on the page took.
    pub(crate) fn scroll_with_keys(&mut self) {
        let Some(to) = self.offer.take().filter(|_| self.event.is_some()) else {
            return;
        };
        let now = self.now();
        if let Some(scroll) = self.memory.scrolls.get_mut(&to.id) {
            scroll.target = (scroll.target + to.by).clamp(0.0, to.furthest);
            scroll.moved = now;
            self.event = None;
            self.redraw(to.area);
        }
    }

    /// Scrolls so far that everything between two positions can be seen. They
    /// are measured from the top of the content.
    pub fn scroll_to(&mut self, id: impl Hash, area: Rect, from: f32, to: f32) {
        let clear = clear(area.h, to - from);
        self.scroll_into(Id::new(id), area, area.h, from - clear, to + clear);
    }

    /// The same for content that goes from left to right.
    pub fn scroll_across_to(&mut self, id: impl Hash, area: Rect, from: f32, to: f32) {
        let clear = clear(area.w, to - from);
        self.scroll_into(Id::new(id), area, area.w, from - clear, to + clear);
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

    /// How far something is scrolled, and where it is going.
    pub(super) fn scrolled(&self, id: impl Hash) -> [f32; 2] {
        let scroll = self.memory.scrolls.get(&Id::new(id));
        let scroll = scroll.copied().unwrap_or_default();
        [scroll.offset, scroll.target]
    }

    /// Goes along with content that has moved, so that it looks the same.
    pub(super) fn move_scrolled(&mut self, id: impl Hash, [offset, target]: [f32; 2]) {
        let scroll = self.memory.scrolls.entry(Id::new(id)).or_default();
        (scroll.offset, scroll.target) = (offset, target);
    }

    /// How far something is scrolled now, as it can be seen.
    pub(crate) fn seen_scrolled(&self, id: impl Hash) -> f32 {
        let scroll = self.memory.scrolls.get(&Id::new(id));
        scroll.map_or(0.0, |scroll| self.scrolled_by(scroll))
    }

    /// The same in whole pixels.
    fn scrolled_by(&self, scroll: &Scroll) -> f32 {
        let scale = self.canvas.scale();
        (scroll.offset * scale).round() / scale
    }

    /// Has a part of content that is `height` high begin at `y`, or as close to that as
    /// it takes to see all of it. It is measured from the top of the content.
    pub(crate) fn scroll_back(
        &mut self,
        id: impl Hash,
        area: Rect,
        height: f32,
        part: Rect,
        y: f32,
    ) {
        let offset = (part.y - (y - area.y))
            .max(part.bottom() - area.h)
            .min(part.y)
            .clamp(0.0, (height - area.h).max(0.0));
        self.move_scrolled(id, [offset, offset]);
    }

    fn scroll_into(&mut self, id: Id, area: Rect, room: f32, from: f32, to: f32) {
        let scroll = self.memory.scrolls.entry(id).or_default();
        scroll.target = scroll.target.min(from).max(to - room);
        self.redraw(area);
    }
}

/// How long each of `count` things is that follow each other with a `gap`. They share the
/// `room` and are between `least` and `most`. If that is too much for it, one of them is cut
/// in the middle at the edge, which says that they go on. Where hardly one has room, they
/// are a bit shorter for that.
pub(crate) fn each(count: usize, room: f32, gap: f32, (least, most): (f32, f32)) -> f32 {
    let share = (room + gap) / count.max(1) as f32 - gap;
    if share >= least {
        return share.min(most);
    }
    let whole = ((room + gap) / (least + gap) - 0.5).floor().max(1.0);
    let length = (room - whole * gap) / (whole + 0.5);
    if length < 0.8 * least {
        return least.min(room);
    }
    length
}

/// How far the edges fade in an area that has some `room`.
fn fade(room: f32) -> f32 {
    FADE.min(room / 4.0)
}

/// How far something of some `length` has to be from the edges to be seen as a whole.
fn clear(room: f32, length: f32) -> f32 {
    fade(room).min((room - length) / 2.0).max(0.0)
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
        let mut last = 0.0;
        // The bar can be seen for almost a second longer.
        for _ in 0..70 {
            bench.now += 0.02;
            let place = bench.paint(list);
            assert_eq!(bench.paint(list), place, "the other part");
            assert!(place <= last, "it goes one way");
            last = place;
        }
        assert_eq!(last, -40.0);
        assert!(bench.memory.wakes.is_empty(), "it has arrived");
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
                    let held = Modifiers {
                        shift,
                        ..Default::default()
                    };
                    let key = Key::Tab;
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

    fn press(key: Key) -> Event {
        let held = Modifiers::default();
        Event::Key { key, held }
    }

    #[test]
    fn keys_scroll_what_has_no_list() {
        let mut bench = Bench::new(50, 40);
        bench.look.pace = 0.0;
        let row = |ui: &mut Ui| ui.scroll_across("row", AREA, 200.0, |_, whole| whole.x);
        for (key, down, across) in [
            (Key::Down, -LINE, 0.0),
            (Key::Right, -LINE, -LINE),
            (Key::Up, 0.0, -LINE),
            (Key::End, -60.0, -150.0),
            (Key::Left, -60.0, LINE - 150.0),
            (Key::PageUp, LINE - 60.0, 2.0 * LINE - 150.0),
            (Key::Home, 0.0, 0.0),
        ] {
            bench.send(press(key), list);
            bench.send(press(key), row);
            assert_eq!(bench.paint(list), down, "{key:?}");
            assert_eq!(bench.paint(row), across, "{key:?}");
        }
        let taken = |ui: &mut Ui| {
            ui.event = None;
            list(ui)
        };
        bench.send(press(Key::Down), taken);
        assert_eq!(bench.paint(list), 0.0, "somebody else used it");
    }

    #[test]
    fn keys_scroll_where_the_keyboard_is() {
        const SMALL: Rect = Rect::new(60.0, 0.0, 30.0, 40.0);
        let mut bench = Bench::new(100, 40);
        bench.look.pace = 0.0;
        let both = |ui: &mut Ui| {
            let large = list(ui);
            let small = ui.scroll("small", SMALL, 190.0, |ui, whole| {
                let row = Rect { h: 20.0, ..whole };
                let mut response = ui.interact(Id::new("button"), row);
                ui.focusable(Id::new("button"), row, &mut response);
                whole.y
            });
            [large, small]
        };
        bench.send(press(Key::Down), both);
        assert_eq!(bench.paint(both), [-LINE, 0.0], "the largest one");
        bench.send(press(Key::Tab), both);
        bench.settle(|ui| {
            both(ui);
        });
        bench.send(press(Key::Down), both);
        // The button came into sight with what follows it.
        let came = 20.0 + NEXT - 40.0;
        assert_eq!(bench.paint(both), [-LINE, -came - LINE]);
    }

    #[test]
    fn the_bar_shows_itself_for_a_moment_and_then_rests() {
        let row = |ui: &mut Ui| ui.scroll_across("row", AREA, 100.0, |_, whole| whole.x);
        for (page, x, y) in [
            (&list as &dyn Fn(&mut Ui) -> f32, 51, 8),
            (&row as &dyn Fn(&mut Ui) -> f32, 8, 41),
        ] {
            let mut bench = Bench::new(60, 50);
            let seen = |bench: &Bench| bench.target.row(y)[x] != 0;
            bench.paint(page);
            assert!(seen(&bench), "when it comes");
            assert_eq!(bench.memory.wakes.len(), 1);
            // Something else is painted in between.
            bench.now += 0.5;
            bench.paint(page);
            assert!(seen(&bench));
            let start = bench.now;
            let next = |bench: &Bench| {
                let wakes = bench.memory.wakes.iter().map(|(time, _)| *time);
                wakes.min_by(f64::total_cmp)
            };
            while let Some(next) = next(&bench) {
                assert!(next > bench.now && next < start + 0.7, "it ends");
                bench.now = next;
                bench.target.reset(60, 50);
                bench.paint(page);
            }
            assert!(!seen(&bench));
        }
    }

    #[test]
    fn what_does_not_fit_is_cut_in_the_middle() {
        let limits = (80.0, 112.0);
        for (count, length) in [(1, 112.0), (3, 112.0), (4, 84.0)] {
            assert_eq!(each(count, 348.0, 4.0, limits), length, "{count}");
        }
        assert_eq!(each(4, 88.0, 4.0, limits), 80.0, "no room for half of one");
        assert_eq!(each(4, 60.0, 4.0, limits), 60.0, "hardly room for one");
        for room in 101..900 {
            let room = room as f32;
            let length = each(40, room, 4.0, limits);
            let shown = room % (length + 4.0) / length;
            assert!((0.49..0.51).contains(&shown), "{shown} at {room}");
            assert!((64.0..140.0).contains(&length), "{length} at {room}");
        }
    }

    #[test]
    fn what_ends_at_the_edge_fades_there_if_more_follows() {
        let mut bench = Bench::new(50, 100);
        let area = Rect::new(0.0, 0.0, 50.0, 100.0);
        let mut ink = |rows: usize| {
            bench.target.reset(50, 100);
            bench.paint(|ui| {
                ui.scroll("ink", area, 25.0 * rows as f32, |ui, whole| {
                    ui.canvas.rect(whole, oriel_draw::Color::WHITE);
                });
            });
            [60, 90, 98].map(|y: usize| bench.target.row(y)[10] >> 24)
        };
        assert_eq!(ink(4), [255; 3], "all of it is there");
        let [above, last, edge] = ink(5);
        assert_eq!(above, 255);
        assert!(last < 130 && edge < 30, "{last} {edge}");
    }

    #[test]
    fn a_part_that_is_right_at_an_edge_does_not_fade() {
        let mut bench = Bench::new(50, 100);
        let area = Rect::new(0.0, 0.0, 50.0, 100.0);
        let mut edges = |part: Rect, share: f32| {
            bench.target.reset(50, 100);
            bench.paint(|ui| {
                ui.start_scrolled(Id::new("ink"), area, 150.0);
                let part = Some((part, share));
                ui.scroll_around(Id::new("ink"), area, 300.0, part, |ui, whole| {
                    ui.canvas.rect(whole, oriel_draw::Color::WHITE);
                });
            });
            [1, 98].map(|y: usize| bench.target.row(y)[10] >> 24)
        };
        let part = |from: f32, to: f32| Rect::new(0.0, from, 50.0, to - from);
        assert_eq!(edges(part(100.0, 200.0), 1.0), [255; 2]);
        let [top, bottom] = edges(part(100.0, 160.0), 1.0);
        assert!(top == 255 && bottom < 30, "{top} {bottom}");
        assert!(edges(part(40.0, 260.0), 1.0).iter().all(|ink| *ink < 30));
        let half = edges(part(100.0, 200.0), 0.5);
        assert!(half.iter().all(|ink| (10..60).contains(ink)), "{half:?}");
        assert!(edges(part(100.0, 200.0), 0.0).iter().all(|ink| *ink < 30));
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
        use crate::Button;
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
        bench.paint(|ui| ui.scroll_to("list", AREA, 25.0, 35.0));
        bench.look.pace = 0.0;
        assert_eq!(bench.paint(list), -15.0, "clear of the edge that fades");
    }
}
