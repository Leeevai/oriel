//! Shapes made of lines and curves.

use crate::{Point, PxRect};
use std::f32::consts::TAU;
use zeno::{Command, Mask, PathBuilder as _, Transform, Vector};

/// Lines and curves in logical units.
#[derive(Clone, Debug, Default)]
pub struct Path {
    commands: Vec<Command>,
}

/// As far away as points may be, in pixels. No window is that large. The
/// rasterizer adds up three distances times 65,536 and has 32 bits for that.
const FAR: f32 = 5_000.0;

fn vector(point: Point) -> Vector {
    let safe = |value: f32| {
        if value.is_nan() {
            0.0
        } else {
            value.clamp(-1e5, 1e5)
        }
    };
    Vector::new(safe(point.x), safe(point.y))
}

impl Path {
    /// An empty path.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new part at `point`.
    pub fn move_to(&mut self, point: Point) -> &mut Self {
        self.commands.move_to(vector(point));
        self
    }

    /// Draws a straight line.
    pub fn line_to(&mut self, point: Point) -> &mut Self {
        self.commands.line_to(vector(point));
        self
    }

    /// Draws a curve that is pulled towards two points on its way.
    pub fn curve_to(&mut self, first: Point, second: Point, point: Point) -> &mut Self {
        self.commands
            .curve_to(vector(first), vector(second), vector(point));
        self
    }

    /// Goes back to where this part started.
    pub fn close(&mut self) -> &mut Self {
        self.commands.close();
        self
    }

    /// Follows a circle. Angles are in turns, clockwise from the top, so half
    /// a ring starts at 0 and has a `sweep` of 0.5.
    pub fn arc(&mut self, center: Point, radius: f32, start: f32, sweep: f32) -> &mut Self {
        let at = |turns: f32, radius: f32| {
            let (sin, cos) = (turns * TAU).sin_cos();
            Point::new(center.x + sin * radius, center.y - cos * radius)
        };
        // One curve is close enough to a circle for a quarter turn.
        let parts = (sweep.abs() * 4.0).ceil().max(1.0);
        let step = sweep / parts;
        // The control points lie on the tangents, this far from the ends.
        let pull = radius * 4.0 / 3.0 * (step * TAU / 4.0).tan();
        let pulled = |turns: f32, pull: f32| {
            let (sin, cos) = (turns * TAU).sin_cos();
            let point = at(turns, radius);
            Point::new(point.x + cos * pull, point.y + sin * pull)
        };
        let first = at(start, radius);
        if self.commands.is_empty() {
            self.move_to(first)
        } else {
            self.line_to(first)
        };
        for part in 0..parts as u32 {
            let from = start + step * part as f32;
            let to = from + step;
            self.curve_to(pulled(from, pull), pulled(to, -pull), at(to, radius));
        }
        self
    }

    /// Draws a smooth curve through `points`, from left to right. Between two
    /// points it never goes above or below them, so a graph does not show
    /// values that were not there.
    pub fn smooth_through(&mut self, points: &[Point]) -> &mut Self {
        let Some(&first) = points.first() else {
            return self;
        };
        if self.commands.is_empty() {
            self.move_to(first)
        } else {
            self.line_to(first)
        };
        let slope = |a: Point, b: Point| (b.y - a.y) / (b.x - a.x).max(f32::EPSILON);
        // The direction at each point: flat at peaks, the mean slope elsewhere.
        let tangent = |i: usize| {
            let before = (i > 0).then(|| slope(points[i - 1], points[i]));
            let after = points.get(i + 1).map(|&next| slope(points[i], next));
            match (before, after) {
                (Some(a), Some(b)) if a * b > 0.0 => 2.0 * a * b / (a + b),
                (Some(_), Some(_)) => 0.0,
                (Some(only), None) | (None, Some(only)) => only,
                (None, None) => 0.0,
            }
        };
        let mut leaving = tangent(0);
        for (i, pair) in points.windows(2).enumerate() {
            let (from, to) = (pair[0], pair[1]);
            let third = (to.x - from.x) / 3.0;
            let arriving = tangent(i + 1);
            self.curve_to(
                Point::new(from.x + third, from.y + leaving * third),
                Point::new(to.x - third, to.y - arriving * third),
                to,
            );
            leaving = arriving;
        }
        self
    }

    /// Writes how much of every pixel is inside the path to `mask`, for the pixels it
    /// shares with `clip`, and returns which pixels those are.
    pub(crate) fn cover(&self, mapping: Transform, clip: PxRect, mask: &mut Vec<u8>) -> PxRect {
        let (min, max) = self.reach(mapping);
        if min.x.min(min.y) < -FAR || max.x.max(max.y) > FAR {
            let near = self.near(mapping);
            return near.cover_near(mapping, clip, mask);
        }
        self.cover_near(mapping, clip, mask)
    }

    /// The corners of an area in pixels that has all of the path in it.
    fn reach(&self, mapping: Transform) -> (Vector, Vector) {
        let mut min = Vector::new(f32::MAX, f32::MAX);
        let mut max = Vector::new(f32::MIN, f32::MIN);
        // A curve stays between its ends and the points that pull it. A smaller area may
        // do, but to find it takes as long as to draw.
        let mut see = |points: &[Vector]| {
            for &point in points {
                let point = mapping.transform_point(point);
                min = Vector::new(min.x.min(point.x), min.y.min(point.y));
                max = Vector::new(max.x.max(point.x), max.y.max(point.y));
            }
        };
        for command in &self.commands {
            match *command {
                Command::MoveTo(to) | Command::LineTo(to) => see(&[to]),
                Command::QuadTo(one, to) => see(&[one, to]),
                Command::CurveTo(one, two, to) => see(&[one, two, to]),
                Command::Close => {}
            }
        }
        if min.x > max.x {
            return (Vector::ZERO, Vector::ZERO);
        }
        (min, max)
    }

    /// The same path with all points close enough to be counted.
    fn near(&self, mapping: Transform) -> Self {
        let x = |x: f32| {
            x.clamp(
                (-FAR - mapping.x) / mapping.xx,
                (FAR - mapping.x) / mapping.xx,
            )
        };
        let y = |y: f32| {
            y.clamp(
                (-FAR - mapping.y) / mapping.yy,
                (FAR - mapping.y) / mapping.yy,
            )
        };
        let near = |point: Vector| Vector::new(x(point.x), y(point.y));
        let commands = self.commands.iter().map(|command| match *command {
            Command::MoveTo(to) => Command::MoveTo(near(to)),
            Command::LineTo(to) => Command::LineTo(near(to)),
            Command::QuadTo(one, to) => Command::QuadTo(near(one), near(to)),
            Command::CurveTo(one, two, to) => Command::CurveTo(near(one), near(two), near(to)),
            Command::Close => Command::Close,
        });
        Self {
            commands: commands.collect(),
        }
    }

    fn cover_near(&self, mapping: Transform, clip: PxRect, mask: &mut Vec<u8>) -> PxRect {
        let (min, max) = self.reach(mapping);
        let area = pixels(min, max, 0.0).intersect(clip);
        mask.clear();
        mask.resize(area.width() * area.height(), 0);
        if !area.is_empty() {
            Mask::new(&self.commands)
                .transform(Some(mapping))
                .offset((-area.x0 as f32, -area.y0 as f32))
                .size(area.width() as u32, area.height() as u32)
                .render_into(mask, None);
        }
        area
    }

    /// The same as [`cover`](Self::cover) for what a round pen draws that follows the
    /// path. It is `width` pixels wide.
    pub(crate) fn trace(
        &self,
        width: f32,
        mapping: Transform,
        clip: PxRect,
        mask: &mut Vec<u8>,
    ) -> PxRect {
        let (min, max) = self.reach(mapping);
        let area = pixels(min, max, width / 2.0 + 1.0).intersect(clip);
        mask.clear();
        mask.resize(area.width() * area.height(), 0);
        if area.is_empty() || self.commands.is_empty() {
            return area;
        }
        let mut pen = Pen { width, area, mask };
        let (mut start, mut at) = (Vector::ZERO, Vector::ZERO);
        for command in &self.commands {
            match *command {
                Command::MoveTo(to) => {
                    at = mapping.transform_point(to);
                    start = at;
                }
                Command::LineTo(to) => {
                    let to = mapping.transform_point(to);
                    pen.line(at, to);
                    at = to;
                }
                Command::QuadTo(one, to) => {
                    let [one, to] = [one, to].map(|point| mapping.transform_point(point));
                    let pulled = |end: Vector| end + (one - end) * (2.0 / 3.0);
                    pen.curve([at, pulled(at), pulled(to), to]);
                    at = to;
                }
                Command::CurveTo(one, two, to) => {
                    let [one, two, to] = [one, two, to].map(|point| mapping.transform_point(point));
                    pen.curve([at, one, two, to]);
                    at = to;
                }
                Command::Close => {
                    pen.line(at, start);
                    at = start;
                }
            }
        }
        area
    }
}

/// The pixels between two corners, and those that are `around` further out.
fn pixels(min: Vector, max: Vector, around: f32) -> PxRect {
    let around = Vector::new(around, around);
    let (min, max) = ((min - around).floor(), (max + around).ceil());
    PxRect::new(min.x as i32, min.y as i32, max.x as i32, max.y as i32)
}

/// A round pen. What it covers of a pixel follows from how far away its line is, so
/// lines that meet need nothing between them.
struct Pen<'a> {
    width: f32,
    area: PxRect,
    mask: &'a mut [u8],
}

impl Pen<'_> {
    /// Draws a curve as lines that are nowhere further from it than can be seen.
    fn curve(&mut self, [from, one, two, to]: [Vector; 4]) {
        const CLOSE: f32 = 0.1;
        let bent = |a: Vector, b: Vector, c: Vector| (a - b * 2.0 + c).length();
        let bent = bent(from, one, two).max(bent(one, two, to));
        let parts = (bent * 0.75 / CLOSE).sqrt().ceil().clamp(1.0, 200.0);
        let mut at = from;
        for part in 1..=parts as u32 {
            let t = part as f32 / parts;
            let left = 1.0 - t;
            let ends = from * (left * left * left) + to * (t * t * t);
            let next = ends + one * (3.0 * left * left * t) + two * (3.0 * left * t * t);
            self.line(at, next);
            at = next;
        }
    }

    fn line(&mut self, from: Vector, to: Vector) {
        let reach = self.width / 2.0 + 0.5;
        let min = Vector::new(from.x.min(to.x), from.y.min(to.y));
        let max = Vector::new(from.x.max(to.x), from.y.max(to.y));
        let near = pixels(min, max, reach).intersect(self.area);
        if near.is_empty() {
            return;
        }
        let way = to - from;
        let length = way.length();
        let along = way * (1.0 / (length * length).max(1e-12));
        // Where a steep line is in a row, only the pixels beside it matter. The round ends
        // are no further from it.
        let steep = way.y.abs() > 0.01 * length;
        let aside = reach * length / way.y.abs();
        // A thin line covers no pixel completely.
        let (most, columns) = (self.width.min(1.0), self.area.width());
        for y in near.y0..near.y1 {
            let down = y as f32 + 0.5 - from.y;
            let (mut start, mut end) = (near.x0, near.x1);
            if steep {
                let middle = from.x + down * way.x / way.y;
                start = start.max((middle - aside).floor() as i32);
                end = end.min((middle + aside).ceil() as i32);
            }
            if start >= end {
                continue;
            }
            let row = (y - self.area.y0) as usize * columns;
            let column = |x: i32| row + (x - self.area.x0) as usize;
            let covers = &mut self.mask[column(start)..column(end)];
            for (x, covered) in (start..end).zip(covers) {
                let across = x as f32 + 0.5 - from.x;
                let part = (across * along.x + down * along.y).clamp(0.0, 1.0);
                let (x, y) = (across - way.x * part, down - way.y * part);
                let share = (reach - (x * x + y * y).sqrt()).clamp(0.0, most);
                *covered = (*covered).max((share * 255.0 + 0.5) as u8);
            }
        }
    }
}

/// The coverage of a small drawing, kept to be drawn again.
pub(crate) struct Stencil {
    pub left: i32,
    pub top: i32,
    width: usize,
    cover: Vec<u8>,
}

impl Stencil {
    /// Fills an outline in the notation of SVG paths.
    pub fn svg(outline: &str, scale: f32) -> Self {
        let mapping = Transform::scale(scale, scale);
        let (cover, place) = Mask::new(outline).transform(Some(mapping)).render();
        Self {
            left: place.left,
            top: place.top,
            width: place.width as usize,
            cover,
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.cover.chunks_exact(self.width.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAME: Transform = Transform::IDENTITY;

    fn sum(mask: &[u8]) -> f32 {
        mask.iter().map(|&c| f32::from(c) / 255.0).sum()
    }

    /// Covered area in pixels.
    fn area(path: &Path, clip: PxRect) -> (PxRect, f32) {
        let mut mask = vec![9; 3];
        let place = path.cover(SAME, clip, &mut mask);
        assert_eq!(mask.len(), place.width() * place.height());
        (place, sum(&mask))
    }

    /// The same for a line of some width.
    fn drawn(path: &Path, width: f32, clip: PxRect) -> (PxRect, Vec<u8>) {
        let mut mask = vec![9; 3];
        let place = path.trace(width, SAME, clip, &mut mask);
        assert_eq!(mask.len(), place.width() * place.height());
        (place, mask)
    }

    const PAGE: PxRect = PxRect::new(0, 0, 100, 100);

    fn swing() -> Path {
        let mut path = Path::new();
        path.move_to(Point::new(20.0, 70.0))
            .curve_to(
                Point::new(25.0, 5.0),
                Point::new(60.0, 95.0),
                Point::new(70.0, 30.0),
            )
            .line_to(Point::new(40.0, 32.0));
        path
    }

    #[test]
    fn nothing_is_cut_off() {
        let path = swing();
        let mut all = vec![0; 100 * 100];
        Mask::new(&path.commands)
            .size(100, 100)
            .render_into(&mut all, None);
        assert_eq!(area(&path, PAGE).1, sum(&all));
        assert_eq!(area(&Path::new(), PAGE).0, PxRect::default());
    }

    #[test]
    fn a_line_covers_its_length_and_its_round_ends() {
        for (x, y) in [(70.0, 20.0), (20.0, 65.0), (63.0, 58.5), (20.0, 20.0)] {
            for width in [0.6, 1.5, 4.0, 9.0] {
                let (from, to) = (Point::new(20.0, 20.0), Point::new(x, y));
                let mut path = Path::new();
                path.move_to(from).line_to(to);
                let wanted = from.distance(to) * width + width * width * 0.785;
                let covered = sum(&drawn(&path, width, PAGE).1);
                let off = (covered - wanted).abs();
                assert!(off < 0.6 + wanted * 0.03, "{covered} for {wanted}");
            }
        }
    }

    #[test]
    fn a_ring_is_as_long_as_its_circle() {
        let mut path = Path::new();
        path.arc(Point::new(50.0, 50.0), 30.0, 0.0, 1.0);
        let (place, mask) = drawn(&path, 5.0, PAGE);
        let wanted = std::f32::consts::TAU * 30.0 * 5.0;
        assert!((sum(&mask) - wanted).abs() < wanted * 0.01);
        let middle =
            |x: i32| mask[(50 - place.y0) as usize * place.width() + (x - place.x0) as usize];
        assert_eq!((middle(20), middle(50), middle(79)), (255, 0, 255));
    }

    #[test]
    fn a_part_of_a_line_looks_like_it_does_in_the_whole() {
        let path = swing();
        let (place, whole) = drawn(&path, 3.0, PAGE);
        for clip in [
            PxRect::new(0, 0, 50, 100),
            PxRect::new(33, 41, 64, 47),
            PxRect::new(69, 0, 70, 100),
        ] {
            let (part, mask) = drawn(&path, 3.0, clip);
            assert_eq!(part, place.intersect(clip));
            for (row, y) in mask.chunks_exact(part.width()).zip(part.y0..) {
                let start = (y - place.y0) as usize * place.width() + (part.x0 - place.x0) as usize;
                assert_eq!(row, &whole[start..start + part.width()], "row {y}");
            }
        }
    }

    #[test]
    fn a_closed_line_goes_back_to_its_start() {
        let (_, mask) = drawn(&triangle(), 2.0, PAGE);
        let wanted = 2.0 * (40.0 + 40.0 + 40.0 * 2.0_f32.sqrt());
        // The lines share a few pixels where they meet.
        assert!((sum(&mask) - wanted).abs() < 8.0, "{} {wanted}", sum(&mask));
    }

    #[test]
    fn impossible_points_are_harmless() {
        for far in [f32::NAN, f32::INFINITY, -1e30] {
            let mut path = Path::new();
            path.smooth_through(&[Point::new(0.0, 5.0), Point::new(9.0, far)])
                .line_to(Point::new(far, far))
                .close();
            area(&path, PAGE);
            drawn(&path, 2.0, PAGE);
        }
        assert!(drawn(&Path::new(), 2.0, PAGE).1.iter().all(|&c| c == 0));
    }

    #[test]
    fn what_is_near_is_drawn_whatever_is_far() {
        let mut path = Path::new();
        path.move_to(Point::new(10.0, -9e4))
            .line_to(Point::new(30.0, -9e4))
            .line_to(Point::new(30.0, 9e4))
            .line_to(Point::new(10.0, 9e4))
            .close();
        let (_, covered) = area(&path, PAGE);
        assert!((covered - 2000.0).abs() < 1.0, "{covered}");
    }

    fn triangle() -> Path {
        let mut path = Path::new();
        path.move_to(Point::new(10.0, 10.0))
            .line_to(Point::new(50.0, 10.0))
            .line_to(Point::new(10.0, 50.0))
            .close();
        path
    }

    #[test]
    fn fills_the_inside() {
        let (place, covered) = area(&triangle(), PAGE);
        assert_eq!(place, PxRect::new(10, 10, 50, 50));
        assert!((covered - 800.0).abs() < 4.0, "{covered}");
    }

    #[test]
    fn only_covers_what_the_clip_shows() {
        let clip = PxRect::new(0, 0, 20, 20);
        let (place, covered) = area(&triangle(), clip);
        assert_eq!(place, PxRect::new(10, 10, 20, 20));
        assert!((covered - 100.0).abs() < 1.0, "{covered}");
        let elsewhere = PxRect::new(60, 60, 90, 90);
        assert!(area(&triangle(), elsewhere).0.is_empty());
        assert!(area(&Path::new(), PAGE).0.is_empty());
    }

    #[test]
    fn a_full_arc_is_a_circle() {
        let mut path = Path::new();
        path.arc(Point::new(50.0, 50.0), 30.0, 0.0, 1.0);
        let (_, covered) = area(&path, PAGE);
        // Curves become short lines, which cost up to a tenth of a pixel in radius.
        assert!((covered - 2827.4).abs() < 18.0, "{covered}");
    }

    #[test]
    fn arcs_start_at_the_top_and_run_clockwise() {
        let mut path = Path::new();
        path.move_to(Point::new(50.0, 50.0))
            .arc(Point::new(50.0, 50.0), 30.0, 0.0, 0.25)
            .close();
        let (place, covered) = area(&path, PAGE);
        assert_eq!(place, PxRect::new(50, 20, 80, 50));
        assert!((covered - 706.9).abs() < 4.0, "{covered}");
    }

    #[test]
    fn smooth_curves_stay_between_their_points() {
        let heights = [90.0, 90.0, 10.0, 10.0, 60.0, 90.0];
        let points: Vec<_> = heights
            .iter()
            .enumerate()
            .map(|(i, &y)| Point::new(i as f32 * 20.0, y))
            .collect();
        let mut path = Path::new();
        path.smooth_through(&points);
        assert_eq!(path.commands.len(), points.len());
        for (command, pair) in path.commands[1..].iter().zip(points.windows(2)) {
            let Command::CurveTo(first, second, end) = command else {
                panic!("{command:?}")
            };
            let (low, high) = (pair[0].y.min(pair[1].y), pair[0].y.max(pair[1].y));
            assert_eq!((end.x, end.y), (pair[1].x, pair[1].y));
            for y in [first.y, second.y] {
                assert!(
                    (low - 0.01..=high + 0.01).contains(&y),
                    "{y} between {low} and {high}"
                );
            }
        }
    }

    #[test]
    fn smooth_curves_need_no_points() {
        assert!(Path::new().smooth_through(&[]).commands.is_empty());
        assert_eq!(
            Path::new()
                .smooth_through(&[Point::new(1.0, 2.0)])
                .commands
                .len(),
            1
        );
    }
}
