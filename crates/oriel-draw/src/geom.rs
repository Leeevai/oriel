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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
