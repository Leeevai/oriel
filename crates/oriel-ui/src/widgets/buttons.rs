//! Things to click.

use crate::{Id, Pointer, Response, Ui};
use oriel_draw::{Align, Color, Icon, Rect};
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
    pub fn tile(&mut self, id: Id, area: Rect, radius: f32) -> Response {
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
                look.accent.mix(look.on_accent.readable(), 0.18),
                look.on_accent,
            ),
            Tone::Danger => (
                look.danger,
                look.danger.mix(Color::WHITE, 0.1),
                Color::WHITE,
            ),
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
        let color = look.symbol.mix(look.text, lit);
        let size = size * (1.0 - 0.1 * self.pressed(id, &response, area));
        self.canvas
            .icon(area.centered(size, size), icon, look.icons, color);
        response
    }

    /// A button that copies something, and says so for a moment. Returns whether it
    /// was clicked.
    pub fn copy_button(&mut self, id: impl Hash, area: Rect, size: f32) -> bool {
        let id = Id::new(id);
        let done = self.memory.copied_at.filter(|(copied, at)| {
            // It says so for a moment.
            *copied == id && self.now() < at + COPIED
        });
        let icon = if done.is_some() {
            Icon::Check
        } else {
            Icon::Copy
        };
        let response = self.icon_button(id, area, icon, size, done.is_some());
        if let Some((_, at)) = done {
            self.redraw_at(at + COPIED, area);
            self.label(&response, "Copied");
        } else {
            self.tip(&response, area, "Copy");
        }
        if response.clicked {
            self.memory.copied_at = Some((id, self.now()));
            self.redraw(area);
        }
        response.clicked
    }
}

/// How long a button says that something was copied, in seconds.
const COPIED: f64 = 1.4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn a_button_says_for_a_moment_that_it_copied() {
        let mut bench = Bench::new(30, 30);
        let area = Rect::new(3.0, 3.0, 24.0, 24.0);
        let page = |ui: &mut Ui| ui.copy_button("copy", area, 14.0);
        bench.paint(page);
        let before = bench.target.clone();
        assert!(bench.click(15.0, 15.0, page));
        bench.send(crate::Event::Left, page);
        bench.now += 0.5;
        bench.paint(page);
        assert_ne!(bench.target, before);
        bench.now += COPIED;
        bench.paint(page);
        bench.now += 1.0;
        bench.paint(page);
        assert_eq!(bench.target, before);
    }

    #[test]
    fn what_deletes_something_can_be_read_on_every_theme() {
        let area = Rect::new(0.0, 0.0, 120.0, 28.0);
        let page = |ui: &mut Ui| ui.button("delete", area, "Delete", Tone::Danger);
        for theme in oriel_core::themes::THEMES {
            let mut appearance = oriel_core::settings::Appearance::default();
            theme.apply(&mut appearance);
            for contrast in [false, true] {
                let wishes = crate::Wishes {
                    contrast,
                    ..Default::default()
                };
                let mut bench = Bench::new(120, 28);
                bench.look = crate::Look::new(&appearance, None, wishes);
                for pointer in [None, Some(oriel_draw::Point::new(4.0, 14.0))] {
                    let event = pointer.map_or(crate::Event::Left, crate::Event::Moved);
                    bench.send(event, page);
                    bench.paint(page);
                    bench.now += 1.0;
                    bench.paint(page);
                    // Far from the word, and the brightest part of it.
                    let color = |pixel: u32| {
                        let [_, r, g, b] = pixel.to_be_bytes();
                        Color::rgb(r, g, b)
                    };
                    let ground = color(bench.target.row(14)[8]);
                    let word = bench.target.row(14).iter().map(|pixel| color(*pixel));
                    let word = word.map(|word| word.contrast(ground)).fold(1.0, f32::max);
                    let least = if contrast { 7.0 } else { 4.5 };
                    assert!(word >= least, "{word} on {}", theme.name);
                }
            }
        }
    }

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
