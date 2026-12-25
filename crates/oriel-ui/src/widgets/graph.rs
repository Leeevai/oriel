//! Measurements over time.

use crate::Ui;
use oriel_core::settings::Graph;
use oriel_draw::{Color, Paint, Path, Point, Rect};

impl Ui<'_> {
    /// Draws measurements, the newest at the right. `count` is how many fit into
    /// `area`, and `top` is the value at its upper edge.
    pub fn graph(
        &mut self,
        area: Rect,
        values: &[f32],
        count: usize,
        top: f32,
        style: Graph,
        color: Color,
    ) {
        if !self.sees(area) || values.is_empty() || count < 2 {
            return;
        }
        let values = &values[values.len().saturating_sub(count)..];
        // What could not be measured counts as nothing.
        let share = |value: f32| {
            if value > 0.0 {
                (value / top.max(f32::MIN_POSITIVE)).min(1.0)
            } else {
                0.0
            }
        };
        match style {
            Graph::Area | Graph::Line => {
                // Leave room for the thickness of the line.
                let inside = area.inset_xy(0.0, 1.0);
                let step = inside.w / (count - 1) as f32;
                let left = inside.right() - step * (values.len() - 1) as f32;
                let place = |(i, value): (usize, &f32)| {
                    Point::new(
                        left + step * i as f32,
                        inside.bottom() - inside.h * share(*value),
                    )
                };
                let points: Vec<_> = values.iter().enumerate().map(place).collect();
                if style == Graph::Area {
                    let mut path = Path::new();
                    path.smooth_through(&points)
                        .line_to(Point::new(inside.right(), area.bottom()))
                        .line_to(Point::new(left, area.bottom()))
                        .close();
                    let fade = [color.faded(0.42), color.faded(0.04)];
                    self.canvas.fill_path(&path, Paint::vertical(area, &fade));
                }
                let mut path = Path::new();
                path.smooth_through(&points);
                self.canvas.stroke_path(&path, 1.5, color);
            }
            Graph::Bars | Graph::Dots => {
                // As many as can be told apart, each showing the highest value it stands for.
                let pitch = 4.0;
                let shown = ((area.w / pitch) as usize).clamp(1, count);
                let pitch = area.w / shown as f32;
                let missing = count - values.len();
                for bar in 0..shown {
                    let from = (bar * count / shown).saturating_sub(missing);
                    let to = ((bar + 1) * count / shown).saturating_sub(missing);
                    let value = values[from..to].iter().copied().fold(-1.0, f32::max);
                    if value < 0.0 {
                        continue;
                    }
                    let height = (area.h * share(value)).max(1.0);
                    let x = area.x + pitch * bar as f32;
                    let width = pitch - 1.5;
                    if style == Graph::Bars {
                        let place = Rect::new(x, area.bottom() - height, width, height);
                        self.canvas.rounded(place, width / 2.0, color);
                    } else {
                        let rows = (area.h / pitch) as usize;
                        let lit = (share(value) * rows as f32).ceil() as usize;
                        for row in 0..rows {
                            let y = area.bottom() - pitch * (row as f32 + 0.5);
                            let color = if row < lit { color } else { color.faded(0.14) };
                            self.canvas
                                .circle(Point::new(x + width / 2.0, y), width / 2.0, color);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn new_values_come_in_from_the_right() {
        for style in Graph::ALL {
            let mut bench = Bench::new(60, 20);
            let area = Rect::new(0.0, 0.0, 60.0, 20.0);
            let values = [90.0, 80.0, 90.0];
            bench.paint(|ui| ui.graph(area, &values, 60, 100.0, *style, Color::WHITE));
            let seen = |x: usize| (0..20).any(|y| bench.target.row(y)[x] >> 24 > 90);
            assert!((55..59).any(seen), "{style:?}");
            assert!(!(0..40).any(seen), "{style:?}");
        }
    }

    #[test]
    fn few_or_strange_values_are_no_problem() {
        let mut bench = Bench::new(60, 20);
        let area = Rect::new(0.0, 0.0, 60.0, 20.0);
        for style in Graph::ALL {
            for values in [&[][..], &[5.0], &[f32::NAN, -3.0, 1e9]] {
                bench.paint(|ui| ui.graph(area, values, 60, 0.0, *style, Color::WHITE));
            }
        }
    }
}
