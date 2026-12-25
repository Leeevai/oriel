//! The window of the panel.

use super::{
    Globals, State,
    buffers::Buffers,
    screens::{Output, Scale, Screens},
};
use crate::{Frame, linux::desktop::News};
use oriel_draw::{PxRect, Rect};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_callback::{self, WlCallback},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    fractional_scale::v1::client::wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    viewporter::client::wp_viewport::WpViewport,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

/// A window that cannot be seen is not asked for frames. Movements go on slowly.
const HIDDEN: Duration = Duration::from_millis(100);
/// How large a window is that has to grow, in logical units, so that it does not
/// have to grow with every frame of a movement.
const ROOMY: (i32, i32) = (880, 420);

/// Where something is, in whole logical units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Room {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Room {
    /// The smallest one that has some pixels of the screen in it, and that begins
    /// and ends between pixels.
    fn around(area: PxRect, scale: Scale) -> Self {
        let step = scale.step();
        let pixels = scale.pixels(step);
        let low = |px: i32| px.div_euclid(pixels) * step;
        let high = |px: i32| (px + pixels - 1).div_euclid(pixels) * step;
        let (x, y) = (low(area.x0), low(area.y0));
        let (right, bottom) = (high(area.x1), high(area.y1));
        Self {
            x,
            y,
            w: (right - x).max(step),
            h: (bottom - y).max(step),
        }
    }

    /// One with room to grow, for the same pixels.
    fn roomy(area: PxRect, scale: Scale) -> Self {
        let pixels = |units: i32| (units as f32 * scale.factor()) as i32;
        let middle = (area.x0 + area.x1) / 2;
        let half = (area.width() as i32).max(pixels(ROOMY.0)) / 2 + 1;
        let height = (area.height() as i32).max(pixels(ROOMY.1));
        let large = PxRect::new(middle - half, area.y0, middle + half, area.y0 + height);
        Self::around(large.union(area), scale)
    }

    /// The largest one in an area. Units have no parts here, and a little less than the
    /// panel is better than more.
    fn inside(area: Rect) -> Self {
        let (x, y) = (area.x.ceil() as i32, area.y.ceil() as i32);
        Self {
            x,
            y,
            w: (area.right().floor() as i32 - x).max(0),
            h: (area.bottom().floor() as i32 - y).max(0),
        }
    }

    /// The same place, counted from where another one begins.
    fn seen_from(self, other: Self) -> Self {
        let (x, y) = (self.x - other.x, self.y - other.y);
        Self { x, y, ..self }
    }

    fn pixels(self, scale: Scale) -> PxRect {
        let (x, y) = (scale.pixels(self.x), scale.pixels(self.y));
        let (w, h) = (scale.pixels(self.w), scale.pixels(self.h));
        PxRect::new(x, y, x + w, y + h)
    }
}

/// What an answer of the compositor is about.
pub(super) enum Question {
    /// It is time for the next frame.
    Frame,
    /// Where the window is was heard. Positions count from there now.
    Room,
}

struct Window {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    viewport: Option<WpViewport>,
    fraction: Option<WpFractionalScaleV1>,
    /// The number of the screen it is on.
    screen: u32,
    scale: Scale,
    /// Where it was before the compositor had heard of all changes, and where it
    /// is now.
    rooms: VecDeque<Room>,
    /// Whether the compositor said that it can be shown.
    ready: bool,
    buffers: Buffers,
    /// What has not been shown yet.
    fresh: Vec<PxRect>,
    /// Where clicks are for the panel, and for what is beside it.
    body: Option<[Room; 2]>,
}

#[derive(Default)]
pub(super) struct Panel {
    window: Option<Window>,
    /// The screen that it is on, or will be on when it can be seen again. This is
    /// what the program calls it.
    pub display: usize,
    /// Whether the window goes above those that have the whole screen. Then this
    /// program has to know of them itself.
    pub above_all: bool,
    keys: Option<KeyboardInteractivity>,
    /// Whether the program wants to hear of every frame.
    animates: bool,
    /// Whether the compositor was asked for the next one.
    asked: bool,
    /// When to go on without an answer.
    late: Option<Instant>,
    /// How long a frame is shown, in seconds.
    period: f64,
}

impl Panel {
    pub fn surface(&self) -> Option<&WlSurface> {
        self.window.as_ref().map(|window| &window.surface)
    }

    pub fn output<'a>(&self, screens: &'a Screens) -> Option<&'a Output> {
        self.window.as_ref()?;
        self.home(screens)
    }

    /// The screen that it is on, or will be on when it can be seen again.
    pub fn home<'a>(&self, screens: &'a Screens) -> Option<&'a Output> {
        screens.get(self.display)
    }

    pub fn scale(&self) -> f32 {
        let window = self.window.as_ref();
        window.map_or(1.0, |window| window.scale.factor())
    }

    /// Where the window begins, as far as the compositor knows, in logical units
    /// from the top left of the screen.
    pub fn origin(&self) -> (f32, f32) {
        let room = self.window.as_ref().and_then(|window| window.rooms.front());
        room.map_or((0.0, 0.0), |room| (room.x as f32, room.y as f32))
    }

    pub fn present(
        &mut self,
        conn: &Connection,
        globals: &Globals,
        screens: &Screens,
        queue: &QueueHandle<State>,
        frame: &Frame,
    ) {
        let Some(output) = screens.get(frame.display) else {
            return self.hide();
        };
        self.display = frame.display;
        self.period = output.period();
        let scale = screens.scale_of(output);
        let px = |units: f32| (units * scale.factor()).round() as i32;
        let (x, y) = (px(frame.area.x), px(frame.area.y));
        let (width, height) = (frame.pixels.width() as i32, frame.pixels.height() as i32);
        let area = PxRect::new(x, y, x + width, y + height);
        let same = |window: &Window| window.screen == output.number && window.scale == scale;
        if !self.window.as_ref().is_some_and(same) {
            self.hide();
            self.window = Some(self.open(globals, queue, output, scale, area));
        }
        let Some(window) = &mut self.window else {
            return;
        };
        let room = window.room().pixels(scale);
        if room.union(area) != room {
            window.move_to(conn, queue, Room::roomy(area, scale));
        }
        let room = window.room();
        let origin = room.pixels(scale);
        let at = (area.x0 - origin.x0, area.y0 - origin.y0);
        let fresh = window
            .buffers
            .draw(globals, queue, frame.pixels, at, frame.changed);
        window.fresh.extend(fresh.unwrap_or_default());
        let body = [frame.body, frame.beside].map(|part| Room::inside(part).seen_from(room));
        window.set_body(globals, queue, body);
        self.show(queue);
    }

    /// Asks the compositor for a place on a screen.
    fn open(
        &self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        output: &Output,
        scale: Scale,
        area: PxRect,
    ) -> Window {
        let number = output.number;
        let surface = globals.compositor.create_surface(queue, ());
        let fraction = globals.scales.as_ref();
        let fraction = fraction.filter(|_| globals.has_fractions());
        let layer = if self.above_all {
            Layer::Overlay
        } else {
            Layer::Top
        };
        let name = "oriel".into();
        let mut window = Window {
            layer: globals.layers.get_layer_surface(
                &surface,
                Some(&output.output),
                layer,
                name,
                queue,
                (),
            ),
            viewport: globals
                .viewporter
                .as_ref()
                .map(|viewporter| viewporter.get_viewport(&surface, queue, ())),
            fraction: fraction.map(|manager| manager.get_fractional_scale(&surface, queue, number)),
            surface,
            screen: number,
            scale,
            rooms: VecDeque::from([Room::around(area, scale)]),
            ready: false,
            buffers: Buffers::default(),
            fresh: Vec::new(),
            body: None,
        };
        window.layer.set_anchor(Anchor::Top | Anchor::Left);
        // It does not make room for others, and others do not for it.
        window.layer.set_exclusive_zone(-1);
        if let Some(keys) = self.keys {
            window.layer.set_keyboard_interactivity(keys);
        }
        window.place();
        window.surface.commit();
        window
    }

    /// Shows what was drawn, as soon as that is possible.
    fn show(&mut self, queue: &QueueHandle<State>) {
        let Some(window) = &mut self.window else {
            return;
        };
        if !window.ready {
            return;
        }
        if !window.fresh.is_empty()
            && let Some(buffer) = window.buffers.last()
        {
            window.surface.attach(Some(&buffer.buffer), 0, 0);
            buffer.lend();
            for area in window.fresh.drain(..) {
                let (width, height) = (area.width() as i32, area.height() as i32);
                window
                    .surface
                    .damage_buffer(area.x0, area.y0, width, height);
            }
        }
        if self.animates && !std::mem::replace(&mut self.asked, true) {
            window.surface.frame(queue, Question::Frame);
            self.late = Some(Instant::now() + HIDDEN);
        }
        window.surface.commit();
    }

    pub fn hide(&mut self) {
        self.window = None;
        (self.asked, self.late) = (false, None);
        if self.animates {
            self.late = Some(Instant::now() + HIDDEN);
        }
    }

    /// Whether and how the panel gets the keyboard.
    pub fn set_keys(&mut self, keys: KeyboardInteractivity) {
        if self.keys.replace(keys) == Some(keys) {
            return;
        }
        if let Some(window) = &self.window {
            window.layer.set_keyboard_interactivity(keys);
            window.surface.commit();
        }
    }

    pub fn animate(
        &mut self,
        conn: &Connection,
        globals: &Globals,
        queue: &QueueHandle<State>,
        on: bool,
    ) {
        self.animates = on;
        if !on {
            self.late = None;
            self.settle(conn, globals, queue);
        } else if !self.asked {
            if self.window.is_some() {
                self.show(queue);
            }
            self.late = Some(Instant::now() + HIDDEN);
        }
    }

    /// A panel that has come to rest does not need room to grow.
    fn settle(&mut self, conn: &Connection, globals: &Globals, queue: &QueueHandle<State>) {
        let Some(window) = self.window.as_mut().filter(|window| window.ready) else {
            return;
        };
        let origin = window.room().pixels(window.scale);
        let size = |area: PxRect| area.width() * area.height();
        if size(window.buffers.area()) * 6 > size(origin) {
            return;
        }
        let Some((pixels, content)) = window.buffers.content() else {
            return;
        };
        let (x, y) = (origin.x0 + content.x0, origin.y0 + content.y0);
        let (width, height) = (content.width() as i32, content.height() as i32);
        let area = PxRect::new(x, y, x + width, y + height);
        let before = window.room();
        let room = Room::around(area, window.scale);
        window.move_to(conn, queue, room);
        let origin = room.pixels(window.scale);
        let at = (area.x0 - origin.x0, area.y0 - origin.y0);
        let fresh = window.buffers.draw(globals, queue, &pixels, at, &[]);
        window.fresh.extend(fresh.unwrap_or_default());
        if let Some(body) = window.body {
            let moved = room.seen_from(before);
            window.set_body(globals, queue, body.map(|part| part.seen_from(moved)));
        }
        self.show(queue);
    }

    pub fn due(&self) -> Option<Instant> {
        self.late
    }

    /// Goes on without the compositor if it does not ask for frames.
    pub fn tick(&mut self, news: &mut Vec<News>) {
        let now = Instant::now();
        if self.late.is_some_and(|late| late <= now) {
            self.late = Some(now + HIDDEN);
            news.push(News::Frame(0.0));
        }
    }
}

impl Window {
    /// Where it is, or will be.
    fn room(&self) -> Room {
        self.rooms.back().copied().unwrap_or_default()
    }

    /// Moves it, with a new size.
    fn move_to(&mut self, conn: &Connection, queue: &QueueHandle<State>, room: Room) {
        self.rooms.push_back(room);
        self.buffers = Buffers::default();
        self.fresh.clear();
        self.place();
        // What the pointer does until then is told from the old place.
        conn.display().sync(queue, Question::Room);
    }

    /// Tells the compositor where it is, for the next commit.
    fn place(&mut self) {
        let Room { x, y, w, h } = self.room();
        self.layer.set_size(w as u32, h as u32);
        self.layer.set_margin(y, 0, 0, x);
        match &self.viewport {
            Some(viewport) => viewport.set_destination(w, h),
            None => self.surface.set_buffer_scale(self.scale.0 / 120),
        }
        let area = self.room().pixels(self.scale);
        self.buffers = Buffers::new((area.width(), area.height()));
    }

    /// Clicks outside of this are for what is behind.
    fn set_body(&mut self, globals: &Globals, queue: &QueueHandle<State>, body: [Room; 2]) {
        if self.body == Some(body) {
            return;
        }
        self.body = Some(body);
        let region = globals.compositor.create_region(queue, ());
        for part in body {
            region.add(part.x, part.y, part.w, part.h);
        }
        self.surface.set_input_region(Some(&region));
        region.destroy();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(fraction) = &self.fraction {
            fraction.destroy();
        }
        if let Some(viewport) = &self.viewport {
            viewport.destroy();
        }
        self.layer.destroy();
        self.surface.destroy();
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if state.outside.heard(&state.globals, queue, layer, &event) {
            return;
        }
        let window = state.panel.window.as_mut();
        let Some(window) = window.filter(|window| window.layer == *layer) else {
            return;
        };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                if !std::mem::replace(&mut window.ready, true) {
                    state.panel.show(queue);
                }
            }
            // The screen is gone, or somebody else wants the place.
            zwlr_layer_surface_v1::Event::Closed => {
                state.panel.hide();
                state.news.push(News::Displays);
            }
            _ => {}
        }
    }
}

impl Dispatch<WpFractionalScaleV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && state.screens.tell(*number, Scale(scale as i32))
        {
            state.news.push(News::Displays);
        }
    }
}

impl Dispatch<WlCallback, Question> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        question: &Question,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_callback::Event::Done { .. } = event else {
            return;
        };
        let panel = &mut state.panel;
        match question {
            Question::Room => {
                if let Some(window) = panel.window.as_mut().filter(|w| w.rooms.len() > 1) {
                    window.rooms.pop_front();
                }
            }
            Question::Frame => {
                panel.asked = false;
                if panel.animates {
                    panel.late = Some(Instant::now() + HIDDEN);
                    let ahead = panel.period;
                    state.news.push(News::Frame(ahead));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_begins_and_ends_between_pixels() {
        for scale in [120, 150, 180, 210, 240, 132, 130, 360] {
            let scale = Scale(scale);
            for area in [
                PxRect::new(853, 0, 1067, 31),
                PxRect::new(-7, 3, 1, 4),
                PxRect::new(601, 0, 1319, 262),
            ] {
                let room = Room::around(area, scale);
                let pixels = room.pixels(scale);
                assert_eq!(pixels.union(area), pixels, "{room:?} has {area:?} in it");
                let exact = pixels.width() as f32 / scale.factor();
                assert!((exact - room.w as f32).abs() < 0.01, "{room:?}");
                let spare = pixels.width() - area.width();
                assert!(spare < 2 * scale.pixels(scale.step()) as usize);
            }
        }
    }

    #[test]
    fn clicks_are_for_whole_units_inside_of_an_area() {
        let window = Room {
            x: 600,
            y: 0,
            w: 700,
            h: 400,
        };
        let part = Room::inside(Rect::new(640.3, 90.0, 320.4, 40.6)).seen_from(window);
        assert_eq!((part.x, part.y, part.w, part.h), (41, 90, 319, 40));
        let nothing = Room::inside(Rect::default()).seen_from(window);
        assert_eq!((nothing.w, nothing.h), (0, 0));
    }

    #[test]
    fn a_roomy_one_stays_around_the_middle() {
        let area = PxRect::new(860, 0, 1060, 32);
        let room = Room::roomy(area, Scale(120));
        assert_eq!(room.x + room.w / 2, 960);
        assert!(room.w >= ROOMY.0 && room.h >= ROOMY.1);
        let large = PxRect::new(100, 0, 1820, 900);
        let room = Room::roomy(large, Scale(120)).pixels(Scale(120));
        assert_eq!(room.union(large), room);
    }
}
