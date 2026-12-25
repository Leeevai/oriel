//! What is behind the content: the shape itself, its shadow and its edge.

use crate::{State, Ui};
use oriel_core::settings::Background;
use oriel_draw::{Color, Paint, Point, Rect, Shape};

/// Draws the shape, which is `open` to some extent from 0 to 1.
pub(crate) fn draw(ui: &mut Ui, shape: Shape, body: Rect, open: f32, state: &State) {
    if !ui.is_painting() {
        return;
    }
    let appearance = &state.settings.appearance;
    let look = ui.look;
    if open > 0.0 {
        let glow = look.accent.faded(open * appearance.glow / 100.0);
        ui.canvas.shadow(shape, 26.0, glow);
        let shadow = Color::BLACK.faded(open * appearance.shadow / 100.0);
        ui.canvas.shadow(shape, 18.0, shadow);
    }
    // The closed shape hides behind a real notch, so it has to be black there.
    let closed = if state.screen.notch.is_some() {
        Color::BLACK
    } else {
        look.background
    };
    let plain = closed.mix(look.background, open);
    match appearance.background {
        Background::Solid => ui.canvas.fill(shape, plain),
        Background::Gradient => {
            ui.canvas.fill(shape, plain);
            let second = Color::from_hex(&appearance.gradient_color).unwrap_or(look.background);
            let colors = [look.background.faded(open), second.faded(open)];
            ui.canvas
                .fill(shape, slanted(body, appearance.gradient_angle, &colors));
        }
        Background::Artwork => {
            ui.canvas.fill(shape, plain);
            if let Some(cover) = &state.cover {
                let strength = open * appearance.artwork_strength / 100.0;
                let picture = cover.ambient.clone();
                ui.faded(strength, |ui| {
                    ui.canvas.fill(
                        shape,
                        Paint::Stretch {
                            picture,
                            area: body,
                        },
                    );
                });
                // The top stays as it is, to go with the edge of the screen.
                let upper = Rect {
                    h: body.h * 0.7,
                    ..body
                };
                let colors = [plain, plain.faded(0.0)];
                ui.canvas.fill(shape, Paint::vertical(upper, &colors));
            }
        }
    }
    if appearance.opacity < 100.0 && open > 0.0 {
        let seen = 1.0 - open * (1.0 - appearance.opacity / 100.0);
        ui.canvas.see_through(shape, seen);
    }
    let border = open * appearance.border / 100.0;
    if border > 0.0 {
        ui.canvas.outline(shape, 1.0, look.text.faded(border * 0.8));
    }
}

/// A gradient across `area`. At 180° it goes from top to bottom, at 90° from
/// left to right.
fn slanted(area: Rect, degrees: f32, colors: &[Color]) -> Paint {
    let (sin, cos) = degrees.to_radians().sin_cos();
    // As long as needed to reach the corners, like in CSS.
    let half = (area.w * sin.abs() + area.h * cos.abs()) / 2.0;
    let center = area.center();
    Paint::Linear {
        from: Point::new(center.x - sin * half, center.y + cos * half),
        to: Point::new(center.x + sin * half, center.y - cos * half),
        ramp: oriel_draw::Ramp::even(colors),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cover, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::{Picture, Pixmap, Size};
    use std::sync::Arc;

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
        assert!(at(&with, 100, 82) >> 24 > 40, "just below it");
        assert_eq!(at(&with, 2, 138) >> 24, 0, "but not everywhere");
        let without = state(|settings| settings.appearance.shadow = 0.0);
        assert_eq!(at(&without, 100, 82), 0);
        assert_eq!(at(&without, 100, 40), 0xFF00_0000);
    }

    #[test]
    fn a_gradient_goes_where_it_points() {
        let blue = |angle: f32| {
            state(|settings| {
                settings.appearance.background = Background::Gradient;
                settings.appearance.gradient_color = "#0000ff".into();
                settings.appearance.gradient_angle = angle;
            })
        };
        let down = blue(180.0);
        assert!(at(&down, 100, 75) & 0xFF > at(&down, 100, 5) & 0xFF);
        let right = blue(90.0);
        assert!(at(&right, 150, 40) & 0xFF > at(&right, 50, 40) & 0xFF);
        assert_eq!(at(&right, 100, 10) & 0xFF, at(&right, 100, 70) & 0xFF);
    }

    #[test]
    fn artwork_shines_through_at_the_bottom() {
        let red = Picture::new(Pixmap::from_pixels(4, 4, vec![0xFFFF_0000; 16]));
        let mut state = state(|settings| settings.appearance.artwork_strength = 50.0);
        let ambient = red.ambient();
        state.cover = Some(Arc::new(Cover {
            picture: red,
            ambient,
            accents: Vec::new(),
        }));
        let red = |pixel: u32| pixel >> 16 & 0xFF;
        assert!(red(at(&state, 100, 70)) > 60);
        assert!(red(at(&state, 100, 2)) < 10);
    }

    #[test]
    fn the_screen_shines_through() {
        let glass = state(|settings| settings.appearance.opacity = 40.0);
        let alpha = at(&glass, 100, 40) >> 24;
        assert!(
            (95..110).contains(&alpha),
            "{alpha}: the shadow does not count"
        );
    }
}
