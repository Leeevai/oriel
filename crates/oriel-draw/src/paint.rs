//! What shapes are filled with.

use crate::{Color, Picture, Pixmap, Point, PxRect, Rect, pixel};
use std::{cell::RefCell, ops::Range};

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
        let next = self.stops[..self.len].partition_point(|&(at, _)| at <= t);
        blend(&self.premultiplied()[..self.len], next, t)
    }

    fn premultiplied(&self) -> [(f32, [f32; 4]); 8] {
        self.stops.map(|(at, color)| {
            let alpha = f32::from(color.a) / 255.0;
            let [r, g, b] = [color.r, color.g, color.b].map(|c| f32::from(c) * alpha);
            (at, [f32::from(color.a), r, g, b])
        })
    }

    /// Whether nothing shines through any of its colours.
    fn is_opaque(&self) -> bool {
        self.stops[..self.len]
            .iter()
            .all(|(_, color)| color.a == 255)
    }

    /// The colours from 0 to 1. Every gradient needs that whenever it is painted, so it
    /// goes along the stops only once.
    fn table(&self) -> Box<[Wide; 256]> {
        let stops = &self.premultiplied()[..self.len];
        let mut next = 0;
        Box::new(std::array::from_fn(|i| {
            let t = i as f32 / 255.0;
            while stops.get(next).is_some_and(|&(at, _)| at <= t) {
                next += 1;
            }
            Wide::new(blend(stops, next, t))
        }))
    }
}

/// The colour at `t`, which is before the stop `next` and not before the others.
fn blend(stops: &[(f32, [f32; 4])], next: usize, t: f32) -> [f32; 4] {
    if next == 0 || next == stops.len() {
        return stops[next.saturating_sub(1)].1;
    }
    let ((start, from), (end, to)) = (stops[next - 1], stops[next]);
    let mix = (t - start) / (end - start);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * mix)
}

/// A premultiplied pixel with 8 more bits for every channel.
///
/// The extra bits decide how often [`Wide::narrow`] rounds up. Spread over a
/// fixed pattern, that hides the steps an 8-bit gradient would show.
#[derive(Clone, Copy)]
pub(crate) struct Wide([u16; 4]);

impl Wide {
    fn new(channels: [f32; 4]) -> Self {
        // Older processors have no instruction for `round`, and nothing here is negative.
        Self(channels.map(|c| (c * 256.0 + 0.5) as u16))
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

    /// The colour at a place.
    pub fn color_at(&self, at: Point) -> Color {
        let on = |ramp: &Ramp, t: f32| pixel::unpack(Wide::new(ramp.at(t)).narrow(128));
        match self {
            Self::Solid(color) => *color,
            Self::Linear { from, to, ramp } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let length = (dx * dx + dy * dy).max(f32::EPSILON);
                let t = ((at.x - from.x) * dx + (at.y - from.y) * dy) / length;
                on(ramp, t)
            }
            Self::Radial {
                center,
                radius,
                ramp,
            } => on(ramp, at.distance(*center) / radius.max(0.001)),
            Self::Stretch { picture, area } => {
                let pixels = picture.pixels();
                let (width, height) = (pixels.width(), pixels.height());
                // Between which two pixels, and how far from the first to the second.
                let place = |share: f32, count: usize| {
                    let last = count.saturating_sub(1);
                    let at = (share * count as f32 - 0.5).clamp(0.0, last as f32);
                    (at as usize, (at as usize + 1).min(last), at.fract())
                };
                let (left, right, across) = place((at.x - area.x) / area.w.max(1.0), width);
                let (above, below, down) = place((at.y - area.y) / area.h.max(1.0), height);
                let along = |row: usize| {
                    let row = pixels.row(row);
                    pixel::unpack(row[left]).mix(pixel::unpack(row[right]), across)
                };
                along(above).mix(along(below), down)
            }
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
        opaque: bool,
        start: f32,
        across: f32,
        down: f32,
    },
    Radial {
        table: Box<[Wide; 256]>,
        opaque: bool,
        center: Point,
        radius: f32,
        mapping: Mapping,
    },
    /// Pixels copied from a buffer whose top left corner is at the given place.
    Copy(Picture, i32, i32),
    Stretch(Stretch),
    Zoomed(Zoomed),
}

impl Shader {
    /// `columns` are all that will be asked for.
    pub fn new(paint: Paint, mapping: Mapping, columns: Range<i32>) -> Self {
        match paint {
            Paint::Solid(color) => Self::Solid(pixel::pack(color)),
            Paint::Linear { from, to, ramp } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let length = (dx * dx + dy * dy).max(f32::EPSILON);
                let origin = mapping.middle(0, 0);
                Self::Linear {
                    table: ramp.table(),
                    opaque: ramp.is_opaque(),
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
                opaque: ramp.is_opaque(),
                center,
                radius: radius.max(0.001),
                mapping,
            },
            Paint::Stretch { picture, area } => {
                Self::Stretch(Stretch::new(picture, mapping.pixels(area), &columns))
            }
        }
    }

    /// Whether every pixel hides what is below it.
    pub fn is_opaque(&self) -> bool {
        match self {
            Self::Solid(pixel) => pixel >> 24 == 255,
            Self::Linear { opaque, .. } | Self::Radial { opaque, .. } => *opaque,
            Self::Copy(..) | Self::Zoomed(_) => false,
            Self::Stretch(stretch) => stretch.opaque,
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
                ..
            } => {
                let start = start + y as f32 * down + x as f32 * across;
                if *across == 0.0 {
                    // Only the pattern changes along the row, every 8 pixels.
                    let pattern: [u32; 8] =
                        std::array::from_fn(|i| shade(table, start, x + i as i32, y));
                    for part in out.chunks_mut(8) {
                        part.copy_from_slice(&pattern[..part.len()]);
                    }
                    return;
                }
                for (i, out) in out.iter_mut().enumerate() {
                    *out = shade(table, start + i as f32 * across, x + i as i32, y);
                }
            }
            Self::Radial {
                table,
                center,
                radius,
                mapping,
                ..
            } => {
                for (i, out) in out.iter_mut().enumerate() {
                    let x = x + i as i32;
                    *out = shade(table, mapping.middle(x, y).distance(*center) / radius, x, y);
                }
            }
            Self::Copy(source, left, top) => {
                let row = source.pixels().row((y - top) as usize);
                out.copy_from_slice(&row[(x - left) as usize..][..out.len()]);
            }
            Self::Stretch(stretch) => stretch.row(x, y, out),
            Self::Zoomed(zoomed) => zoomed.row(x, y, out),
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
pub(crate) struct Stretch {
    source: Picture,
    area: PxRect,
    /// The columns of the area that are needed, counted from its left.
    columns: Range<usize>,
    opaque: bool,
    /// The two rows of the picture that were needed last, already stretched
    /// sideways. Many rows of the area lie between the same two.
    rows: RefCell<[SourceRow; 2]>,
}

/// A row of a picture, with 8 more bits for every channel.
struct SourceRow {
    /// Which one it is, once it is known.
    index: Option<usize>,
    pixels: Vec<[u16; 4]>,
}

impl Stretch {
    fn new(source: Picture, area: PxRect, columns: &Range<i32>) -> Self {
        let last = area.width() as i32 - 1;
        // Beside the area, the nearest one is needed.
        let start = (columns.start - area.x0).clamp(0, last);
        let end = (columns.end - 1 - area.x0).clamp(start, last) + 1;
        let empty = || SourceRow {
            index: None,
            pixels: Vec::new(),
        };
        Self {
            opaque: source.pixels().pixels().iter().all(|p| p >> 24 == 255),
            source,
            area,
            columns: start as usize..end as usize,
            rows: RefCell::new([empty(), empty()]),
        }
    }

    /// Where a pixel lies in the picture: between which two, and how far from
    /// the first to the second, up to 256.
    fn place(at: i32, start: i32, length: usize, count: usize) -> (usize, usize, u32) {
        let position = ((at - start) as f32 + 0.5) / length as f32 * count as f32 - 0.5;
        let position = position.clamp(0.0, (count - 1) as f32);
        let before = position as usize;
        let past = ((position - before as f32) * 256.0) as u32;
        (before, (before + 1).min(count - 1), past)
    }

    /// Stretches a row of the picture over the columns that are needed.
    fn spread(&self, index: usize, row: &mut SourceRow) {
        let source = self.source.pixels();
        let pixels = source.row(index);
        row.index = Some(index);
        row.pixels.clear();
        row.pixels.extend(self.columns.clone().map(|x| {
            let (left, right, past) = Self::place(x as i32, 0, self.area.width(), source.width());
            let (left, right) = (pixels[left].to_ne_bytes(), pixels[right].to_ne_bytes());
            std::array::from_fn(|c| {
                (u32::from(left[c]) * (256 - past) + u32::from(right[c]) * past) as u16
            })
        }));
    }

    fn row(&self, x: i32, y: i32, out: &mut [u32]) {
        let height = self.source.pixels().height();
        let (above, below, down) = Self::place(y, self.area.y0, self.area.height(), height);
        let mut rows = self.rows.borrow_mut();
        // Going down, the lower row soon becomes the upper one.
        if rows[1].index == Some(above) && rows[0].index != Some(above) {
            rows.swap(0, 1);
        }
        for (row, index) in rows.iter_mut().zip([above, below]) {
            if row.index != Some(index) {
                self.spread(index, row);
            }
        }
        let (above, below) = (&rows[0].pixels, &rows[1].pixels);
        // Beside the area, its outermost pixels go on.
        let width = self.area.width() as i32;
        let start = (x - self.area.x0).clamp(0, width);
        let end = (x + out.len() as i32 - self.area.x0).clamp(start, width);
        let (left, rest) = out.split_at_mut(((self.area.x0 - x).max(0) as usize).min(out.len()));
        let (inside, right) = rest.split_at_mut((end - start) as usize);
        let after = x + (left.len() + inside.len()) as i32;
        let mix = |from: usize, x: i32, out: &mut [u32]| {
            let (from, len) = (from - self.columns.start, out.len());
            mix_rows(
                &above[from..][..len],
                &below[from..][..len],
                down,
                x,
                y,
                out,
            );
        };
        for (i, out) in left.iter_mut().enumerate() {
            mix(0, x + i as i32, std::slice::from_mut(out));
        }
        mix(start as usize, self.area.x0 + start, inside);
        for (i, out) in right.iter_mut().enumerate() {
            mix(
                width as usize - 1,
                after + i as i32,
                std::slice::from_mut(out),
            );
        }
    }
}

/// Mixes two rows, `down` parts of 256 from the second, and rounds with the
/// pattern of the pixels from `x` on. Written so that it is done for many
/// channels at once.
fn mix_rows(above: &[[u16; 4]], below: &[[u16; 4]], down: u32, x: i32, y: i32, out: &mut [u32]) {
    let pattern: [u32; 8] = std::array::from_fn(|i| u32::from(noise(x + i as i32, y)));
    let mix = |above: &[u16; 4], below: &[u16; 4], noise: u32| {
        u32::from_ne_bytes(std::array::from_fn(|c| {
            let mixed = u32::from(above[c]) * (256 - down) + u32::from(below[c]) * down;
            (((mixed >> 8) + noise) >> 8) as u8
        }))
    };
    let (outs, out) = out.as_chunks_mut::<8>();
    let (aboves, above) = above.as_chunks::<8>();
    let (belows, below) = below.as_chunks::<8>();
    for ((out, above), below) in outs.iter_mut().zip(aboves).zip(belows) {
        for i in 0..8 {
            out[i] = mix(&above[i], &below[i], pattern[i]);
        }
    }
    for (i, out) in out.iter_mut().enumerate() {
        *out = mix(&above[i], &below[i], pattern[i]);
    }
}

/// Pixels that are shown larger or smaller, between those of the target.
pub(crate) struct Zoomed {
    source: Pixmap,
    /// Where their corner is.
    left: f32,
    top: f32,
    size: f32,
    /// Whether they are on pixels of the target as they are.
    fits: bool,
    /// What is above and below them.
    nothing: Vec<u32>,
    /// A row between two of them, with nothing at both of its ends.
    row: RefCell<Vec<u32>>,
}

impl Zoomed {
    pub fn new(source: Pixmap, left: f32, top: f32, size: f32) -> Self {
        // Nobody can see a hundredth of a pixel.
        let even = |at: f32| match at.round() {
            pixel if (at - pixel).abs() < 0.01 => pixel,
            _ => at,
        };
        let (left, top) = (even(left), even(top));
        Self {
            nothing: vec![0; source.width()],
            source,
            left,
            top,
            size: size.max(0.001),
            fits: size == 1.0 && left.fract() == 0.0 && top.fract() == 0.0,
            row: RefCell::default(),
        }
    }

    pub fn into_pixels(self) -> Pixmap {
        self.source
    }

    /// The pixels of the target that they can touch.
    pub fn area(&self) -> PxRect {
        let end = |start: f32, length: usize| (start + length as f32 * self.size).ceil() as i32;
        PxRect::new(
            self.left.floor() as i32,
            self.top.floor() as i32,
            end(self.left, self.source.width()),
            end(self.top, self.source.height()),
        )
    }

    /// Which one is at the middle of a pixel of the target.
    fn place(&self, at: i32, start: f32) -> f32 {
        (at as f32 + 0.5 - start) / self.size - 0.5
    }

    /// The two rows at one of the target, and how far it is from the first to the second.
    fn rows(&self, y: i32) -> ([&[u32]; 2], u32) {
        let height = self.source.height() as i32;
        let pixels = |at: i32| match at {
            at if (0..height).contains(&at) => self.source.row(at as usize),
            _ => &self.nothing,
        };
        let down = self.place(y, self.top);
        let above = down.floor();
        let share = ((down - above) * 256.0) as u32;
        ([pixels(above as i32), pixels(above as i32 + 1)], share)
    }

    /// Whether there is nothing in a row of the target.
    pub fn is_empty(&self, y: i32) -> bool {
        let (rows, _) = self.rows(y);
        rows.iter().all(|row| row.iter().all(|pixel| *pixel == 0))
    }

    fn row(&self, x: i32, y: i32, out: &mut [u32]) {
        const ONE: f32 = 65536.0;
        let ([above, below], share) = self.rows(y);
        let from = usize::try_from(x - self.left as i32).ok();
        let same = from.and_then(|from| above.get(from..from + out.len()));
        if let Some(same) = same.filter(|_| self.fits) {
            return out.copy_from_slice(same);
        }
        let mut row = self.row.borrow_mut();
        row.clear();
        row.push(0);
        row.extend(above.iter().zip(below).map(|(a, b)| between(*a, *b, share)));
        row.push(0);
        // Counted in parts of a pixel from the empty one at the left.
        let last = (row.len() - 1) as i64 * ONE as i64 - 1;
        let step = (ONE / self.size) as i64;
        let start = ((self.place(x, self.left) + 1.0) * ONE) as i64;
        for (out, i) in out.iter_mut().zip(0..) {
            let at = (start + i * step).clamp(0, last);
            let (before, share) = ((at >> 16) as usize, (at >> 8 & 0xFF) as u32);
            *out = between(row[before], row[before + 1], share);
        }
    }
}

/// A pixel with `share` parts of 256 of the second, and the rest of the first.
fn between(first: u32, second: u32, share: u32) -> u32 {
    const EVERY_OTHER: u32 = 0x00FF_00FF;
    let mix = |first: u32, second: u32| {
        (first & EVERY_OTHER) * (256 - share) + (second & EVERY_OTHER) * share
    };
    let alpha_green = mix(first >> 8, second >> 8) & !EVERY_OTHER;
    alpha_green | (mix(first, second) >> 8 & EVERY_OTHER)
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
        Shader::new(paint, FLAT, 0..len as i32).row(0, y, &mut out);
        out
    }

    #[test]
    fn a_colour_at_a_place_is_the_one_that_is_drawn() {
        let area = Rect::new(2.0, 1.0, 20.0, 10.0);
        let [red, blue] = [Color::rgb(200, 0, 0), Color::rgb(0, 40, 240)];
        let pixels = [red, blue, blue, red].map(pixel::pack).to_vec();
        let picture = Picture::new(Pixmap::from_pixels(2, 2, pixels));
        for paint in [
            Paint::Solid(red),
            Paint::vertical(area, &[red, blue]),
            Paint::horizontal(area, &[red, blue]),
            Paint::Radial {
                center: Point::new(12.0, 6.0),
                radius: 9.0,
                ramp: Ramp::even(&[red, blue]),
            },
            Paint::Stretch { picture, area },
        ] {
            for y in [0, 4, 11] {
                for (x, drawn) in row(paint.clone(), y, 24).into_iter().enumerate() {
                    let at = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                    let (said, drawn) = (paint.color_at(at), pixel::unpack(drawn));
                    let off = |a: u8, b: u8| a.abs_diff(b);
                    let off = off(said.r, drawn.r).max(off(said.b, drawn.b));
                    assert!(off <= 2, "{said:?} is {drawn:?} at {x}, {y} of {paint:?}");
                }
            }
        }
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
    fn a_table_has_the_colours_of_its_ramp() {
        let [red, blue] = [Color::rgb(200, 0, 0), Color::rgb(0, 40, 240)];
        for ramp in [
            Ramp::even(&[red]),
            Ramp::even(&[red.faded(0.38), red.faded(0.02)]),
            Ramp::even(&[red, blue, Color::WHITE, red, blue, Color::TRANSPARENT]),
            // One that begins late, jumps, and ends early.
            Ramp::new(&[(0.2, red), (0.5, blue), (0.5, Color::WHITE), (0.7, red)]),
        ] {
            for (i, Wide(found)) in ramp.table().iter().enumerate() {
                let exact = ramp.at(i as f32 / 255.0);
                assert_eq!(*found, exact.map(|c| (c * 256.0).round() as u16), "{i}");
            }
        }
    }

    #[test]
    fn pixels_can_be_shown_larger_and_smaller() {
        let zoomed = |left: f32, size: f32| {
            let source = Pixmap::from_pixels(2, 1, vec![0xFF00_0000, 0xFFFF_FFFF]);
            Zoomed::new(source, left, 0.0, size)
        };
        let row = |zoomed: &Zoomed, x: i32| {
            let mut out = [0; 4];
            zoomed.row(x, 0, &mut out);
            out
        };
        assert_eq!(zoomed(3.0, 1.0).area(), PxRect::new(3, 0, 5, 1));
        let same = row(&zoomed(3.0, 1.0), 2);
        assert_eq!(same, [0, 0xFF00_0000, 0xFFFF_FFFF, 0], "nothing changes");
        let half = row(&zoomed(3.5, 1.0), 3);
        assert_eq!(half, [0x7F00_0000, 0xFF7F_7F7F, 0x7F7F_7F7F, 0]);
        assert_eq!(zoomed(0.0, 2.0).area(), PxRect::new(0, 0, 4, 2));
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

    #[test]
    fn stretching_goes_on_beside_the_area_and_in_any_part_of_it() {
        let colors = vec![0xFFFF_0000, 0xFF00_00FF, 0xFF00_FF00, 0xFFFF_FFFF];
        let picture = Picture::new(Pixmap::from_pixels(2, 2, colors));
        let area = Rect::new(10.0, 0.0, 40.0, 20.0);
        let shader = |columns: Range<i32>| {
            let picture = picture.clone();
            Shader::new(Paint::Stretch { picture, area }, FLAT, columns)
        };
        let all = shader(0..60);
        assert!(all.is_opaque());
        let mut whole = [0; 60];
        for y in [0, 9, 19, 4] {
            all.row(0, y, &mut whole);
            assert_eq!(whole[3] >> 24, 255);
            for (start, end) in [(0, 7), (5, 12), (13, 30), (30, 60), (55, 60)] {
                let columns = start as i32..end as i32;
                for shader in [&all, &shader(columns)] {
                    let mut part = vec![0; end - start];
                    shader.row(start as i32, y, &mut part);
                    assert_eq!(part, whole[start..end], "{start}..{end} of row {y}");
                }
            }
        }
        all.row(0, 0, &mut whole);
        assert_eq!((whole[0], whole[59]), (0xFFFF_0000, 0xFF00_00FF));
    }

    #[test]
    fn only_paints_without_holes_are_opaque() {
        let area = Rect::new(0.0, 0.0, 10.0, 10.0);
        let opaque = |paint: Paint| Shader::new(paint, FLAT, 0..9).is_opaque();
        assert!(opaque(Paint::vertical(area, &[Color::BLACK, Color::WHITE])));
        assert!(!opaque(Paint::vertical(
            area,
            &[Color::BLACK, Color::TRANSPARENT]
        )));
        assert!(!opaque(Color::BLACK.faded(0.5).into()));
        let glass = Picture::new(Pixmap::from_pixels(1, 1, vec![0x8000_0000]));
        assert!(!opaque(Paint::Stretch {
            picture: glass,
            area
        }));
    }
}
