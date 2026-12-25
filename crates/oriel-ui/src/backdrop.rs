//! What is behind the content: the shape itself, its shadow and its edge.

use crate::{State, Ui};
use oriel_draw::{Color, Rect, Shape};

/// Draws the shape, which is `open` to some extent from 0 to 1.
pub(crate) fn draw(ui: &mut Ui, shape: Shape, _body: Rect, open: f32, state: &State) {
    if !ui.is_painting() {
        return;
    }
    let appearance = &state.settings.appearance;
    let look = ui.look;
    if open > 0.0 {
        let shadow = Color::BLACK.faded(open * appearance.shadow / 100.0);
        ui.canvas.shadow(shape, 18.0, shadow);
    }
    ui.canvas.fill(shape, look.background);
    let border = open * appearance.border / 100.0;
    if border > 0.0 {
        ui.canvas.outline(shape, 1.0, look.text.faded(border * 0.8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const BODY: Rect = Rect::new(40.0, 0.0, 120.0, 80.0);

    /// Draws the open panel and returns the colour at a place.
    fn at(state: &State, x: usize, y: usize) -> u32 {
        let mut bench = Bench::new(200, 140);
        bench.look = crate::Look::new(&state.settings.appearance, None, false);
        let shape = Shape::Rounded(BODY, 0.0.into());
        bench.paint(|ui| draw(ui, shape, BODY, 1.0, state));
        bench.target.row(y)[x]
    }

    fn state(change: impl FnOnce(&mut Settings)) -> State {
        let mut settings = Settings::default();
        change(&mut settings);
        let size = Size { w: 200.0, h: 140.0 };
        State::new(
            settings,
            Screen {
                size,
                scale: 1.0,
                notch: None,
            },
        )
    }

    #[test]
    fn the_shadow_is_around_the_shape() {
        let with = state(|settings| settings.appearance.shadow = 80.0);
        assert!(at(&with, 100, 90) >> 24 > 40);
        assert_eq!(at(&with, 2, 138) >> 24, 0, "but not everywhere");
        let without = state(|settings| settings.appearance.shadow = 0.0);
        assert_eq!(at(&without, 100, 90), 0);
        assert_eq!(at(&without, 100, 40), 0xFF00_0000);
    }
}
