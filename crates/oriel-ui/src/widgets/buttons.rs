//! Things to click.

use crate::{Id, Pointer, Response, Ui};
use oriel_draw::{Align, Icon, Rect};
use std::hash::Hash;

/// How much a button stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// For what most people want to do here.
    Accent,
    /// For what cannot be undone.
    Danger,
}

impl Ui<'_> {
    /// An area that lights up under the pointer. Draw its content on top.
    pub fn tile(&mut self, id: impl Hash, area: Rect, radius: f32) -> Response {
        let id = Id::new(id);
        let mut response = self.interact(id, area);
        self.focusable(id, area, &mut response);
        self.point_with(&response, Pointer::Hand);
        let lit = self.ease_bool(id, response.hovered, area);
        if lit > 0.0 {
            let color = if response.held {
                self.look.fill_strong
            } else {
                self.look.fill
            };
            self.canvas.rounded(area, radius, color.faded(lit));
        }
        self.focus_ring(&response, area, radius);
        response
    }

    /// A button with a word or two on it.
    pub fn button(&mut self, id: impl Hash, area: Rect, label: &str, tone: Tone) -> bool {
        let id = Id::new(id);
        let mut response = self.interact(id, area);
        self.focusable(id, area, &mut response);
        self.point_with(&response, Pointer::Hand);
        let lit = self.ease_bool(id, response.hovered, area);
        let look = self.look;
        let (fill, strong, text) = match tone {
            Tone::Plain => (look.fill, look.fill_strong, look.text),
            Tone::Accent => (
                look.accent,
                look.accent.mix(look.text, 0.18),
                look.on_accent,
            ),
            Tone::Danger => (look.bad.faded(0.2), look.bad.faded(0.34), look.bad),
        };
        let body = if response.held { area.inset(0.5) } else { area };
        let radius = (body.h / 2.0).min(9.0);
        self.canvas.rounded(body, radius, fill.mix(strong, lit));
        self.focus_ring(&response, area, radius);
        let style = look.text(12.0).weight(550).align(Align::Center);
        let style = oriel_draw::TextStyle {
            color: text,
            ..style
        };
        self.text(area.inset_xy(6.0, 0.0), label, &style);
        response.clicked
    }

    /// How wide a button has to be for its label.
    pub fn button_width(&mut self, label: &str) -> f32 {
        let style = self.look.text(12.0).weight(550);
        self.canvas.measure(label, &style, f32::MAX).w.ceil() + 24.0
    }

    /// How far something gives way under the finger, from 0 to 1.
    pub fn pressed(&mut self, id: Id, response: &Response, area: Rect) -> f32 {
        let down = response.held && response.hovered;
        self.ease_from(id.part("pressed"), 0.0, f32::from(down), 0.1, area)
    }

    /// A button with an icon of `size`. It is brighter while it is `on`.
    pub fn icon_button(
        &mut self,
        id: impl Hash,
        area: Rect,
        icon: Icon,
        size: f32,
        on: bool,
    ) -> Response {
        let id = Id::new(id);
        let side = area.w.min(area.h);
        let area = area.centered(side, side);
        let response = self.tile(id, area, side * 0.36);
        let look = self.look;
        let lit = self.ease_bool(id.part("icon"), on || response.hovered, area);
        let color = look.text.faded(0.5).mix(look.text, lit);
        let size = size * (1.0 - 0.1 * self.pressed(id, &response, area));
        self.canvas
            .icon(area.centered(size, size), icon, look.icons, color);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn a_button_can_be_clicked_and_lights_up() {
        let mut bench = Bench::new(80, 30);
        let area = Rect::new(10.0, 5.0, 60.0, 20.0);
        let page = |ui: &mut Ui| ui.button("save", area, "Save", Tone::Plain);
        bench.paint(page);
        let before = bench.target.row(8)[40];
        assert!(!bench.click(5.0, 15.0, page));
        assert!(bench.click(40.0, 15.0, page));
        bench.paint(page);
        bench.now += 1.0;
        bench.paint(page);
        assert_ne!(bench.target.row(8)[40], before);
    }
}
