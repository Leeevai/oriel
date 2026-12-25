//! Shapes made of lines and curves.

use crate::{Point, PxRect};
use std::f32::consts::TAU;
use zeno::{Command, Mask, PathBuilder as _, Style, Transform, Vector};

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

    /// Writes how much of every pixel is covered to `mask`, for the pixels the
    /// path shares with `clip`, and returns which pixels those are.
    pub(crate) fn cover(
        &self,
        style: Style,
        mapping: Transform,
        clip: PxRect,
        mask: &mut Vec<u8>,
    ) -> PxRect {
        let bounds = zeno::bounds(&self.commands, style, Some(mapping));
        let least = bounds.min.x.min(bounds.min.y);
        let most = bounds.max.x.max(bounds.max.y);
        if least < -FAR || most > FAR {
            let near = self.near(mapping);
            return near.cover_near(style, mapping, clip, mask);
        }
        self.cover_near(style, mapping, clip, mask)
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

    fn cover_near(
        &self,
        style: Style,
        mapping: Transform,
        clip: PxRect,
        mask: &mut Vec<u8>,
    ) -> PxRect {
        let bounds = zeno::bounds(&self.commands, style, Some(mapping));
        let (min, max) = (bounds.min.floor(), bounds.max.ceil());
        let area = PxRect::new(min.x as i32, min.y as i32, max.x as i32, max.y as i32);
        let area = area.intersect(clip);
        mask.clear();
        mask.resize(area.width() * area.height(), 0);
        if !area.is_empty() {
            Mask::new(&self.commands)
                .style(style)
                .transform(Some(mapping))
                .offset((-area.x0 as f32, -area.y0 as f32))
                .size(area.width() as u32, area.height() as u32)
                .render_into(mask, None);
        }
        area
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

    /// Covered area in pixels.
    fn area(path: &Path, style: Style, clip: PxRect) -> (PxRect, f32) {
        let mut mask = vec![9; 3];
        let place = path.cover(style, Transform::IDENTITY, clip, &mut mask);
        assert_eq!(mask.len(), place.width() * place.height());
        (place, mask.iter().map(|&c| f32::from(c) / 255.0).sum())
    }

    const PAGE: PxRect = PxRect::new(0, 0, 100, 100);

    #[test]
    fn impossible_points_are_harmless() {
        for far in [f32::NAN, f32::INFINITY, -1e30] {
            let mut path = Path::new();
            path.smooth_through(&[Point::new(0.0, 5.0), Point::new(9.0, far)])
                .line_to(Point::new(far, far))
                .close();
            area(&path, Style::default(), PAGE);
            area(&path, Style::Stroke(zeno::Stroke::new(2.0)), PAGE);
        }
    }

    #[test]
    fn what_is_near_is_drawn_whatever_is_far() {
        let mut path = Path::new();
        path.move_to(Point::new(10.0, -9e4))
            .line_to(Point::new(30.0, -9e4))
            .line_to(Point::new(30.0, 9e4))
            .line_to(Point::new(10.0, 9e4))
            .close();
        let (_, covered) = area(&path, Style::default(), PAGE);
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
        let (place, covered) = area(&triangle(), Style::default(), PAGE);
        assert_eq!(place, PxRect::new(10, 10, 50, 50));
        assert!((covered - 800.0).abs() < 4.0, "{covered}");
    }

    #[test]
    fn only_covers_what_the_clip_shows() {
        let clip = PxRect::new(0, 0, 20, 20);
        let (place, covered) = area(&triangle(), Style::default(), clip);
        assert_eq!(place, PxRect::new(10, 10, 20, 20));
        assert!((covered - 100.0).abs() < 1.0, "{covered}");
        let elsewhere = PxRect::new(60, 60, 90, 90);
        assert!(area(&triangle(), Style::default(), elsewhere).0.is_empty());
        assert!(area(&Path::new(), Style::default(), PAGE).0.is_empty());
    }

    #[test]
    fn a_full_arc_is_a_circle() {
        let mut path = Path::new();
        path.arc(Point::new(50.0, 50.0), 30.0, 0.0, 1.0);
        let (_, covered) = area(&path, Style::default(), PAGE);
        // Curves become short lines, which cost up to a tenth of a pixel in radius.
        assert!((covered - 2827.4).abs() < 18.0, "{covered}");
    }

    #[test]
    fn arcs_start_at_the_top_and_run_clockwise() {
        let mut path = Path::new();
        path.move_to(Point::new(50.0, 50.0))
            .arc(Point::new(50.0, 50.0), 30.0, 0.0, 0.25)
            .close();
        let (place, covered) = area(&path, Style::default(), PAGE);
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
