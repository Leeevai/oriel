//! Shapes made of lines and curves.

use crate::{Point, PxRect};
use std::f32::consts::TAU;
use zeno::{Command, Mask, PathBuilder as _, Style, Transform, Vector};

/// Lines and curves in logical units.
#[derive(Clone, Debug, Default)]
pub struct Path {
    commands: Vec<Command>,
}

fn vector(point: Point) -> Vector {
    Vector::new(point.x, point.y)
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
        assert!((covered - 2827.4).abs() < 8.0, "{covered}");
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
}
