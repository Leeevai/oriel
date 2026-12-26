//! Colours, sizes and speeds, worked out from the settings.

use oriel_core::settings::{self, Appearance, Background, Icons, Motion, Tint};
use oriel_draw::{Color, IconStyle, TextStyle};

/// The contrast of text that is less important, in percent, for those who asked the
/// system for more of it.
const CONTRAST: f32 = 250.0;

const RED: Color = Color::rgb(255, 69, 58);

/// What the person asked the system for, to be able to use everything on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wishes {
    /// Nothing should move without need.
    pub stillness: bool,
    /// Text and controls should stand out more.
    pub contrast: bool,
}

/// How everything on the panel looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// The main colour behind the content.
    pub background: Color,
    pub text: Color,
    /// For text that is less important.
    pub dim: Color,
    /// For hints and things that cannot be used.
    pub faint: Color,
    /// Behind what belongs together.
    pub card: Color,
    /// Behind controls, on cards and elsewhere.
    pub fill: Color,
    /// The same under the pointer.
    pub fill_strong: Color,
    /// For symbols that can be pressed.
    pub symbol: Color,
    /// For thin lines.
    pub line: Color,
    /// How clear the edge of the panel is, from 0 to 1.
    pub edge: f32,
    pub accent: Color,
    /// For text on the accent colour.
    pub on_accent: Color,
    /// Green, orange and red, light or dark enough to be read on the panel and on cards.
    pub good: Color,
    pub warning: Color,
    pub bad: Color,
    /// Red to write on in white.
    pub danger: Color,
    /// The least contrast of text in one of these colours to what is behind it.
    pub apart: f32,
    /// Factor for the size of text.
    pub type_scale: f32,
    /// Factor for the height of things that hold text.
    pub room: f32,
    pub icons: IconStyle,
    /// Factor for how long movements take. 0 if nothing moves.
    pub pace: f32,
    /// From 0 to 1, see [`oriel_draw::Canvas::set_corner_smoothing`].
    pub smoothing: f32,
}

impl Look {
    /// `artwork` is the colour that stands out in the artwork, if there is one.
    pub fn new(appearance: &Appearance, artwork: Option<Color>, wishes: Wishes) -> Self {
        let color = |hex: &str| Color::from_hex(hex).unwrap_or(Color::BLACK);
        let background = color(&appearance.background_color);
        let text = background.readable();
        let own = color(&appearance.accent);
        let accent = match appearance.accent_from {
            settings::Accent::Artwork => artwork.unwrap_or(own),
            settings::Accent::Custom => own,
        };
        let dark = text == Color::WHITE;
        // Keep the accent apart from the background, whatever it was picked from.
        let accent = accent.with_lightness(0.2, 0.85);
        let apart = if wishes.contrast { 7.0 } else { 4.5 };
        let ground = behind(appearance, background);
        let accent = accent.seen_on(ground, apart);
        let moves = appearance.motion != Motion::Off && !wishes.stillness;
        // Dark on light is seen more easily than light on dark.
        let (fill, fill_strong) = match (dark, wishes.contrast) {
            (true, false) => (0.09, 0.17),
            (true, true) => (0.18, 0.32),
            (false, false) => (0.055, 0.11),
            (false, true) => (0.12, 0.24),
        };
        let card = if dark || background.to_hsl()[2] > 0.955 {
            text.faded(fill)
        } else {
            // Like paper on a table. On white, nobody would see that.
            Color::WHITE.faded(0.72)
        };
        // Whichever of the two is harder to read on.
        let on_card = card.over(ground);
        let harder = if text.contrast(on_card) < text.contrast(ground) {
            on_card
        } else {
            ground
        };
        let seen = |color: Color| color.seen_on(harder, apart);
        // Dark yellow is brown, and this is still orange.
        let orange = if dark {
            Color::rgb(255, 176, 32)
        } else {
            Color::rgb(255, 122, 0)
        };
        // Less important text is what is missing to black or white, and more or
        // less of that with another contrast.
        let contrast = if wishes.contrast {
            appearance.contrast.max(CONTRAST)
        } else {
            appearance.contrast
        };
        let less = |strength: f32| {
            let missing = (1.0 - strength) * 100.0 / contrast;
            text.faded(1.0 - missing)
        };
        Self {
            background,
            text,
            dim: less(0.65),
            faint: less(if dark { 0.42 } else { 0.47 }),
            card,
            fill: text.faded(fill),
            fill_strong: text.faded(fill_strong),
            symbol: less(0.5),
            line: text.faded(if wishes.contrast { 0.4 } else { 0.12 }),
            edge: if wishes.contrast {
                appearance.border.max(60.0) / 100.0
            } else {
                appearance.border / 100.0
            },
            accent,
            on_accent: accent.readable(),
            good: seen(Color::rgb(48, 209, 88)),
            warning: seen(orange),
            bad: seen(RED),
            // It is a little lighter under the pointer, and still dark enough then.
            danger: RED.seen_on(Color::WHITE, 1.15 * apart),
            apart,
            type_scale: appearance.font_size / 100.0,
            room: room(appearance),
            icons: match appearance.icons {
                Icons::Filled => IconStyle::Filled,
                Icons::Outlined => IconStyle::Outlined,
            },
            pace: if moves {
                100.0 / appearance.motion_speed
            } else {
                0.0
            },
            smoothing: appearance.corner_smoothing / 100.0,
        }
    }

    /// The colours that a setting asks for, from left to right.
    pub fn tint(&self, tint: Tint) -> Vec<Color> {
        match tint {
            Tint::Accent => vec![self.accent],
            Tint::Text => vec![self.text],
            Tint::Rainbow => {
                let hue = |step: u8| Color::from_hsl(f32::from(step) * 50.0, 0.9, 0.64);
                (0..7).map(hue).collect()
            }
        }
    }

    /// A colour from somewhere else, light or dark enough to be seen here.
    pub fn visible(&self, color: Color) -> Color {
        color.seen_on(self.background, 3.0)
    }

    /// The style of normal text.
    pub fn text(&self, size: f32) -> TextStyle {
        TextStyle::new(size * self.type_scale, self.text)
    }

    /// The same on black, whatever the theme has: for what is beside a real notch.
    pub fn on_black(&self, appearance: &Appearance, wishes: Wishes) -> Self {
        if self.text == Color::WHITE {
            return self.clone();
        }
        let black = Appearance {
            background_color: "#000000".into(),
            background: Background::Solid,
            accent_from: settings::Accent::Artwork,
            ..appearance.clone()
        };
        // It comes from there, or is already the one that somebody chose.
        Self::new(&black, Some(self.accent), wishes)
    }

    /// The style of titles.
    pub fn bold(&self, size: f32) -> TextStyle {
        self.text(size).weight(600)
    }

    /// The style of text that is less important.
    pub fn dim(&self, size: f32) -> TextStyle {
        TextStyle::new(size * self.type_scale, self.dim)
    }
}

/// What most of the text has behind it.
fn behind(appearance: &Appearance, background: Color) -> Color {
    let second = Color::from_hex(&appearance.gradient_color);
    match second.filter(|_| appearance.background == Background::Gradient) {
        Some(second) => background.mix(second, 0.6),
        None => background,
    }
}

/// How much more room larger text needs. Smaller text leaves everything as it is.
pub(crate) fn room(appearance: &Appearance) -> f32 {
    1.0 + 0.6 * (appearance.font_size / 100.0 - 1.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::themes::THEMES;

    #[test]
    fn every_theme_can_be_read() {
        for theme in THEMES {
            let mut appearance = Appearance::default();
            theme.apply(&mut appearance);
            let look = Look::new(&appearance, None, Wishes::default());
            let panel = behind(&appearance, look.background);
            for (behind, place) in [(panel, "panel"), (look.card.over(panel), "card")] {
                for (color, least) in [
                    (look.dim, 4.5),
                    (look.faint, 2.9),
                    (look.accent, 4.3),
                    (look.good, 4.5),
                    (look.warning, 4.5),
                    (look.bad, 4.5),
                ] {
                    let contrast = color.over(behind).contrast(behind);
                    let what = theme.name;
                    assert!(
                        contrast >= least,
                        "{color:?} on a {place} of {what}: {contrast}"
                    );
                }
            }
            let contrast = look.on_accent.contrast(look.accent);
            assert!(
                contrast >= 4.5,
                "on the accent of {}: {contrast}",
                theme.name
            );
        }
    }

    #[test]
    fn red_orange_and_green_keep_their_hue_on_every_theme() {
        for theme in THEMES {
            let mut appearance = Appearance::default();
            theme.apply(&mut appearance);
            let look = Look::new(&appearance, None, Wishes::default());
            for (color, from, to) in [
                (look.bad, -5.0, 10.0),
                (look.danger, -5.0, 10.0),
                (look.warning, 25.0, 45.0),
                (look.good, 125.0, 145.0),
            ] {
                let [hue, saturation, _] = color.to_hsl();
                let hue = if hue > 300.0 { hue - 360.0 } else { hue };
                let fine = (from..=to).contains(&hue) && saturation > 0.6;
                assert!(fine, "{color:?} of {}", theme.name);
            }
        }
    }

    #[test]
    fn cards_can_be_seen_on_any_background() {
        let mut appearance = Appearance::default();
        for (background, white) in [("#ededf2", true), ("#ffffff", false), ("#101014", true)] {
            appearance.background_color = background.into();
            let look = Look::new(&appearance, None, Wishes::default());
            let card = look.card.over(look.background);
            assert_ne!(card, look.background);
            let lighter = card.luminance() > look.background.luminance();
            assert_eq!(lighter, white, "on {background}");
        }
    }

    #[test]
    fn quiet_text_stands_out_more_if_that_is_wanted() {
        let mut appearance = Appearance::default();
        let mut quiet = |contrast: f32| {
            appearance.contrast = contrast;
            let look = Look::new(&appearance, None, Wishes::default());
            assert!(look.faint.a < look.dim.a && look.dim.a < look.text.a);
            [look.faint.a, look.symbol.a]
        };
        let [little, usual, much] = [70.0, 100.0, 250.0].map(&mut quiet);
        for (at, usual) in usual.into_iter().enumerate() {
            assert!(little[at] < usual && usual < much[at]);
        }
    }

    #[test]
    fn everything_stands_out_more_for_those_who_ask_the_system_for_it() {
        let wishes = Wishes {
            contrast: true,
            ..Wishes::default()
        };
        for theme in THEMES {
            let mut appearance = Appearance::default();
            theme.apply(&mut appearance);
            let [usual, more] =
                [Wishes::default(), wishes].map(|wishes| Look::new(&appearance, None, wishes));
            assert!(more.fill.a > usual.fill.a && more.line.a > usual.line.a);
            let panel = behind(&appearance, more.background);
            for (color, least) in [
                (more.dim, 9.0),
                (more.faint, 7.0),
                (more.symbol, 7.0),
                (more.accent, 6.8),
                (more.good, 7.0),
                (more.warning, 7.0),
                (more.bad, 7.0),
            ] {
                let contrast = color.over(panel).contrast(panel);
                assert!(contrast >= least, "{color:?} of {}: {contrast}", theme.name);
            }
        }
    }

    #[test]
    fn text_can_be_read_on_any_background() {
        let mut appearance = Appearance::default();
        for (background, text) in [("#000000", Color::WHITE), ("#f4f4f0", Color::BLACK)] {
            appearance.background_color = background.into();
            assert_eq!(Look::new(&appearance, None, Wishes::default()).text, text);
        }
    }

    #[test]
    fn fills_are_lighter_on_a_light_background() {
        let mut appearance = Appearance::default();
        let mut alpha = |background: &str| {
            appearance.background_color = background.into();
            let look = Look::new(&appearance, None, Wishes::default());
            assert!(look.fill.a < look.fill_strong.a);
            look.fill_strong.a
        };
        assert!(alpha("#f4f4f0") < alpha("#000000"));
    }

    #[test]
    fn a_rainbow_has_colours_from_all_around() {
        let look = Look::new(&Appearance::default(), None, Wishes::default());
        let hues: Vec<f32> = look
            .tint(Tint::Rainbow)
            .iter()
            .map(|color| color.to_hsl()[0])
            .collect();
        assert!(
            hues.windows(2).all(|two| two[1] - two[0] > 40.0),
            "{hues:?}"
        );
        assert!(*hues.last().unwrap() > 290.0, "{hues:?}");
    }

    #[test]
    fn accents_from_artwork_are_kept_apart_from_the_background() {
        let mut appearance = Appearance::default();
        let nearly_black = Color::rgb(20, 0, 0);
        let look = Look::new(&appearance, Some(nearly_black), Wishes::default());
        assert!(
            look.accent.contrast(Color::BLACK) >= 4.5,
            "{:?}",
            look.accent
        );
        appearance.accent_from = settings::Accent::Custom;
        let own = Look::new(&appearance, Some(nearly_black), Wishes::default()).accent;
        assert_ne!(own, look.accent);
    }

    #[test]
    fn larger_text_gets_more_room() {
        let mut appearance = Appearance::default();
        assert_eq!(room(&appearance), 1.0);
        appearance.font_size = 140.0;
        assert!(room(&appearance) > 1.2);
        appearance.font_size = 80.0;
        assert_eq!(room(&appearance), 1.0, "it would look empty with less text");
    }

    #[test]
    fn nothing_moves_when_the_system_asks_for_that() {
        let mut appearance = Appearance::default();
        assert_eq!(Look::new(&appearance, None, Wishes::default()).pace, 1.0);
        let still = Wishes {
            stillness: true,
            ..Wishes::default()
        };
        assert_eq!(Look::new(&appearance, None, still).pace, 0.0);
        appearance.motion_speed = 200.0;
        assert_eq!(Look::new(&appearance, None, Wishes::default()).pace, 0.5);
        appearance.motion = Motion::Off;
        assert_eq!(Look::new(&appearance, None, Wishes::default()).pace, 0.0);
    }
}
