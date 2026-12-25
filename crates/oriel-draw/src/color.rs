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

    /// Writes `#rrggbb`, or `#rrggbbaa` when the colour is not opaque.
    pub fn to_hex(self) -> String {
        let Self { r, g, b, a } = self;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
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
    fn hex_round_trips() {
        for color in [Color::rgb(0, 9, 255), Color::rgba(17, 34, 51, 68)] {
            assert_eq!(Color::from_hex(&color.to_hex()), Some(color));
        }
        assert_eq!(Color::WHITE.to_hex(), "#ffffff");
    }
}
