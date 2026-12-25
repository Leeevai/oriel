//! What is behind the content, for colours that have to be read in front of it.

use crate::Ui;
use oriel_draw::{Color, Point, Rect};

impl Ui<'_> {
    /// A colour as light or dark as it takes to read text in it somewhere in `area`. What
    /// plays may colour the panel there. `card` is what else is behind the text, if
    /// anything.
    pub(crate) fn legible(&self, color: Color, area: Rect, card: Color) -> Color {
        let Some(ground) = self.memory.ground.as_ref().filter(|_| self.is_painting()) else {
            return color;
        };
        // The light is soft, so nothing between these places is much different.
        let places = (0..15).map(|at| {
            let (across, down) = (at % 5, at / 5);
            Point::new(
                area.x + area.w * across as f32 / 4.0,
                area.y + area.h * down as f32 / 2.0,
            )
        });
        let text = self.look.text;
        let grounds = places.map(|at| card.over(ground.color_at(at)));
        let hardest = grounds.min_by(|one, other| {
            let contrast = [one, other].map(|ground| text.contrast(*ground));
            contrast[0].total_cmp(&contrast[1])
        });
        hardest.map_or(color, |ground| color.seen_on(ground, self.look.apart))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cover, Look, Screen, State, backdrop, bench::Bench, cover::Covers};
    use oriel_core::{settings::Settings, themes::THEMES};
    use oriel_draw::{Picture, Pixmap, Shape, Size};
    use std::sync::Arc;

    const BODY: Rect = Rect::new(0.0, 0.0, 180.0, 90.0);
    const COVERS: [u32; 7] = [
        0xFFFF_FFFF,
        0xFF00_0000,
        0xFFFF_E600,
        0xFF20_E0FF,
        0xFFFF_2020,
        0xFF20_FF40,
        0xFF10_10FF,
    ];

    fn playing(theme: usize, cover: u32) -> State {
        let mut settings = Settings::default();
        THEMES[theme].apply(&mut settings.appearance);
        let screen = Screen {
            size: Size { w: 180.0, h: 90.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(settings, screen);
        let picture = Picture::new(Pixmap::from_pixels(4, 4, vec![cover; 16]));
        state.cover = Some(Arc::new(Cover {
            ambient: picture.ambient(),
            accents: picture.accents(2),
            picture,
        }));
        state
    }

    #[test]
    fn signals_can_be_read_on_every_theme_with_every_cover() {
        let shape = Shape::Rounded(BODY, 0.0.into());
        for (theme, cover) in (0..THEMES.len()).flat_map(|it| COVERS.map(|cover| (it, cover))) {
            let state = playing(theme, cover);
            let look = Look::new(&state.settings.appearance, None, state.wishes);
            let mut covers = Covers::default();
            covers.follow(&state, 0.0, 0.0);
            let mut bench = Bench::new(180, 90);
            bench.look = look.clone();
            for card in [Color::TRANSPARENT, look.card] {
                // In a corner, where most light is, and in the middle.
                for place in [
                    Rect::new(100.0, 60.0, 70.0, 20.0),
                    Rect::new(20.0, 30.0, 90.0, 20.0),
                ] {
                    let colors = [look.good, look.warning, look.bad];
                    let seen = bench.paint(|ui| {
                        backdrop::draw(ui, shape, BODY, 1.0, &state, &covers);
                        ui.canvas.rect(place, card);
                        colors.map(|color| ui.legible(color, place, card))
                    });
                    for (color, seen) in colors.into_iter().zip(seen) {
                        let rows = place.y as usize..place.bottom() as usize;
                        let columns = place.x as usize..place.right() as usize;
                        let pixels = rows.flat_map(|y| &bench.target.row(y)[columns.clone()]);
                        let worst = pixels.map(|pixel| {
                            let [_, r, g, b] = pixel.to_be_bytes();
                            seen.contrast(Color::rgb(r, g, b))
                        });
                        let worst = worst.fold(f32::INFINITY, f32::min);
                        let what = (THEMES[theme].name, cover);
                        assert!(worst >= 4.3, "{seen:?} on {what:x?}: {worst}");
                        let ([is, ..], [was, ..]) = (seen.to_hsl(), color.to_hsl());
                        let off = (is - was + 540.0) % 360.0 - 180.0;
                        assert!(off.abs() < 8.0, "{color:?} became {seen:?}");
                    }
                }
            }
        }
    }
}
