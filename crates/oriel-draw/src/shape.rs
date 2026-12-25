//! Shapes, and how much of every pixel they cover.
//!
//! Edges sit on whole pixels, which keeps them crisp and leaves only the
//! corners to smooth. A corner is measured once and kept as a small tile, so
//! filling a large panel costs little more than filling its rows.

use crate::PxRect;
use crate::Rect;
use std::{ops::Range, rc::Rc};

/// Corner radii, one for each corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
    /// Top left.
    pub top_left: f32,
    /// Top right.
    pub top_right: f32,
    /// Bottom right.
    pub bottom_right: f32,
    /// Bottom left.
    pub bottom_left: f32,
}

impl Radii {
    /// The same radius on all corners.
    pub const fn all(radius: f32) -> Self {
        Self {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }

    /// Only the top corners.
    pub const fn top(radius: f32) -> Self {
        Self {
            bottom_right: 0.0,
            bottom_left: 0.0,
            ..Self::all(radius)
        }
    }

    /// Only the bottom corners.
    pub const fn bottom(radius: f32) -> Self {
        Self {
            top_left: 0.0,
            top_right: 0.0,
            ..Self::all(radius)
        }
    }

    /// Only the left corners.
    pub const fn left(radius: f32) -> Self {
        Self {
            top_right: 0.0,
            bottom_right: 0.0,
            ..Self::all(radius)
        }
    }

    /// Only the right corners.
    pub const fn right(radius: f32) -> Self {
        Self {
            top_left: 0.0,
            bottom_left: 0.0,
            ..Self::all(radius)
        }
    }

    /// Clockwise from the top left.
    pub(crate) const fn list(self) -> [f32; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
    }
}

impl From<f32> for Radii {
    fn from(radius: f32) -> Self {
        Self::all(radius)
    }
}

/// Something that can be filled, outlined or cast a shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A rectangle with rounded corners.
    Rounded(Rect, Radii),
    /// A panel hanging from the top edge of the screen. It widens in a curve
    /// where it meets the edge, and its bottom corners are rounded.
    Notch {
        /// The panel without its curves at the top.
        body: Rect,
        /// How far the curves reach to both sides.
        flare: f32,
        /// Radius of the bottom corners.
        radius: f32,
    },
}

/// The top left corner of a rounded shape. The others are its mirror images.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Corner {
    size: usize,
    cover: Vec<u8>,
}

impl Corner {
    /// A corner of `radius` pixels.
    ///
    /// With `smooth` at 0 it is a quarter circle. Towards 1 the curve starts
    /// earlier and bends more gradually, like the corners of current phones and
    /// windows, while the corner looks equally round.
    pub fn new(radius: f32, smooth: f32) -> Self {
        // A superellipse. The factor keeps the middle of the curve in place.
        let power = 2.0 + 1.2 * smooth;
        let reach = radius * (1.0 - 0.5_f32.sqrt()) / (1.0 - 0.5_f32.powf(1.0 / power));
        let size = (reach - 0.001).ceil().max(0.0) as usize;
        let mut cover = vec![255; size * size];
        for (i, value) in cover.iter_mut().enumerate() {
            let across = reach - (i % size) as f32 - 0.5;
            let down = reach - (i / size) as f32 - 0.5;
            if across > 0.0 && down > 0.0 {
                let outside = distance(across, down, power, reach);
                *value = ((0.5 - outside).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        Self { size, cover }
    }

    /// The most smoothing a corner of `radius` can have when it may not reach
    /// further than `limit`.
    pub fn smooth_within(radius: f32, smooth: f32, limit: f32) -> f32 {
        smooth.min((limit / radius - 1.0) / 0.504).clamp(0.0, 1.0)
    }

    /// Coverage of row `y`, counted from the outside.
    fn row(&self, y: usize) -> &[u8] {
        if y < self.size {
            &self.cover[y * self.size..][..self.size]
        } else {
            &[]
        }
    }
}

/// Roughly how many pixels a point lies outside the superellipse.
fn distance(across: f32, down: f32, power: f32, reach: f32) -> f32 {
    if power == 2.0 {
        return across.hypot(down) - reach;
    }
    let level = (across.powf(power) + down.powf(power)).powf(1.0 / power);
    let slope = across.powf(power - 1.0).hypot(down.powf(power - 1.0));
    (level - reach) / (slope * level.powf(1.0 - power))
}

/// A shape in device pixels.
pub(crate) struct Silhouette {
    pub body: PxRect,
    /// Clockwise from the top left.
    pub corners: [Rc<Corner>; 4],
    /// The curves beside the top edge.
    pub flare: Rc<Corner>,
}

impl Silhouette {
    /// The pixels it can touch.
    pub fn bounds(&self) -> PxRect {
        let flare = self.flare.size as i32;
        PxRect {
            x0: self.body.x0 - flare,
            x1: self.body.x1 + flare,
            ..self.body
        }
    }

    /// Writes the coverage of row `y`, one byte per pixel of
    /// [`bounds`](Self::bounds), and returns the part that is fully covered.
    pub fn row(&self, y: i32, cover: &mut [u8]) -> Range<usize> {
        if y < self.body.y0 || y >= self.body.y1 {
            cover.fill(0);
            return 0..0;
        }
        let flare = self.flare.size;
        let (left, rest) = cover.split_at_mut(flare);
        let (body, right) = rest.split_at_mut(self.body.width());
        left.fill(0);
        right.fill(0);
        // Outside the quarter circle is inside the shape.
        let curve = self.flare.row((y - self.body.y0) as usize);
        for (c, &value) in left.iter_mut().rev().zip(curve) {
            *c = 255 - value;
        }
        for (c, &value) in right.iter_mut().zip(curve) {
            *c = 255 - value;
        }
        body.fill(255);
        let full = self.round(y, body);
        full.start + flare..full.end + flare
    }

    fn round(&self, y: i32, cover: &mut [u8]) -> Range<usize> {
        let from_top = (y - self.body.y0) as usize;
        let from_bottom = (self.body.y1 - 1 - y) as usize;
        let [top_left, top_right, bottom_right, bottom_left] = &self.corners;
        let (mut left, mut right) = (0, 0);
        for row in [top_left.row(from_top), bottom_left.row(from_bottom)] {
            for (c, &value) in cover.iter_mut().zip(row) {
                *c = value.min(*c);
            }
            left = left.max(row.len());
        }
        for row in [top_right.row(from_top), bottom_right.row(from_bottom)] {
            for (c, &value) in cover.iter_mut().rev().zip(row) {
                *c = value.min(*c);
            }
            right = right.max(row.len());
        }
        let end = cover.len().saturating_sub(right);
        left.min(end)..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(radius: f32) -> Rc<Corner> {
        Rc::new(Corner::new(radius, 0.0))
    }

    fn rounded(width: i32, height: i32, radius: f32) -> Silhouette {
        let corners = [0; 4].map(|_| corner(radius));
        Silhouette {
            body: PxRect::new(0, 0, width, height),
            corners,
            flare: corner(0.0),
        }
    }

    fn area(shape: &Silhouette) -> f32 {
        let bounds = shape.bounds();
        let mut row = vec![0; bounds.width()];
        let mut sum = 0.0;
        for y in bounds.y0..bounds.y1 {
            shape.row(y, &mut row);
            sum += row.iter().map(|&c| f32::from(c) / 255.0).sum::<f32>();
        }
        sum
    }

    #[test]
    fn a_corner_covers_a_quarter_of_a_circle() {
        for radius in [3.0_f32, 10.0, 24.5, 60.0] {
            let square = area(&rounded(200, 200, radius));
            let missing = (4.0 - std::f32::consts::PI) * radius * radius;
            assert!(
                (40_000.0 - square - missing).abs() < 2.5,
                "{radius}: {square}"
            );
        }
    }

    #[test]
    fn a_square_corner_covers_everything() {
        assert_eq!(area(&rounded(7, 5, 0.0)), 35.0);
    }

    #[test]
    fn rows_are_symmetric_and_know_what_is_full() {
        let shape = rounded(20, 20, 6.0);
        let mut top = [0; 20];
        let mut bottom = [0; 20];
        assert_eq!(shape.row(1, &mut top), 6..14);
        assert_eq!(shape.row(18, &mut bottom), 6..14);
        assert_eq!(top, bottom);
        assert!(top.iter().eq(top.iter().rev()));
        assert!(top[6..14].iter().all(|&c| c == 255));
        assert_eq!(shape.row(10, &mut top), 0..20);
    }

    #[test]
    fn circles_of_odd_size_have_no_seam() {
        let shape = rounded(7, 7, 3.5);
        let mut middle = [0; 7];
        shape.row(3, &mut middle);
        assert!(middle.iter().all(|&c| c > 240), "{middle:?}");
        assert!((area(&shape) - 38.5).abs() < 0.8);
    }

    #[test]
    fn smooth_corners_look_equally_round() {
        // Where the diagonal meets the curve, as a distance from the corner.
        let diagonal = |smooth: f32| {
            let corner = Corner::new(40.0, smooth);
            (0..corner.size)
                .position(|i| corner.row(i)[i] > 127)
                .unwrap() as i32
        };
        assert!((diagonal(0.0) - diagonal(1.0)).abs() <= 1);
    }

    #[test]
    fn smooth_corners_start_earlier() {
        assert_eq!(Corner::new(40.0, 0.0).size, 40);
        assert_eq!(Corner::new(40.0, 1.0).size, 61);
    }

    #[test]
    fn smoothing_gives_way_when_space_is_short() {
        assert_eq!(Corner::smooth_within(10.0, 1.0, 10.0), 0.0);
        assert_eq!(Corner::smooth_within(10.0, 0.6, 100.0), 0.6);
        let squeezed = Corner::smooth_within(10.0, 1.0, 12.0);
        assert!(Corner::new(10.0, squeezed).size <= 13);
    }

    #[test]
    fn a_notch_widens_at_the_top() {
        let shape = Silhouette {
            body: PxRect::new(10, 0, 30, 20),
            corners: [corner(0.0), corner(0.0), corner(5.0), corner(5.0)],
            flare: corner(6.0),
        };
        assert_eq!(shape.bounds(), PxRect::new(4, 0, 36, 20));
        let mut row = [0; 32];
        assert_eq!(shape.row(0, &mut row), 6..26);
        assert!(row[5] > 200 && row[26] > 200, "touches the body: {row:?}");
        assert!(row[0] > 0 && row[0] < 120, "ends in a point: {row:?}");
        assert!(row.iter().eq(row.iter().rev()));
        shape.row(10, &mut row);
        assert_eq!((row[5], row[6], row[25], row[26]), (0, 255, 255, 0));
    }
}
