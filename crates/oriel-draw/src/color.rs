//! Colours.

/// A colour with straight (not premultiplied) alpha, 8 bits per channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha, from 0 for invisible to 255 for opaque.
    pub a: u8,
}

impl Color {
    /// Nothing at all.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    /// A colour with alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parses `#rgb`, `#rrggbb` or `#rrggbbaa`. The `#` may be left out.
    pub fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        let digits = text.strip_prefix('#').unwrap_or(text).as_bytes();
        let digit = |i: usize| char::from(digits[i]).to_digit(16).map(|d| d as u8);
        let byte = |i: usize| Some((digit(2 * i)? << 4) | digit(2 * i + 1)?);
        match digits.len() {
            3 => Some(Self::rgb(digit(0)? * 17, digit(1)? * 17, digit(2)? * 17)),
            6 => Some(Self::rgb(byte(0)?, byte(1)?, byte(2)?)),
            8 => Some(Self::rgba(byte(0)?, byte(1)?, byte(2)?, byte(3)?)),
            _ => None,
        }
    }

    /// The same colour with its alpha multiplied by `factor`.
    pub fn faded(self, factor: f32) -> Self {
        let a = f32::from(self.a) * factor.clamp(0.0, 1.0);
        Self {
            a: a.round() as u8,
            ..self
        }
    }

    /// A blend that starts at this colour and reaches `other` when `t` is 1.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let channel = |from: u8, to: u8| {
            let (from, to) = (f32::from(from), f32::from(to));
            (from + (to - from) * t).round() as u8
        };
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
            a: channel(self.a, other.a),
        }
    }

    /// What it looks like in front of an opaque colour.
    pub fn over(self, behind: Self) -> Self {
        behind.mix(Self { a: 255, ..self }, f32::from(self.a) / 255.0)
    }

    /// Relative luminance, from 0 for black to 1 for white.
    pub fn luminance(self) -> f32 {
        let linear = |channel: u8| {
            let c = f32::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// Black or white, whichever is easier to read on this colour.
    pub fn readable(self) -> Self {
        if self.contrast(Self::BLACK) > self.contrast(Self::WHITE) {
            Self::BLACK
        } else {
            Self::WHITE
        }
    }

    /// How much two colours differ in brightness, from 1 to 21. Text needs 4.5 to
    /// be read with ease, and icons need 3.
    pub fn contrast(self, other: Self) -> f32 {
        let (one, two) = (self.luminance() + 0.05, other.luminance() + 0.05);
        one.max(two) / one.min(two)
    }

    /// The same colour, only as much lighter or darker as it takes to have some
    /// `contrast` to what is `behind` it.
    pub fn seen_on(self, behind: Self, contrast: f32) -> Self {
        const STEPS: u8 = 24;
        let far = behind.readable();
        let [hue, saturation, lightness] = self.to_hsl();
        let step = |step: u8| {
            let to = if far == Self::WHITE { 1.0 } else { 0.0 };
            let part = f32::from(step) / f32::from(STEPS);
            Self::from_hsl(hue, saturation, lightness + (to - lightness) * part)
        };
        let mut steps = (1..STEPS).map(step);
        let color = if self.contrast(behind) >= contrast {
            self
        } else {
            let enough = |color: &Self| color.contrast(behind) >= contrast;
            steps.find(enough).unwrap_or(far)
        };
        Self { a: self.a, ..color }
    }

    /// Hue in degrees, then saturation and lightness from 0 to 1.
    pub fn to_hsl(self) -> [f32; 3] {
        let [r, g, b] = [self.r, self.g, self.b].map(|c| f32::from(c) / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let lightness = (max + min) / 2.0;
        let spread = max - min;
        if spread == 0.0 {
            return [0.0, 0.0, lightness];
        }
        let saturation = spread / (1.0 - (2.0 * lightness - 1.0).abs());
        let sector = if max == r {
            ((g - b) / spread).rem_euclid(6.0)
        } else if max == g {
            (b - r) / spread + 2.0
        } else {
            (r - g) / spread + 4.0
        };
        [sector * 60.0, saturation.min(1.0), lightness]
    }

    /// An opaque colour from hue in degrees, saturation and lightness.
    pub fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> Self {
        let lightness = lightness.clamp(0.0, 1.0);
        let reach = saturation.clamp(0.0, 1.0) * lightness.min(1.0 - lightness);
        let channel = |offset: f32| {
            let k = (offset + hue.rem_euclid(360.0) / 30.0) % 12.0;
            let c = lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
            (c * 255.0).round() as u8
        };
        Self::rgb(channel(0.0), channel(8.0), channel(4.0))
    }

    /// Hue in degrees, then saturation and brightness from 0 to 1. Unlike the lightness
    /// of [`to_hsl`](Self::to_hsl), full brightness is the colour at its strongest.
    pub fn to_hsv(self) -> [f32; 3] {
        let [r, g, b] = [self.r, self.g, self.b].map(|c| f32::from(c) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let [hue, ..] = self.to_hsl();
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        [hue, saturation, max]
    }

    /// An opaque colour from hue in degrees, saturation and brightness.
    pub fn from_hsv(hue: f32, saturation: f32, brightness: f32) -> Self {
        let brightness = brightness.clamp(0.0, 1.0);
        let reach = saturation.clamp(0.0, 1.0) * brightness;
        let channel = |offset: f32| {
            let k = (offset + hue.rem_euclid(360.0) / 60.0) % 6.0;
            let c = brightness - reach * k.min(4.0 - k).clamp(0.0, 1.0);
            (c * 255.0).round() as u8
        };
        Self::rgb(channel(5.0), channel(3.0), channel(1.0))
    }

    /// The same colour with its lightness kept between `low` and `high`.
    pub fn with_lightness(self, low: f32, high: f32) -> Self {
        let [hue, saturation, lightness] = self.to_hsl();
        let color = Self::from_hsl(hue, saturation, lightness.clamp(low, high));
        Self { a: self.a, ..color }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_by_default() {
        assert_eq!(Color::rgb(1, 2, 3), Color::rgba(1, 2, 3, 255));
        assert_eq!(Color::default(), Color::TRANSPARENT);
    }

    #[test]
    fn reads_hex() {
        assert_eq!(Color::from_hex("#ff8000"), Some(Color::rgb(255, 128, 0)));
        assert_eq!(Color::from_hex("FF8000"), Some(Color::rgb(255, 128, 0)));
        assert_eq!(Color::from_hex(" #f80 "), Some(Color::rgb(255, 136, 0)));
        assert_eq!(
            Color::from_hex("#01020380"),
            Some(Color::rgba(1, 2, 3, 128))
        );
    }

    #[test]
    fn rejects_bad_hex() {
        for text in ["", "#", "#12", "#12345", "#gggggg", "ééé", "##fff"] {
            assert_eq!(Color::from_hex(text), None, "{text}");
        }
    }

    #[test]
    fn fades_and_mixes() {
        assert_eq!(Color::WHITE.faded(0.5).a, 128);
        assert_eq!(Color::WHITE.faded(7.0), Color::WHITE);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 0.0), Color::BLACK);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 1.0), Color::WHITE);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 0.2), Color::rgb(51, 51, 51));
        let light = Color::WHITE.faded(0.2);
        assert_eq!(light.over(Color::BLACK), Color::rgb(51, 51, 51));
        assert_eq!(Color::TRANSPARENT.over(Color::WHITE), Color::WHITE);
    }

    #[test]
    fn picks_readable_text() {
        assert!(Color::BLACK.luminance() < 0.001);
        assert!(Color::WHITE.luminance() > 0.999);
        assert_eq!(Color::rgb(255, 214, 10).readable(), Color::BLACK);
        assert_eq!(Color::rgb(0, 90, 200).readable(), Color::WHITE);
        // Whatever somebody picks, one of the two can be read on it.
        for hue in 0..36 {
            for lightness in 0..=20 {
                let (hue, lightness) = (hue as f32 * 10.0, lightness as f32 / 20.0);
                let color = Color::from_hsl(hue, 1.0, lightness);
                let contrast = color.readable().contrast(color);
                assert!(contrast >= 4.5, "{color:?}: {contrast}");
            }
        }
    }

    #[test]
    fn colours_can_be_seen_on_others() {
        assert!((Color::BLACK.contrast(Color::WHITE) - 21.0).abs() < 0.01);
        let (blue, yellow) = (Color::rgb(0, 0, 255), Color::rgb(255, 214, 10));
        for behind in [Color::BLACK, Color::WHITE, Color::rgb(244, 238, 226)] {
            for color in [blue, yellow, behind] {
                let seen = color.seen_on(behind, 4.5);
                assert!(seen.contrast(behind) >= 4.5, "{color:?} on {behind:?}");
            }
        }
        assert_eq!(
            yellow.seen_on(Color::BLACK, 4.5),
            yellow,
            "it is fine as it is"
        );
        let [hue, ..] = blue.seen_on(Color::BLACK, 4.5).to_hsl();
        assert!((hue - 240.0).abs() < 3.0, "still blue, not {hue}");
    }

    #[test]
    fn converts_primary_colours_to_hsl() {
        assert_eq!(Color::rgb(255, 0, 0).to_hsl(), [0.0, 1.0, 0.5]);
        assert_eq!(Color::rgb(0, 255, 0).to_hsl(), [120.0, 1.0, 0.5]);
        assert_eq!(Color::rgb(0, 0, 255).to_hsl(), [240.0, 1.0, 0.5]);
        assert_eq!(Color::WHITE.to_hsl(), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn hsl_round_trips() {
        for color in [
            Color::rgb(12, 200, 99),
            Color::rgb(250, 3, 180),
            Color::rgb(7, 7, 8),
        ] {
            let [h, s, l] = color.to_hsl();
            assert_eq!(Color::from_hsl(h, s, l), color);
        }
    }

    #[test]
    fn hsv_round_trips() {
        assert_eq!(Color::rgb(255, 0, 0).to_hsv(), [0.0, 1.0, 1.0]);
        assert_eq!(Color::rgb(0, 0, 128).to_hsv()[..2], [240.0, 1.0]);
        assert_eq!(Color::WHITE.to_hsv(), [0.0, 0.0, 1.0]);
        assert_eq!(Color::BLACK.to_hsv(), [0.0, 0.0, 0.0]);
        assert_eq!(Color::from_hsv(360.0, 1.0, 1.0), Color::rgb(255, 0, 0));
        let steps = || (0..=255_u8).step_by(15);
        for (r, g, b) in
            steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| (r, g, b))))
        {
            let color = Color::rgb(r, g, b);
            let [hue, saturation, brightness] = color.to_hsv();
            assert_eq!(Color::from_hsv(hue, saturation, brightness), color);
        }
    }

    #[test]
    fn lightness_can_be_limited() {
        let dark = Color::rgba(20, 0, 0, 40).with_lightness(0.5, 1.0);
        assert_eq!(dark, Color::rgba(255, 0, 0, 40));
    }
}
