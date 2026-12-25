//! Points, sizes and rectangles in logical units.

/// A position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Distance from the left.
    pub x: f32,
    /// Distance from the top.
    pub y: f32,
}

impl Point {
    /// A position from its coordinates.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// How far it is to `other`.
    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// A width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Size {
    /// A size from its width and height.
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// A rectangle, measured from its top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// A rectangle from its corner and size.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle some share of the way to `other`.
    pub fn mix(self, other: Self, share: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * share;
        Self::new(
            mix(self.x, other.x),
            mix(self.y, other.y),
            mix(self.w, other.w),
            mix(self.h, other.h),
        )
    }

    /// The right edge.
    pub const fn right(self) -> f32 {
        self.x + self.w
    }

    /// The bottom edge.
    pub const fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// The middle.
    pub const fn center(self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The width and height.
    pub const fn size(self) -> Size {
        Size::new(self.w, self.h)
    }

    /// Whether nothing fits in it.
    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    /// Whether `point` is inside. The right and bottom edges are outside.
    pub fn contains(self, point: Point) -> bool {
        (self.x..self.right()).contains(&point.x) && (self.y..self.bottom()).contains(&point.y)
    }

    /// Whether the whole of `other` is inside.
    pub fn encloses(self, other: Self) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    /// The part shared with `other`, empty if they do not touch.
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let w = self.right().min(other.right()) - x;
        let h = self.bottom().min(other.bottom()) - y;
        Self::new(x, y, w.max(0.0), h.max(0.0))
    }

    /// The smallest rectangle around both. Empty rectangles do not count.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    /// The same rectangle moved by `dx` and `dy`.
    pub fn shifted(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// Every edge moved inwards by `by`, or outwards when it is negative.
    pub fn inset(self, by: f32) -> Self {
        self.inset_xy(by, by)
    }

    /// The left and right edges moved in by `dx`, top and bottom by `dy`.
    pub fn inset_xy(self, dx: f32, dy: f32) -> Self {
        let w = (self.w - 2.0 * dx).max(0.0);
        let h = (self.h - 2.0 * dy).max(0.0);
        Self::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }

    /// A rectangle of the given size in the middle of this one.
    pub fn centered(self, w: f32, h: f32) -> Self {
        Self::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }

    /// The rectangle part of the way from this one to `other`.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * t;
        Self::new(
            mix(self.x, other.x),
            mix(self.y, other.y),
            mix(self.w, other.w),
            mix(self.h, other.h),
        )
    }

    /// Takes a strip of width `w` off the left side and returns it.
    pub fn cut_left(&mut self, w: f32) -> Self {
        let w = w.clamp(0.0, self.w.max(0.0));
        let strip = Self { w, ..*self };
        self.x += w;
        self.w -= w;
        strip
    }

    /// Takes a strip of width `w` off the right side and returns it.
    pub fn cut_right(&mut self, w: f32) -> Self {
        let w = w.clamp(0.0, self.w.max(0.0));
        self.w -= w;
        Self {
            x: self.right(),
            w,
            ..*self
        }
    }

    /// Takes a strip of height `h` off the top and returns it.
    pub fn cut_top(&mut self, h: f32) -> Self {
        let h = h.clamp(0.0, self.h.max(0.0));
        let strip = Self { h, ..*self };
        self.y += h;
        self.h -= h;
        strip
    }

    /// Takes a strip of height `h` off the bottom and returns it.
    pub fn cut_bottom(&mut self, h: f32) -> Self {
        let h = h.clamp(0.0, self.h.max(0.0));
        self.h -= h;
        Self {
            y: self.bottom(),
            h,
            ..*self
        }
    }

    /// `count` columns of equal width with `gap` between them.
    pub fn columns(self, count: usize, gap: f32) -> impl Iterator<Item = Self> {
        let w = ((self.w - gap * (count.max(1) - 1) as f32) / count.max(1) as f32).max(0.0);
        (0..count).map(move |i| Self {
            x: self.x + i as f32 * (w + gap),
            w,
            ..self
        })
    }

    /// `count` rows of equal height with `gap` between them.
    pub fn rows(self, count: usize, gap: f32) -> impl Iterator<Item = Self> {
        let h = ((self.h - gap * (count.max(1) - 1) as f32) / count.max(1) as f32).max(0.0);
        (0..count).map(move |i| Self {
            y: self.y + i as f32 * (h + gap),
            h,
            ..self
        })
    }
}

/// A rectangle of whole device pixels. The right and bottom edges are outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PxRect {
    /// First column.
    pub x0: i32,
    /// First row.
    pub y0: i32,
    /// One past the last column.
    pub x1: i32,
    /// One past the last row.
    pub y1: i32,
}

impl PxRect {
    /// A rectangle from its edges.
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// Number of columns.
    pub const fn width(self) -> usize {
        if self.x1 > self.x0 {
            (self.x1 - self.x0) as usize
        } else {
            0
        }
    }

    /// Number of rows.
    pub const fn height(self) -> usize {
        if self.y1 > self.y0 {
            (self.y1 - self.y0) as usize
        } else {
            0
        }
    }

    /// Whether it holds no pixels.
    pub const fn is_empty(self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    /// The pixels shared with `other`, empty if there are none.
    pub fn intersect(self, other: Self) -> Self {
        let shared = Self {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        };
        if shared.is_empty() {
            Self::default()
        } else {
            shared
        }
    }

    /// The smallest rectangle around both. Empty rectangles do not count.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    /// Every edge moved outwards by `by` pixels.
    pub const fn grown(self, by: i32) -> Self {
        Self::new(self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by)
    }

    /// The same rectangle moved by `dx` and `dy` pixels.
    pub const fn shifted(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x0 + dx, self.y0 + dy, self.x1 + dx, self.y1 + dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_encloses_what_does_not_stick_out() {
        let outer = Rect::new(10.0, 10.0, 40.0, 20.0);
        assert!(outer.encloses(outer));
        assert!(outer.encloses(Rect::new(20.0, 15.0, 10.0, 10.0)));
        assert!(!outer.encloses(Rect::new(45.0, 15.0, 10.0, 10.0)));
        assert!(!outer.encloses(Rect::new(0.0, 0.0, 100.0, 100.0)));
    }

    const BOX: Rect = Rect::new(10.0, 20.0, 30.0, 40.0);

    #[test]
    fn edges_and_middle() {
        assert_eq!((BOX.right(), BOX.bottom()), (40.0, 60.0));
        assert_eq!(BOX.center(), Point::new(25.0, 40.0));
        assert_eq!(Point::new(0.0, 0.0).distance(Point::new(3.0, 4.0)), 5.0);
    }

    #[test]
    fn right_and_bottom_edges_are_outside() {
        assert!(BOX.contains(Point::new(10.0, 20.0)));
        assert!(!BOX.contains(Point::new(40.0, 30.0)));
        assert!(!BOX.contains(Point::new(20.0, 60.0)));
    }

    #[test]
    fn intersects_and_unites() {
        let other = Rect::new(30.0, 0.0, 100.0, 30.0);
        assert_eq!(BOX.intersect(other), Rect::new(30.0, 20.0, 10.0, 10.0));
        assert_eq!(BOX.union(other), Rect::new(10.0, 0.0, 120.0, 60.0));
        assert!(BOX.intersect(Rect::new(500.0, 0.0, 9.0, 9.0)).is_empty());
        assert_eq!(BOX.union(Rect::default()), BOX);
    }

    #[test]
    fn insets_stop_at_nothing() {
        assert_eq!(BOX.inset(5.0), Rect::new(15.0, 25.0, 20.0, 30.0));
        assert_eq!(BOX.inset(-1.0), Rect::new(9.0, 19.0, 32.0, 42.0));
        assert_eq!(BOX.inset(100.0), Rect::new(25.0, 40.0, 0.0, 0.0));
    }

    #[test]
    fn centers_and_interpolates() {
        assert_eq!(BOX.centered(10.0, 10.0), Rect::new(20.0, 35.0, 10.0, 10.0));
        assert_eq!(BOX.lerp(BOX.shifted(10.0, 0.0), 0.5), BOX.shifted(5.0, 0.0));
    }

    #[test]
    fn cuts_strips_from_every_side() {
        let mut rest = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(rest.cut_left(10.0), Rect::new(0.0, 0.0, 10.0, 50.0));
        assert_eq!(rest.cut_right(20.0), Rect::new(80.0, 0.0, 20.0, 50.0));
        assert_eq!(rest.cut_top(5.0), Rect::new(10.0, 0.0, 70.0, 5.0));
        assert_eq!(rest.cut_bottom(15.0), Rect::new(10.0, 35.0, 70.0, 15.0));
        assert_eq!(rest, Rect::new(10.0, 5.0, 70.0, 30.0));
    }

    #[test]
    fn cuts_no_more_than_there_is() {
        let mut rest = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(rest.cut_left(50.0).w, 10.0);
        assert!(rest.is_empty());
        assert_eq!(rest.cut_right(5.0).w, 0.0);
    }

    #[test]
    fn splits_into_columns_and_rows() {
        let columns: Vec<_> = Rect::new(0.0, 0.0, 100.0, 10.0).columns(3, 5.0).collect();
        assert_eq!(
            columns.iter().map(|c| c.x).collect::<Vec<_>>(),
            [0.0, 35.0, 70.0]
        );
        assert!(columns.iter().all(|c| c.w == 30.0));
        let rows: Vec<_> = Rect::new(0.0, 0.0, 10.0, 21.0).rows(2, 1.0).collect();
        assert_eq!(
            rows,
            [
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Rect::new(0.0, 11.0, 10.0, 10.0)
            ]
        );
        assert_eq!(BOX.columns(0, 1.0).count(), 0);
    }

    #[test]
    fn pixel_rectangles() {
        let a = PxRect::new(0, 0, 10, 10);
        let b = PxRect::new(5, -5, 20, 5);
        assert_eq!(a.intersect(b), PxRect::new(5, 0, 10, 5));
        assert_eq!(a.union(b), PxRect::new(0, -5, 20, 10));
        assert_eq!(a.intersect(PxRect::new(10, 0, 12, 4)), PxRect::default());
        assert_eq!(a.union(PxRect::default()), a);
        assert_eq!(a.grown(2), PxRect::new(-2, -2, 12, 12));
        assert_eq!(a.shifted(3, -1), PxRect::new(3, -1, 13, 9));
        assert_eq!((b.width(), b.height()), (15, 10));
        assert_eq!(PxRect::new(5, 0, 0, 3).width(), 0);
    }
}
