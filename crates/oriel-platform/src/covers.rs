//! Artwork, as players hand it out: a file with a picture.

use oriel_draw::Picture;
#[cfg(any(windows, test))]
use oriel_draw::Pixmap;
use oriel_ui::Cover;
use std::sync::Arc;

/// The longest side that artwork is kept at, in pixels.
const SIDE: usize = 512;
/// How wide the border of Spotify is on either side of a cover, as a share of the whole.
#[cfg(any(windows, test))]
const BORDER: f32 = 33.0 / 300.0;

/// Makes a cover of artwork, which is not needed any more after that. With `trace`, it
/// says so when there is no picture in it.
pub(crate) fn read(bytes: &[u8], trace: bool) -> Option<Arc<Cover>> {
    let picture = Picture::decode(bytes, SIDE);
    if trace && picture.is_none() {
        eprintln!("oriel: {} bytes of artwork are no picture", bytes.len());
    }
    Some(Arc::new(picture?.into()))
}

/// Does the same for Spotify on Windows, which puts covers into a frame with its logo.
#[cfg(any(windows, test))]
pub(crate) fn read_framed(bytes: &[u8], trace: bool) -> Option<Arc<Cover>> {
    let cover = read(bytes, trace)?;
    let pixels = cover.picture.pixels();
    let Some((left, side)) = within_frame(pixels) else {
        return Some(cover);
    };
    let rows = (0..side).flat_map(|y| &pixels.row(y)[left..left + side]);
    let inner = Pixmap::from_pixels(side, side, rows.copied().collect());
    Some(Arc::new(Picture::new(inner).into()))
}

/// Finds the cover in the frame of Spotify. It has a border to its left and right, a logo
/// below, and nothing above. Returns where it begins, and how long its sides are.
#[cfg(any(windows, test))]
fn within_frame(pixels: &Pixmap) -> Option<(usize, usize)> {
    let (width, height) = (pixels.width(), pixels.height());
    let corner = *pixels.pixels().first()?;
    let is_frame = |pixel: &u32| {
        let mut parts = pixel.to_be_bytes().into_iter().zip(corner.to_be_bytes());
        parts.all(|(one, other)| one.abs_diff(other) <= 8)
    };
    let is_border = |x: &usize| (0..height).all(|y| is_frame(&pixels.row(y)[*x]));
    let left = (0..width).take_while(is_border).count();
    let right = (0..width).rev().take_while(is_border).count();
    let side = width.checked_sub(left + right)?;
    if left == 0 || left.abs_diff(right) > 2 || side > height || side * 2 < width {
        return None;
    }
    // No cover is clear at its sides. One with a border of its own has it above too.
    let is_clear = corner >> 24 == 0;
    let is_usual = (left as f32 / width as f32 - BORDER).abs() < 0.01;
    let is_open = !pixels.row(0).iter().all(is_frame);
    (is_clear || is_usual && is_open).then_some((left, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COVER: u32 = 0xFFB0_4020;
    const LOGO: u32 = 0xFF1E_D760;

    /// A picture whose colours are worked out from their places, in 300ths of its sides.
    fn drawn(size: usize, color: impl Fn(usize, usize) -> u32) -> Vec<u8> {
        let place = |i: usize| (i % size * 300 / size, i / size * 300 / size);
        let pixels = (0..size * size).map(place).map(|(x, y)| color(x, y));
        Pixmap::from_pixels(size, size, pixels.collect()).to_png()
    }

    #[test]
    fn the_frame_of_spotify_is_cut_off() {
        for (size, frame) in [(300, 0), (512, 0), (300, 0xFF12_1212), (640, 0xFFFF_FFFF)] {
            let artwork = drawn(size, |x, y| match (x, y) {
                (33..267, 0..234) => COVER,
                (110..190, 252..276) => LOGO,
                _ => frame,
            });
            let cover = read_framed(&artwork, false).unwrap();
            let pixels = cover.picture.pixels();
            let expected = size.min(SIDE) * 234 / 300;
            assert!(pixels.width().abs_diff(expected) <= 2, "{size}");
            assert_eq!(pixels.width(), pixels.height());
            let inside = &pixels.row(pixels.height() / 2)[2..pixels.width() - 2];
            assert!(inside.iter().all(|pixel| *pixel == COVER), "{size}");
        }
    }

    #[test]
    fn covers_without_a_frame_stay_whole() {
        let colors: [fn(usize, usize) -> u32; 4] = [
            |_, _| COVER,
            |x, y| 0xFF00_0000 | (x / 2 * 256 + y / 2) as u32,
            // A border of its own, which is as wide as that of Spotify.
            |x, y| match (x, y) {
                (33..267, 33..267) => COVER,
                _ => 0xFFFF_FFFF,
            },
            // A stripe on both sides, but not as wide.
            |x, _| if (12..288).contains(&x) { COVER } else { LOGO },
        ];
        for color in colors {
            let cover = read_framed(&drawn(300, color), false).unwrap();
            assert_eq!(cover.picture.pixels().width(), 300);
        }
        assert!(read_framed(b"no picture", false).is_none());
    }
}
