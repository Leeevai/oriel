//! Everything that is drawn: the shape, its header and its pages.

use crate::{
    Action, Place, Presence, State, Ui,
    motion::{FRAME, Spring, Tween},
};
use oriel_core::settings::Motion;
use oriel_draw::{Rect, Size};

/// Space around the open panel for its shadow.
const MARGIN: f32 = 30.0;

pub(crate) struct Panel {
    pub place: Place,
    pub presence: Presence,
    pub actions: Vec<Action>,
    width: Spring,
    height: Spring,
    /// 1 while the panel is open, 0 while it is closed.
    shown: Tween,
    /// Everything the shape covered since it started to move.
    trail: Option<Rect>,
}

impl Panel {
    pub fn new(state: &State) -> Self {
        let place = Place::new(&state.screen, &state.settings);
        Self {
            place,
            presence: Presence::default(),
            actions: Vec::new(),
            width: Spring::resting(place.idle.w),
            height: Spring::resting(place.idle.h),
            shown: Tween::default(),
            trail: None,
        }
    }

    /// The size the shape should have.
    fn size(&self, state: &State) -> Size {
        if self.presence.is_open() {
            return self.open_size(state);
        }
        Size {
            w: self.place.idle.w,
            h: self.place.idle.h,
        }
    }

    fn open_size(&self, state: &State) -> Size {
        let width = state.settings.panel.width.max(self.place.idle.w);
        Size { w: width, h: 180.0 }
    }

    /// The shape as it is now, without the curves at its top.
    pub fn body(&self, now: f64) -> Rect {
        let size = Size {
            w: self.width.at(now).max(1.0),
            h: self.height.at(now).max(1.0),
        };
        self.place.body(size)
    }

    /// Pulls the shape to where it should be. `pace` is 0 if nothing should move.
    pub fn aim(&mut self, state: &State, pace: f32, now: f64) {
        let size = self.size(state);
        let (period, damping) = match state.settings.appearance.motion {
            Motion::Smooth => (0.34, 1.0),
            Motion::Snappy => (0.22, 1.0),
            Motion::Bouncy => (0.42, 0.7),
            Motion::Off => (0.0, 1.0),
        };
        if self.is_still(now) {
            self.trail = None;
        }
        if (self.width.target(), self.height.target()) != (size.w, size.h) {
            let body = self.body(now);
            self.trail = Some(self.trail.map_or(body, |trail| trail.union(body)));
            self.width.pull(size.w, period * pace, damping, now);
            self.height.pull(size.h, period * pace, damping, now);
        }
        let shown = if self.presence.is_open() { 1.0 } else { 0.0 };
        if self.shown.target() != shown {
            let seconds = if shown == 1.0 { 0.26 } else { 0.14 };
            self.shown.go(shown, seconds * pace, now);
        }
    }

    /// Whether the shape stopped moving.
    pub fn is_still(&self, now: f64) -> bool {
        self.width.is_done(now) && self.height.is_done(now) && self.shown.is_done(now)
    }

    /// The part of the screen that is needed. It stays the same while the shape
    /// moves, because moving a window takes longer than drawing.
    pub fn window(&self, now: f64) -> Rect {
        let still = self.is_still(now);
        let target = Size {
            w: self.width.target(),
            h: self.height.target(),
        };
        let target = self.place.body(target);
        let all = self
            .trail
            .filter(|_| !still)
            .map_or(target, |trail| trail.union(target));
        let closed = still && self.shown.target() == 0.0;
        let margin = if closed { 1.0 } else { MARGIN };
        let sides = margin + self.place.flare;
        let top = if self.place.hangs { 0.0 } else { margin };
        let (x, y) = ((all.x - sides).floor(), (all.y - top).floor());
        let (right, bottom) = ((all.right() + sides).ceil(), (all.bottom() + margin).ceil());
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Runs everything in one pass.
    pub fn draw(&mut self, ui: &mut Ui, _state: &State) {
        let now = ui.now();
        let (body, window) = (self.body(now), self.window(now));
        let shown = self.shown.at(now);
        if !self.is_still(now) {
            ui.redraw_at(now + FRAME, window);
        }
        let shape = self.place.shape(body, shown);
        let background = ui.look.background;
        ui.canvas.fill(shape, background);
        ui.overlays(window);
    }
}
