//! Everything that is drawn: the shape, its header and its pages.

use crate::{Action, Place, Presence, State, Ui};
use oriel_draw::{Rect, Size};

pub(crate) struct Panel {
    pub place: Place,
    pub presence: Presence,
    pub actions: Vec<Action>,
}

impl Panel {
    pub fn new(state: &State) -> Self {
        let place = Place::new(&state.screen, &state.settings);
        Self {
            place,
            presence: Presence::default(),
            actions: Vec::new(),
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

    /// The shape without the curves at its top.
    pub fn body(&self, state: &State) -> Rect {
        self.place.body(self.size(state))
    }

    /// The part of the screen that is needed.
    pub fn window(&self, state: &State) -> Rect {
        let body = self.body(state);
        let top = if self.place.hangs { 0.0 } else { 1.0 };
        let (x, y) = (
            (body.x - self.place.flare - 1.0).floor(),
            (body.y - top).floor(),
        );
        let right = (body.right() + self.place.flare + 1.0).ceil();
        Rect::new(x, y, right - x, (body.bottom() + 1.0).ceil() - y)
    }

    /// Runs everything in one pass.
    pub fn draw(&mut self, ui: &mut Ui, state: &State) {
        let open = if self.presence.is_open() { 1.0 } else { 0.0 };
        let shape = self.place.shape(self.body(state), open);
        let background = ui.look.background;
        ui.canvas.fill(shape, background);
        ui.overlays(self.window(state));
    }
}
