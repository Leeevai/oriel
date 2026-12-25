//! Maths on premultiplied pixels, stored as `0xAARRGGBB`.
//!
//! That layout is what Core Graphics, layered windows on Windows and both X11
//! and Wayland take without converting. Products are divided by 255 with exact
//! rounding, so an opaque pixel stays opaque however often it is blended.

use crate::Color;

const EVERY_OTHER: u32 = 0x00FF_00FF;
const HALF: u32 = 0x0080_0080;

/// Turns a colour into a pixel.
pub fn pack(color: Color) -> u32 {
    let Color { r, g, b, a } = color;
    scale(u32::from_be_bytes([255, r, g, b]), u32::from(a))
}

/// Turns a pixel back into a colour.
pub fn unpack(pixel: u32) -> Color {
    let [a, r, g, b] = pixel.to_be_bytes();
    if a == 0 {
        return Color::TRANSPARENT;
    }
    let (alpha, half) = (u32::from(a), u32::from(a) / 2);
    let channel = |c: u8| ((u32::from(c) * 255 + half) / alpha).min(255) as u8;
    Color::rgba(channel(r), channel(g), channel(b), a)
}

/// Multiplies every channel by `by`, where 255 leaves the pixel as it is.
#[inline]
pub fn scale(pixel: u32, by: u32) -> u32 {
    let red_blue = (pixel & EVERY_OTHER) * by + HALF;
    let red_blue = (red_blue + ((red_blue >> 8) & EVERY_OTHER)) >> 8;
    let alpha_green = ((pixel >> 8) & EVERY_OTHER) * by + HALF;
    let alpha_green = alpha_green + ((alpha_green >> 8) & EVERY_OTHER);
    (red_blue & EVERY_OTHER) | (alpha_green & !EVERY_OTHER)
}

/// Puts `above` on top of `below`.
#[inline]
pub fn over(below: u32, above: u32) -> u32 {
    above + scale(below, 255 - (above >> 24))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_rounds_exactly() {
        for value in 0..=255_u32 {
            for by in 0..=255_u32 {
                let expected = (value * by * 2 + 255) / 510;
                let pixel = value * 0x0101_0101;
                assert_eq!(scale(pixel, by), expected * 0x0101_0101, "{value} * {by}");
            }
        }
    }

    #[test]
    fn channels_do_not_mix() {
        assert_eq!(scale(0xFF80_4020, 255), 0xFF80_4020);
        assert_eq!(scale(0xFF00_FF00, 128), 0x8000_8000);
        assert_eq!(scale(0xFF80_4020, 0), 0);
    }

    #[test]
    fn opaque_covers_and_transparent_does_nothing() {
        assert_eq!(over(0xFF12_3456, 0xFFAB_CDEF), 0xFFAB_CDEF);
        assert_eq!(over(0xFF12_3456, 0), 0xFF12_3456);
    }

    #[test]
    fn blending_never_overflows_a_channel() {
        for alpha in 0..=255 {
            let above = pack(Color::rgba(255, 255, 255, alpha));
            assert_eq!(over(0xFFFF_FFFF, above), 0xFFFF_FFFF);
        }
    }

    #[test]
    fn packs_and_unpacks() {
        assert_eq!(pack(Color::rgba(255, 0, 0, 128)), 0x8080_0000);
        assert_eq!(unpack(0x8080_0000), Color::rgba(255, 0, 0, 128));
        assert_eq!(unpack(0), Color::TRANSPARENT);
    }
}
