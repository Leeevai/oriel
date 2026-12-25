//! Looks that are ready to use: some settings that go well together.

use crate::settings::{self, Accent, Appearance, Background, Settings};
use serde_json::Value;

/// Some settings about the appearance. All others stay as they are.
#[derive(Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    background: Background,
    /// The colour of the panel, and the one that a gradient or the light goes to.
    colors: (&'static str, &'static str),
    /// The direction of a gradient.
    angle: f32,
    /// How strongly artwork colours the panel.
    strength: f32,
    accent: &'static str,
    /// Whether artwork has a say in the accent colour.
    follows: bool,
    opacity: f32,
    border: f32,
    glow: f32,
    contrast: f32,
}

/// What everything looks like at first.
const FIRST: Theme = Theme {
    name: "Midnight",
    background: Background::Aurora,
    colors: ("#000000", "#2b1b54"),
    angle: 180.0,
    strength: 45.0,
    accent: "#7c9cff",
    follows: true,
    opacity: 100.0,
    border: 15.0,
    glow: 0.0,
    contrast: 100.0,
};

/// A gradient with an accent colour of its own.
const fn gradient(
    name: &'static str,
    colors: (&'static str, &'static str),
    angle: f32,
    accent: &'static str,
) -> Theme {
    Theme {
        name,
        background: Background::Gradient,
        colors,
        angle,
        accent,
        follows: false,
        ..FIRST
    }
}

/// One colour with an accent colour of its own.
const fn solid(name: &'static str, color: &'static str, accent: &'static str) -> Theme {
    Theme {
        name,
        background: Background::Solid,
        colors: (color, FIRST.colors.1),
        accent,
        follows: false,
        ..FIRST
    }
}

/// All of them, in the order they are shown.
pub const THEMES: &[Theme] = &[
    FIRST,
    Theme {
        name: "Artwork",
        background: Background::Artwork,
        strength: 85.0,
        ..FIRST
    },
    solid("Graphite", "#1c1c1f", "#a9b4c6"),
    Theme {
        name: "Snow",
        colors: ("#ededf2", "#b8a4ff"),
        strength: 40.0,
        accent: "#0a6af0",
        ..FIRST
    },
    solid("Paper", "#f4eee2", "#b3532d"),
    gradient("Ocean", ("#03121f", "#0d4f78"), 180.0, "#56cfff"),
    gradient("Forest", ("#06120c", "#1d4d36"), 180.0, "#7fe0a0"),
    gradient("Sunset", ("#1b0a22", "#8a2f3f"), 155.0, "#ff9563"),
    gradient("Grape", ("#0d0620", "#43217f"), 180.0, "#bda2ff"),
    gradient("Rose", ("#1f0a14", "#6d2247"), 200.0, "#ff8fb4"),
    Theme {
        glow: 70.0,
        border: 45.0,
        ..solid("Neon", "#06060b", "#3dffa2")
    },
    Theme {
        border: 100.0,
        contrast: 220.0,
        ..solid("Contrast", "#000000", "#ffe14d")
    },
];

impl Theme {
    /// Its accent colour while nothing plays.
    pub fn accent(&self) -> &'static str {
        self.accent
    }

    /// Changes what belongs to it.
    pub fn apply(&self, to: &mut Appearance) {
        to.background = self.background;
        to.background_color = self.colors.0.into();
        to.gradient_color = self.colors.1.into();
        to.gradient_angle = self.angle;
        to.artwork_strength = self.strength;
        to.accent = self.accent.into();
        to.accent_from = if self.follows {
            Accent::Artwork
        } else {
            Accent::Custom
        };
        to.opacity = self.opacity;
        to.border = self.border;
        to.glow = self.glow;
        to.contrast = self.contrast;
    }

    /// The settings that it changes, with their new values.
    pub fn changes(&self, settings: &Settings) -> Vec<(&'static str, Value)> {
        let mut with = settings.clone();
        self.apply(&mut with.appearance);
        let (before, after) = (settings.values(), with.values());
        let changed = settings::entries().filter_map(|entry| {
            let value = after.get(entry.key)?;
            (before.get(entry.key) != Some(value)).then(|| (entry.key, value.clone()))
        });
        changed.collect()
    }

    /// Whether everything looks like it already.
    pub fn is_on(&self, now: &Appearance) -> bool {
        let mut with = now.clone();
        self.apply(&mut with);
        with == *now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_begins_with_the_first_theme() {
        let first = Settings::default().appearance;
        assert!(THEMES[0].is_on(&first));
        assert!(THEMES[1..].iter().all(|theme| !theme.is_on(&first)));
    }

    #[test]
    fn a_theme_leaves_everything_else_alone() {
        let mut appearance = Settings::default().appearance;
        appearance.font_size = 120.0;
        for theme in THEMES {
            theme.apply(&mut appearance);
            assert!(theme.is_on(&appearance), "{}", theme.name);
            assert_eq!(appearance.font_size, 120.0);
        }
    }

    #[test]
    fn only_what_is_different_has_to_change() {
        let mut settings = Settings::default();
        assert!(THEMES[0].changes(&settings).is_empty());
        let changes = THEMES[1].changes(&settings);
        let keys: Vec<_> = changes.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            ["appearance.background", "appearance.artwork_strength"]
        );
        for (key, value) in &changes {
            assert!(settings.set(key, value));
        }
        assert!(THEMES[1].is_on(&settings.appearance));
    }

    #[test]
    fn the_values_of_themes_are_allowed() {
        let mut settings = Settings::default();
        for theme in THEMES {
            theme.apply(&mut settings.appearance);
            let read = Settings::from_json(&settings.to_json());
            assert_eq!(read.as_ref(), Ok(&settings), "{}", theme.name);
        }
    }
}
