//! Changing the size of pictures.

use crate::{Pixmap, Rect};

/// So many rows are narrowed together. That takes a third of the time of one by one.
const ROWS: usize = 4;

/// The source pixels that make up one result pixel along one axis.
struct Taps {
    first: usize,
    weights: Vec<f32>,
}

/// Scales `area` of `source` to `width` by `height` pixels.
///
/// The filter is Catmull-Rom, widened when shrinking so that every source pixel
/// counts. It keeps edges sharp without the halos of a stronger filter.
pub(crate) fn resample(source: &Pixmap, area: Rect, width: usize, height: usize) -> Pixmap {
    if source.width() == 0 || source.height() == 0 || width == 0 || height == 0 {
        return Pixmap::new(width, height);
    }
    let columns = taps(area.x, area.w, source.width(), width);
    let rows = taps(area.y, area.h, source.height(), height);
    // First sideways, for the source rows that matter.
    let first = rows.iter().map(|tap| tap.first).min().unwrap_or(0);
    let last = rows
        .iter()
        .map(|tap| tap.first + tap.weights.len())
        .max()
        .unwrap_or(0);
    let mut narrowed = vec![[0.0; 4]; width * (last - first)];
    let mut values = vec![[[0.0; 4]; ROWS]; source.width()];
    for (rows, y) in narrowed
        .chunks_mut(width * ROWS)
        .zip((first..).step_by(ROWS))
    {
        for row in 0..rows.len() / width {
            for (values, pixel) in values.iter_mut().zip(source.row(y + row)) {
                values[row] = pixel.to_be_bytes().map(f32::from);
            }
        }
        for (x, tap) in columns.iter().enumerate() {
            let mut sums = [[0.0; 4]; ROWS];
            for (values, weight) in values[tap.first..].iter().zip(&tap.weights) {
                for (sum, value) in sums.iter_mut().zip(values) {
                    add(sum, *value, *weight);
                }
            }
            for (place, sum) in rows[x..].iter_mut().step_by(width).zip(sums) {
                *place = sum;
            }
        }
    }
    // Then downwards.
    let mut pixels = Vec::with_capacity(width * height);
    let mut sums = vec![[0.0; 4]; width];
    for tap in &rows {
        sums.fill([0.0; 4]);
        for (i, weight) in tap.weights.iter().enumerate() {
            let row = &narrowed[(tap.first - first + i) * width..][..width];
            for (sum, value) in sums.iter_mut().zip(row) {
                add(sum, *value, *weight);
            }
        }
        pixels.extend(sums.iter().map(|&[alpha, red, green, blue]| {
            // The filter can overshoot, but no colour may exceed its alpha.
            let alpha = alpha.round().clamp(0.0, 255.0);
            let color = [red, green, blue].map(|c| c.round().clamp(0.0, alpha) as u8);
            u32::from_be_bytes([alpha as u8, color[0], color[1], color[2]])
        }));
    }
    Pixmap::from_pixels(width, height, pixels)
}

#[inline]
fn add(sum: &mut [f32; 4], value: [f32; 4], weight: f32) {
    for (sum, value) in sum.iter_mut().zip(value) {
        *sum += value * weight;
    }
}

fn taps(start: f32, length: f32, source: usize, target: usize) -> Vec<Taps> {
    let ratio = length / target as f32;
    let spread = ratio.max(1.0);
    (0..target)
        .map(|i| {
            let middle = start + (i as f32 + 0.5) * ratio;
            let first = ((middle - 2.0 * spread).floor().max(0.0) as usize).min(source - 1);
            let last = ((middle + 2.0 * spread).ceil() as usize).clamp(first + 1, source);
            let mut weights: Vec<_> = (first..last)
                .map(|s| cubic((s as f32 + 0.5 - middle) / spread))
                .collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            Taps { first, weights }
        })
        .collect()
}

/// The Catmull-Rom kernel.
fn cubic(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(map: &Pixmap) -> Rect {
        Rect::new(0.0, 0.0, map.width() as f32, map.height() as f32)
    }

    #[test]
    fn the_same_size_changes_nothing() {
        let pixels = (0..12).map(|i| 0xFF00_0000 + i * 0x0013_0711).collect();
        let map = Pixmap::from_pixels(4, 3, pixels);
        assert_eq!(resample(&map, all(&map), 4, 3), map);
    }

    #[test]
    fn a_single_colour_stays_that_colour() {
        let map = Pixmap::from_pixels(7, 5, vec![0x8040_2010; 35]);
        for (width, height) in [(3, 2), (1, 1), (20, 31)] {
            let scaled = resample(&map, all(&map), width, height);
            assert!(
                scaled.pixels().iter().all(|&p| p == 0x8040_2010),
                "{width} by {height}"
            );
        }
    }

    #[test]
    fn shrinking_averages() {
        let pixels = (0..64)
            .map(|i| if i % 2 == 0 { 0xFF00_0000 } else { 0xFFFF_FFFF })
            .collect();
        let map = Pixmap::from_pixels(64, 1, pixels);
        for pixel in resample(&map, all(&map), 8, 1).pixels() {
            assert!((117..=138).contains(&(pixel & 0xFF)), "{pixel:08x}");
        }
    }

    #[test]
    fn every_row_stays_in_its_place() {
        for height in 1..10 {
            let rows = (0..height).map(|y| 0xFF00_0000 + y as u32 * 0x0010_0804);
            let map = Pixmap::from_pixels(6, height, rows.flat_map(|row| [row; 6]).collect());
            let narrow = resample(&map, all(&map), 3, height);
            for y in 0..height {
                assert_eq!(narrow.row(y), &map.row(y)[..3], "row {y} of {height}");
            }
        }
    }

    #[test]
    fn only_the_area_is_used() {
        let map = Pixmap::from_pixels(20, 1, [[0xFFFF_0000; 10], [0xFF00_00FF; 10]].concat());
        let left = resample(&map, Rect::new(0.0, 0.0, 6.0, 1.0), 3, 1);
        assert_eq!(left.pixels(), [0xFFFF_0000; 3]);
    }

    #[test]
    fn colours_never_exceed_their_alpha() {
        let pixels = (0..64)
            .map(|i| if i % 5 < 2 { 0xFFFF_FFFF } else { 0 })
            .collect();
        let map = Pixmap::from_pixels(8, 8, pixels);
        for pixel in resample(&map, all(&map), 23, 5).pixels() {
            assert!(pixel >> 16 & 0xFF <= pixel >> 24, "{pixel:08x}");
        }
    }

    #[test]
    fn nothing_gives_nothing() {
        assert_eq!(
            resample(&Pixmap::new(0, 0), Rect::default(), 2, 1),
            Pixmap::new(2, 1)
        );
    }
}
