//! What is behind the content: the shape itself, its shadow and its edge.

use crate::{Cover, Look, State, Ui, cover::Covers};
use oriel_core::settings::{Appearance, Background};
use oriel_draw::{Color, Paint, Picture, Point, Rect, Shape};

/// Pixels of the light behind the content, before it is stretched.
const LIGHT: (usize, usize) = (36, 20);

/// The light that was drawn last, so that it is not mixed again for every frame.
#[derive(Default)]
pub(crate) struct Kept(Option<(Light, Picture)>);

/// Everything that light follows from.
#[derive(PartialEq)]
struct Light {
    source: Source,
    plain: Color,
    strength: f32,
    dark: bool,
}

#[derive(PartialEq)]
enum Source {
    Aurora([Color; 2]),
    /// The colours of the artwork and those of the last one, and how far the change
    /// between them went.
    Artwork([Option<Picture>; 2], f32),
}

impl Kept {
    fn get(&mut self, light: Light) -> Picture {
        match &self.0 {
            Some((kept, picture)) if *kept == light => picture.clone(),
            _ => {
                let picture = light.mixed();
                self.0 = Some((light, picture.clone()));
                picture
            }
        }
    }
}

impl Light {
    fn mixed(&self) -> Picture {
        match &self.source {
            Source::Aurora(colors) => aurora(self.plain, *colors, self.strength, self.dark),
            Source::Artwork(both, share) => {
                blurred(self.plain, both, *share, self.strength, self.dark)
            }
        }
    }
}

/// Draws the shape, which is `open` to some extent from 0 to 1.
pub(crate) fn draw(
    ui: &mut Ui,
    shape: Shape,
    body: Rect,
    open: f32,
    state: &State,
    covers: &Covers,
) {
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
    let light = &mut ui.memory.light;
    let paint = paint(closed, body, open, look, appearance, covers, light);
    ui.memory.ground = Some(paint.clone());
    ui.canvas.fill(shape, paint);
    if appearance.opacity < 100.0 && open > 0.0 {
        let seen = 1.0 - open * (1.0 - appearance.opacity / 100.0);
        ui.canvas.see_through(shape, seen);
    }
    let border = open * look.edge;
    if border > 0.0 {
        ui.canvas.outline(shape, 1.0, look.text.faded(border * 0.8));
    }
}

/// What an area is filled with. While it is not quite `open`, there is still some of the
/// colour in it that it has when it is `closed`.
pub(crate) fn paint(
    closed: Color,
    body: Rect,
    open: f32,
    look: &Look,
    appearance: &Appearance,
    covers: &Covers,
    kept: &mut Kept,
) -> Paint {
    let plain = look.background;
    let dark = look.text == Color::WHITE;
    let mut lit = |source: Source| {
        let light = kept.get(Light {
            source,
            plain,
            strength: appearance.artwork_strength / 100.0,
            dark,
        });
        // Only what is ready is mixed with the closed shape. What makes text readable
        // would brighten or darken that at once.
        let picture = if open < 1.0 {
            Picture::from_fn(LIGHT.0, LIGHT.1, |across, down| {
                closed.mix(light.color_at(across, down), open)
            })
        } else {
            light
        };
        let area = body;
        Paint::Stretch { picture, area }
    };
    // Everything is mixed before it is drawn, to fill the shape only once.
    let both = covers.both();
    match appearance.background {
        _ if open == 0.0 => closed.into(),
        Background::Aurora => {
            let second = &appearance.gradient_color;
            let [new, last] = both.map(|cover| lights(cover, look, second));
            let share = covers.share();
            lit(Source::Aurora([
                last[0].mix(new[0], share),
                last[1].mix(new[1], share),
            ]))
        }
        Background::Artwork if both.iter().any(Option::is_some) => {
            let colors = both.map(|cover| Some(cover?.ambient.clone()));
            lit(Source::Artwork(colors, covers.share()))
        }
        Background::Gradient => {
            let second = Color::from_hex(&appearance.gradient_color).unwrap_or(plain);
            let colors = [plain, held(second, dark)].map(|color| closed.mix(color, open));
            slanted(body, appearance.gradient_angle, &colors)
        }
        _ => closed.mix(plain, open).into(),
    }
}

/// The two colours that light up the panel: those of the artwork, or those of
/// the settings while nothing plays.
fn lights(cover: Option<&Cover>, look: &Look, second: &str) -> [Color; 2] {
    let found = cover.map(|cover| cover.accents.as_slice());
    let colors = match found.unwrap_or_default() {
        [first, second, ..] => [*first, *second],
        [only] => {
            // Its neighbour goes well with it.
            let [hue, saturation, lightness] = only.to_hsl();
            let next = Color::from_hsl((hue + 330.0) % 360.0, saturation, lightness);
            [*only, next]
        }
        [] => [look.accent, Color::from_hex(second).unwrap_or(look.accent)],
    };
    let dark = look.text == Color::WHITE;
    let (low, high) = if dark { (0.36, 0.56) } else { (0.6, 0.8) };
    colors.map(|color| {
        let [hue, saturation, lightness] = color.to_hsl();
        // Dark orange and yellow look like mud, and dark wine red does not.
        let warm = (1.0 - (hue - 35.0).abs() / 45.0).max(0.0);
        let warm = if dark { warm } else { 0.0 };
        let hue = (hue - 52.0 * warm).rem_euclid(360.0);
        Color::from_hsl(
            hue,
            (saturation * 1.3).min(0.85),
            lightness.clamp(low, high),
        )
    })
}

/// Holds back a colour as far as it takes to read white text on it when all is
/// `dark`, and black text otherwise.
fn held(color: Color, dark: bool) -> Color {
    // How bright it may be below white text, and has to be below black text.
    const MOST: f32 = 0.15;
    const LEAST: f32 = 0.5;
    // Close enough to the luminance, and much quicker for many colours.
    let square = |channel: u8| (f32::from(channel) / 255.0).powi(2);
    let bright = 0.2126 * square(color.r) + 0.7152 * square(color.g) + 0.0722 * square(color.b);
    if dark && bright > MOST {
        let less = 1.0 - (MOST / bright).sqrt();
        // Yellow gets brown on its way to black, not olive.
        let [hue, saturation, lightness] = color.to_hsl();
        let yellow = (1.0 - (hue - 55.0).abs() / 35.0).max(0.0);
        let color = Color::from_hsl(hue - 36.0 * yellow * less, saturation, lightness);
        color.mix(Color::BLACK, less)
    } else if !dark && bright < LEAST {
        let (is, wanted) = (bright.sqrt(), LEAST.sqrt());
        color.mix(Color::WHITE, (wanted - is) / (1.0 - is))
    } else {
        color
    }
}

/// Light that rises from the lower corners. The top stays plain, to go with the
/// edge of the screen.
fn aurora(plain: Color, colors: [Color; 2], strength: f32, dark: bool) -> Picture {
    /// Where each light is, how far it reaches, and how strong it is.
    const PLACES: [([f32; 2], [f32; 2], f32); 2] = [
        ([0.12, 1.16], [0.78, 0.98], 0.9),
        ([0.88, 1.18], [0.78, 1.02], 1.0),
    ];
    Picture::from_fn(LIGHT.0, LIGHT.1, |across, down| {
        let mut color = plain;
        for (light, (center, reach, share)) in colors.iter().zip(PLACES) {
            let x = (across - center[0]) / reach[0];
            let y = (down - center[1]) / reach[1];
            let near = (1.0 - x * x - y * y).max(0.0);
            color = color.mix(*light, near * near * share * strength);
        }
        held(color, dark)
    })
}

/// The artwork without its shapes, coming up from below. While it changes, there is
/// still some of the last one.
fn blurred(
    plain: Color,
    both: &[Option<Picture>; 2],
    share: f32,
    strength: f32,
    dark: bool,
) -> Picture {
    Picture::from_fn(LIGHT.0, LIGHT.1, |across, down| {
        let rise = (down * 1.15).min(1.0);
        let rise = rise * rise * (3.0 - 2.0 * rise);
        let color = |ambient: &Option<Picture>| {
            let color = ambient.as_ref()?.color_at(across, down);
            Some(held(color, dark))
        };
        let new = color(&both[0]).unwrap_or(plain);
        let color = if share < 1.0 {
            color(&both[1]).unwrap_or(plain).mix(new, share)
        } else {
            new
        };
        plain.mix(color, rise * strength)
    })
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
    use oriel_core::{settings::Settings, themes::THEMES};
    use oriel_draw::{Picture, Pixmap, Size};
    use std::sync::Arc;

    const BODY: Rect = Rect::new(40.0, 0.0, 120.0, 80.0);

    /// Draws the open panel and returns the colour at a place.
    fn at(state: &State, x: usize, y: usize) -> u32 {
        drawn(state, 1.0).row(y)[x]
    }

    /// Draws the panel, which is `open` to some extent.
    fn drawn(state: &State, open: f32) -> Pixmap {
        let mut bench = Bench::new(200, 140);
        bench.look = crate::Look::new(&state.settings.appearance, None, state.wishes);
        let shape = Shape::Rounded(BODY, 0.0.into());
        let mut covers = Covers::default();
        covers.follow(state, 0.0, 0.0);
        bench.paint(|ui| draw(ui, shape, BODY, open, state, &covers));
        bench.target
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
        let without = state(|settings| {
            settings.appearance.shadow = 0.0;
            settings.appearance.background = Background::Solid;
        });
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
    fn an_aurora_has_the_colours_of_the_artwork_in_the_lower_corners() {
        let mut state = state(|settings| settings.appearance.artwork_strength = 100.0);
        let picture = Picture::new(Pixmap::new(1, 1));
        state.cover = Some(Arc::new(Cover {
            ambient: picture.clone(),
            picture,
            accents: vec![Color::rgb(255, 0, 0), Color::rgb(0, 0, 255)],
        }));
        let channels = |x: usize, y: usize| {
            let pixel = at(&state, x, y);
            (pixel >> 16 & 0xFF, pixel & 0xFF)
        };
        let (left, right) = (channels(55, 77), channels(148, 77));
        assert!(left.0 > 90 && left.0 > left.1, "{left:?}");
        assert!(right.1 > 90 && right.1 > right.0, "{right:?}");
        assert_eq!(channels(100, 2), (0, 0), "the top is plain");
    }

    #[test]
    fn light_is_only_mixed_again_when_it_changes() {
        let red = Picture::new(Pixmap::from_pixels(1, 1, vec![0xFFFF_0000]));
        let light = |strength: f32, source: Source| Light {
            source,
            plain: Color::BLACK,
            strength,
            dark: true,
        };
        let mut kept = Kept::default();
        let artwork = |picture: Picture| Source::Artwork([Some(picture), None], 1.0);
        let first = kept.get(light(0.5, artwork(red.clone())));
        assert!(first == kept.get(light(0.5, artwork(red.clone()))));
        for other in [
            light(0.6, artwork(red.clone())),
            light(0.6, artwork(red.ambient())),
            light(0.6, Source::Aurora([Color::WHITE, Color::BLACK])),
            light(0.6, Source::Aurora([Color::BLACK, Color::WHITE])),
        ] {
            let last = kept.0.as_ref().map(|(_, picture)| picture.clone());
            assert!(last.is_some_and(|last| last != kept.get(other)));
        }
    }

    #[test]
    fn artwork_shines_through_at_the_bottom() {
        let red = Picture::new(Pixmap::from_pixels(4, 4, vec![0xFFFF_0000; 16]));
        let mut state = state(|settings| {
            settings.appearance.background = Background::Artwork;
            settings.appearance.artwork_strength = 50.0;
        });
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
    fn text_can_be_read_on_every_cover() {
        for (theme, cover) in [
            ("Artwork", 0xFFFF_FFFF),
            ("Artwork", 0xFFFF_E600),
            ("Snow", 0xFF00_0000),
        ] {
            let picture = Picture::new(Pixmap::from_pixels(4, 4, vec![cover; 16]));
            let mut state = state(|settings| {
                let theme = THEMES.iter().find(|one| one.name == theme);
                theme.unwrap().apply(&mut settings.appearance);
                settings.appearance.background = Background::Artwork;
                settings.appearance.artwork_strength = 100.0;
            });
            let ambient = picture.ambient();
            let accents = picture.accents(2);
            state.cover = Some(Arc::new(Cover {
                picture,
                ambient,
                accents,
            }));
            let [_, r, g, b] = at(&state, 100, 72).to_be_bytes();
            let behind = Color::rgb(r, g, b);
            let text = Color::from_hex(&state.settings.appearance.background_color);
            let contrast = text.unwrap().readable().contrast(behind);
            assert!(contrast > 4.5, "{theme} with {cover:x}: {contrast}");
        }
    }

    #[test]
    fn no_colour_jumps_or_turns_back_while_it_opens() {
        let white = Picture::new(Pixmap::from_pixels(4, 4, vec![0xFFFF_FFFF; 16]));
        let cover = Arc::new(Cover {
            ambient: white.ambient(),
            accents: vec![Color::rgb(255, 230, 0), Color::rgb(0, 0, 90)],
            picture: white,
        });
        let notch = Rect::new(80.0, 0.0, 40.0, 10.0);
        let cases = THEMES.iter().flat_map(|theme| {
            let screens = [None, Some(notch)];
            screens.map(|notch| [None, Some(&cover)].map(|cover| (theme, notch, cover)))
        });
        for (theme, notch, cover) in cases.flatten() {
            let mut state = state(|settings| {
                theme.apply(&mut settings.appearance);
                settings.appearance.artwork_strength = 100.0;
            });
            state.screen.notch = notch;
            state.cover = cover.cloned();
            let colors = |open: f32| -> Vec<[u8; 4]> {
                let picture = drawn(&state, open);
                let places = [5, 40, 75].map(|y| [50, 100, 150].map(|x| (x, y)));
                let places = places.into_iter().flatten();
                places
                    .map(|(x, y)| picture.row(y)[x].to_be_bytes())
                    .collect()
            };
            let (first, end) = (colors(0.0), colors(1.0));
            if notch.is_some() {
                assert!(first.iter().all(|color| *color == [255, 0, 0, 0]));
            }
            let mut last = first.clone();
            for step in 1..=40 {
                let now = colors(step as f32 / 40.0);
                for (at, color) in now.iter().enumerate() {
                    for channel in 0..4 {
                        let of = |colors: &[[u8; 4]]| i32::from(colors[at][channel]);
                        let moved = i32::from(color[channel]) - of(&last);
                        let way = (of(&end) - of(&first)).signum();
                        let fine = moved * way >= -2 && moved.abs() <= 10;
                        let name = theme.name;
                        assert!(fine, "{name}, {notch:?}, {step}: {last:x?} to {now:x?}");
                    }
                }
                last = now;
            }
        }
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
