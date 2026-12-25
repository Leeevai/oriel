//! What shapes are filled with.

use crate::{Color, Picture, Pixmap, Point, PxRect, Rect, pixel};
use std::rc::Rc;

/// Colours along a line from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    stops: [(f32, Color); 8],
    len: usize,
}

impl Ramp {
    /// Colours at the given positions, which must not decrease.
    ///
    /// # Panics
    ///
    /// If there are no stops or more than eight.
    pub fn new(stops: &[(f32, Color)]) -> Self {
        assert!(
            (1..=8).contains(&stops.len()),
            "{} colour stops",
            stops.len()
        );
        let mut ramp = Self {
            stops: [(0.0, Color::TRANSPARENT); 8],
            len: stops.len(),
        };
        ramp.stops[..stops.len()].copy_from_slice(stops);
        ramp
    }

    /// Colours at equal distances.
    ///
    /// # Panics
    ///
    /// If there are no colours or more than eight.
    pub fn even(colors: &[Color]) -> Self {
        let last = (colors.len().max(2) - 1) as f32;
        let mut stops = [(0.0, Color::TRANSPARENT); 8];
        for (i, (stop, &color)) in stops.iter_mut().zip(colors).enumerate() {
            *stop = (i as f32 / last, color);
        }
        assert!((1..=8).contains(&colors.len()), "{} colours", colors.len());
        Self {
            stops,
            len: colors.len(),
        }
    }

    /// The colour at `t`, as premultiplied alpha, red, green and blue.
    fn at(&self, t: f32) -> [f32; 4] {
        let premultiplied = |color: Color| {
            let alpha = f32::from(color.a) / 255.0;
            let [r, g, b] = [color.r, color.g, color.b].map(|c| f32::from(c) * alpha);
            [f32::from(color.a), r, g, b]
        };
        let stops = &self.stops[..self.len];
        let next = stops.partition_point(|&(at, _)| at <= t);
        if next == 0 || next == stops.len() {
            return premultiplied(stops[next.saturating_sub(1)].1);
        }
        let ((start, from), (end, to)) = (stops[next - 1], stops[next]);
        let (from, to) = (premultiplied(from), premultiplied(to));
        let mix = (t - start) / (end - start);
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * mix)
    }

    fn table(&self) -> Box<[Wide; 256]> {
        Box::new(std::array::from_fn(|i| {
            Wide::new(self.at(i as f32 / 255.0))
        }))
    }
}

/// A premultiplied pixel with 8 more bits for every channel.
///
/// The extra bits decide how often [`Wide::narrow`] rounds up. Spread over a
/// fixed pattern, that hides the steps an 8-bit gradient would show.
#[derive(Clone, Copy)]
pub(crate) struct Wide([u16; 4]);

impl Wide {
    fn new(channels: [f32; 4]) -> Self {
        Self(channels.map(|c| (c * 256.0).round() as u16))
    }

    /// Rounds to a normal pixel. `noise` is between 0 and 255.
    fn narrow(self, noise: u16) -> u32 {
        u32::from_be_bytes(self.0.map(|c| ((c + noise) >> 8) as u8))
    }
}

/// An ordered pattern of thresholds from 2 to 254 that repeats every 8 pixels.
#[inline]
fn noise(x: i32, y: i32) -> u16 {
    const PATTERN: [[u8; 8]; 8] = [
        [0, 32, 8, 40, 2, 34, 10, 42],
        [48, 16, 56, 24, 50, 18, 58, 26],
        [12, 44, 4, 36, 14, 46, 6, 38],
        [60, 28, 52, 20, 62, 30, 54, 22],
        [3, 35, 11, 43, 1, 33, 9, 41],
        [51, 19, 59, 27, 49, 17, 57, 25],
        [15, 47, 7, 39, 13, 45, 5, 37],
        [63, 31, 55, 23, 61, 29, 53, 21],
    ];
    u16::from(PATTERN[(y & 7) as usize][(x & 7) as usize]) * 4 + 2
}

/// What a shape is filled with.
#[derive(Clone, Debug)]
pub enum Paint {
    /// One colour.
    Solid(Color),
    /// A gradient along the line between two points.
    Linear {
        /// Where the ramp starts.
        from: Point,
        /// Where it ends.
        to: Point,
        /// Its colours.
        ramp: Ramp,
    },
    /// A gradient from a point outwards.
    Radial {
        /// Where the ramp starts.
        center: Point,
        /// How far away it ends.
        radius: f32,
        /// Its colours.
        ramp: Ramp,
    },
    /// A picture stretched smoothly over an area. Meant for tiny pictures such
    /// as [`Picture::ambient`], as nothing is filtered when it shrinks.
    Stretch {
        /// The picture.
        picture: Picture,
        /// The area it is stretched over.
        area: Rect,
    },
}

impl Paint {
    /// A gradient from the top of `area` to its bottom.
    pub fn vertical(area: Rect, colors: &[Color]) -> Self {
        let from = Point::new(area.x, area.y);
        Self::Linear {
            from,
            to: Point::new(area.x, area.bottom()),
            ramp: Ramp::even(colors),
        }
    }

    /// A gradient from the left of `area` to its right.
    pub fn horizontal(area: Rect, colors: &[Color]) -> Self {
        let from = Point::new(area.x, area.y);
        Self::Linear {
            from,
            to: Point::new(area.right(), area.y),
            ramp: Ramp::even(colors),
        }
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

/// How logical units map to device pixels.
#[derive(Clone, Copy)]
pub(crate) struct Mapping {
    pub scale: f32,
    pub shift: Point,
}

impl Mapping {
    /// The logical position of the middle of a device pixel.
    fn middle(self, x: i32, y: i32) -> Point {
        Point::new(
            (x as f32 + 0.5) / self.scale - self.shift.x,
            (y as f32 + 0.5) / self.scale - self.shift.y,
        )
    }

    fn pixels(self, area: Rect) -> PxRect {
        let edge = |at: f32, shift: f32| ((at + shift) * self.scale).round() as i32;
        let (x0, y0) = (edge(area.x, self.shift.x), edge(area.y, self.shift.y));
        let (x1, y1) = (
            edge(area.right(), self.shift.x),
            edge(area.bottom(), self.shift.y),
        );
        PxRect::new(x0, y0, x1.max(x0 + 1), y1.max(y0 + 1))
    }
}

/// A paint ready to produce rows of pixels.
pub(crate) enum Shader {
    Solid(u32),
    Linear {
        table: Box<[Wide; 256]>,
        start: f32,
        across: f32,
        down: f32,
    },
    Radial {
        table: Box<[Wide; 256]>,
        center: Point,
        radius: f32,
        mapping: Mapping,
    },
    /// Pixels copied from a buffer whose top left corner is at the given place.
    Copy(Rc<Pixmap>, i32, i32),
    Stretch {
        source: Picture,
        area: PxRect,
    },
}

impl Shader {
    pub fn new(paint: Paint, mapping: Mapping) -> Self {
        match paint {
            Paint::Solid(color) => Self::Solid(pixel::pack(color)),
            Paint::Linear { from, to, ramp } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let length = (dx * dx + dy * dy).max(f32::EPSILON);
                let origin = mapping.middle(0, 0);
                Self::Linear {
                    table: ramp.table(),
                    start: ((origin.x - from.x) * dx + (origin.y - from.y) * dy) / length,
                    across: dx / length / mapping.scale,
                    down: dy / length / mapping.scale,
                }
            }
            Paint::Radial {
                center,
                radius,
                ramp,
            } => Self::Radial {
                table: ramp.table(),
                center,
                radius: radius.max(0.001),
                mapping,
            },
            Paint::Stretch { picture, area } => Self::Stretch {
                source: picture,
                area: mapping.pixels(area),
            },
        }
    }

    /// Writes the pixels of row `y` that start at column `x`.
    pub fn row(&self, x: i32, y: i32, out: &mut [u32]) {
        match self {
            Self::Solid(pixel) => out.fill(*pixel),
            Self::Linear {
                table,
                start,
                across,
                down,
            } => {
                let start = start + y as f32 * down + x as f32 * across;
                for (i, out) in out.iter_mut().enumerate() {
                    *out = shade(table, start + i as f32 * across, x + i as i32, y);
                }
            }
            Self::Radial {
                table,
                center,
                radius,
                mapping,
            } => {
                for (i, out) in out.iter_mut().enumerate() {
                    let x = x + i as i32;
                    *out = shade(table, mapping.middle(x, y).distance(*center) / radius, x, y);
                }
            }
            Self::Copy(source, left, top) => {
                let row = source.row((y - top) as usize);
                out.copy_from_slice(&row[(x - left) as usize..][..out.len()]);
            }
            Self::Stretch { source, area } => stretch(source.pixels(), *area, x, y, out),
        }
    }
}

/// The colour at `t`, rounded with the pattern of pixel `x`, `y`.
#[inline]
fn shade(table: &[Wide; 256], t: f32, x: i32, y: i32) -> u32 {
    let noise = noise(x, y);
    let index = t.clamp(0.0, 1.0) * 255.0 + f32::from(noise) / 256.0;
    table[(index as usize).min(255)].narrow(noise)
}

/// Reads a tiny picture between its pixels, so that it looks like soft light.
fn stretch(source: &Pixmap, area: PxRect, x: i32, y: i32, out: &mut [u32]) {
    // Position in the source, as the pixel before it and how far past its middle.
    let place = |at: i32, start: i32, length: usize, count: usize| {
        let position = ((at - start) as f32 + 0.5) / length as f32 * count as f32 - 0.5;
        let position = position.clamp(0.0, (count - 1) as f32);
        let before = position as usize;
        let past = ((position - before as f32) * 256.0) as u32;
        (before, (before + 1).min(count - 1), past)
    };
    let (above, below, down) = place(y, area.y0, area.height(), source.height());
    let (above, below) = (source.row(above), source.row(below));
    // Two channels fit in one number, each with room for the 16 bits it grows to.
    let mix = |a: u32, b: u32, t: u32| {
        let [a, b] = [a, b].map(|p| [u64::from(p >> 8 & 0xFF_00FF), u64::from(p & 0xFF_00FF)]);
        let spread = |pair: u64| (pair | pair << 16) & 0xFFFF_0000_FFFF;
        let t = u64::from(t);
        [0, 1].map(|i| spread(a[i]) * (256 - t) + spread(b[i]) * t)
    };
    let narrow = |pair: u64| (pair >> 16 & 0xFF) as u32 | ((pair >> 48 & 0xFF) as u32) << 16;
    for (i, out) in out.iter_mut().enumerate() {
        let x = x + i as i32;
        let (left, right, across) = place(x, area.x0, area.width(), source.width());
        let start = mix(above[left], below[left], down);
        let end = mix(above[right], below[right], down);
        let round = u64::from(noise(x, y)) * 0x100_0000_0100;
        let across = u64::from(across);
        let [alpha_green, red_blue] =
            [0, 1].map(|i| narrow(start[i] * (256 - across) + end[i] * across + round));
        *out = alpha_green << 8 | red_blue;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAT: Mapping = Mapping {
        scale: 1.0,
        shift: Point::new(0.0, 0.0),
    };

    fn row(paint: Paint, y: i32, len: usize) -> Vec<u32> {
        let mut out = vec![0; len];
        Shader::new(paint, FLAT).row(0, y, &mut out);
        out
    }

    #[test]
    fn a_ramp_reaches_its_colours() {
        let ramp = Ramp::even(&[Color::BLACK, Color::WHITE, Color::TRANSPARENT]);
        assert_eq!(ramp.at(-1.0), [255.0, 0.0, 0.0, 0.0]);
        assert_eq!(ramp.at(0.5), [255.0; 4]);
        assert_eq!(ramp.at(0.75), [127.5; 4]);
        assert_eq!(ramp.at(2.0), [0.0; 4]);
        assert_eq!(Ramp::new(&[(0.5, Color::WHITE)]).at(0.1), [255.0; 4]);
    }

    #[test]
    fn a_horizontal_gradient_runs_from_left_to_right() {
        let area = Rect::new(0.0, 0.0, 100.0, 10.0);
        let pixels = row(
            Paint::horizontal(area, &[Color::BLACK, Color::WHITE]),
            3,
            100,
        );
        assert!(pixels.iter().all(|p| p >> 24 == 255));
        assert!(pixels[0] & 0xFF < 6);
        assert!((120..136).contains(&(pixels[50] & 0xFF)));
        assert!(pixels[99] & 0xFF > 249);
    }

    #[test]
    fn a_vertical_gradient_has_even_rows() {
        let area = Rect::new(0.0, 0.0, 100.0, 100.0);
        let paint = Paint::vertical(area, &[Color::BLACK, Color::WHITE]);
        let greys: Vec<_> = row(paint, 50, 8).iter().map(|p| p & 0xFF).collect();
        assert!(greys.iter().all(|g| (125..=133).contains(g)), "{greys:?}");
    }

    #[test]
    fn rounding_follows_a_pattern_without_changing_the_average() {
        let quarter = Wide::new([255.0, 10.25, 10.25, 10.25]);
        let pixels: Vec<_> = (0..64)
            .map(|i| quarter.narrow(noise(i % 8, i / 8)) & 0xFF)
            .collect();
        assert_eq!(pixels.iter().filter(|&&p| p == 11).count(), 16);
        assert_eq!(pixels.iter().filter(|&&p| p == 10).count(), 48);
    }

    #[test]
    fn rounding_keeps_solid_colours_solid() {
        for value in [0.0, 1.0, 128.0, 255.0] {
            let wide = Wide::new([value; 4]);
            for i in 0..64 {
                assert_eq!(wide.narrow(noise(i % 8, i / 8)), value as u32 * 0x0101_0101);
            }
        }
    }

    #[test]
    fn a_radial_gradient_starts_in_the_middle() {
        let ramp = Ramp::even(&[Color::WHITE, Color::BLACK]);
        let paint = Paint::Radial {
            center: Point::new(50.5, 0.5),
            radius: 25.0,
            ramp,
        };
        let pixels = row(paint, 0, 100);
        assert!(pixels[50] & 0xFF > 250);
        assert_eq!(pixels[20], 0xFF00_0000);
        assert!((pixels[40] & 0xFF).abs_diff(pixels[60] & 0xFF) <= 2);
    }

    #[test]
    fn stretching_keeps_colours_and_blends_between_them() {
        let picture = Picture::new(Pixmap::from_pixels(2, 1, vec![0xFFFF_0000, 0xFF00_00FF]));
        let area = Rect::new(0.0, 0.0, 40.0, 4.0);
        let pixels = row(Paint::Stretch { picture, area }, 1, 40);
        assert_eq!((pixels[0], pixels[39]), (0xFFFF_0000, 0xFF00_00FF));
        assert!(pixels.iter().all(|p| p >> 24 == 255));
        let middle = pixels[20];
        assert!((110..146).contains(&(middle >> 16 & 0xFF)), "{middle:08x}");
        assert!((110..146).contains(&(middle & 0xFF)), "{middle:08x}");
    }
}
