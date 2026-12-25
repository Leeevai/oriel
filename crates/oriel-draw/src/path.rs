//! Shapes made of lines and curves.

use crate::{Point, PxRect};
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
}
