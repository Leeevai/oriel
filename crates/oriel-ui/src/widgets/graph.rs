//! Measurements over time.

use crate::{Ui, motion::next_frame};
use oriel_core::settings::Graph;
use oriel_draw::{Color, Edges, Paint, Path, Point, Rect};

/// How long a graph takes to make room for a new value, in seconds.
const STEP: f32 = 0.4;
/// The room for the dot at the end of a curve.
const DOT: f32 = 2.5;
/// The distance from one bar to the next.
const PITCH: f32 = 4.0;

/// Measurements over time, for [`Ui::graph`].
#[derive(Clone, Copy, Debug)]
pub struct Series<'a> {
    /// The newest is the last.
    pub values: &'a [f32],
    /// How many there can be.
    pub count: usize,
    /// The value at the upper edge.
    pub top: f32,
    /// When the newest came.
    pub since: f64,
    pub style: Graph,
    pub color: Color,
}

impl Series<'_> {
    /// How high a value is. What could not be measured counts as nothing.
    fn share(&self, value: f32) -> f32 {
        if value > 0.0 {
            (value / self.top.max(f32::MIN_POSITIVE)).min(1.0)
        } else {
            0.0
        }
    }

    /// How far something moves when there is a new value.
    fn way(&self, area: Rect) -> f32 {
        if matches!(self.style, Graph::Bars | Graph::Dots) {
            return PITCH;
        }
        let [.., before, last] = self.values else {
            return PITCH;
        };
        let up = (self.share(*last) - self.share(*before)).abs() * area.h;
        up.max(area.w / (self.count - 2) as f32)
    }
}

impl Ui<'_> {
    /// Draws measurements, the newest at the right. All of them move on by one
    /// place when there is a new one.
    pub fn graph(&mut self, area: Rect, series: &Series) {
        if !self.sees(area) || series.values.is_empty() || series.count < 3 {
            return;
        }
        // How much of its way the newest value still has to go.
        let seconds = f64::from(STEP * self.look.pace);
        let late = |now: f64| {
            let gone = (now - series.since) / seconds.max(1e-6);
            let left = 1.0 - gone.clamp(0.0, 1.0) as f32;
            left * left * (3.0 - 2.0 * left)
        };
        if late(self.now()) > 0.0 {
            if self.is_painting() {
                let way = series.way(area);
                let next = next_frame(self.now(), series.since + seconds, |now| late(now) * way);
                self.redraw_at(next, area);
            } else {
                self.redraw(area);
            }
        }
        let late = late(self.now());
        match series.style {
            Graph::Area | Graph::Line => self.curve(area, series, late),
            Graph::Bars | Graph::Dots => {
                self.clipped(area, |ui| ui.columns(area, series, late));
            }
        }
    }

    fn curve(&mut self, area: Rect, series: &Series, late: f32) {
        // There is room for the dot, and for the thickness of the line.
        let inside = Rect::new(
            area.x,
            area.y + DOT,
            (area.w - DOT).max(1.0),
            (area.h - DOT - 1.0).max(1.0),
        );
        // The oldest value is only seen while it leaves.
        let step = inside.w / (series.count - 2) as f32;
        let last = series.values.len() - 1;
        let height = |value: f32| inside.bottom() - inside.h * series.share(value);
        let place = |(i, value): (usize, &f32)| {
            let ago = (last - i) as f32 - late;
            Point::new(inside.right() - step * ago, height(*value))
        };
        let points: Vec<_> = series.values.iter().enumerate().map(place).collect();
        let color = series.color;
        let seen = Rect {
            y: area.y - 1.0,
            h: area.h + 2.0,
            ..inside
        };
        self.clipped(seen, |ui| {
            let edges = Edges {
                left: (area.w * 0.3).min(28.0),
                ..Edges::default()
            };
            ui.canvas.fade_edges(seen, edges);
            if series.style == Graph::Area {
                let (first, last) = (points[0], points[last]);
                let mut path = Path::new();
                path.smooth_through(&points)
                    .line_to(Point::new(last.x, area.bottom()))
                    .line_to(Point::new(first.x, area.bottom()))
                    .close();
                let fade = [color.faded(0.38), color.faded(0.02)];
                ui.canvas.fill_path(&path, Paint::vertical(area, &fade));
            }
            let mut path = Path::new();
            path.smooth_through(&points);
            ui.canvas.stroke_path(&path, 1.5, color);
        });
        // The dot is where the curve ends.
        let newest = points[last].y;
        let before = points[last.saturating_sub(1)].y;
        let end = Point::new(inside.right(), newest + (before - newest) * late);
        self.exactly(|ui| ui.canvas.circle(end, DOT, color));
    }

    fn columns(&mut self, area: Rect, series: &Series, late: f32) {
        let shown = ((area.w / PITCH) as usize).clamp(1, series.count - 1);
        let pitch = area.w / shown as f32;
        let width = pitch - 1.5;
        // One more, which is leaving.
        for (ago, value) in series.values.iter().rev().take(shown + 1).enumerate() {
            let x = area.right() - pitch * (ago as f32 + 1.0 - late) + 1.5;
            let share = series.share(*value);
            if series.style == Graph::Bars {
                let height = (area.h * share).max(width.min(area.h));
                let place = Rect::new(x, area.bottom() - height, width, height);
                self.exactly(|ui| ui.canvas.rounded(place, width / 2.0, series.color));
                continue;
            }
            let rows = ((area.h / pitch) as usize).max(1);
            let lit = (share * rows as f32).ceil() as usize;
            for row in 0..rows {
                let y = area.bottom() - pitch * (row as f32 + 0.5);
                let color = series.color.faded(if row < lit { 1.0 } else { 0.14 });
                let middle = Point::new(x + width / 2.0, y);
                self.exactly(|ui| ui.canvas.circle(middle, width / 2.0, color));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    const AREA: Rect = Rect::new(0.0, 0.0, 60.0, 20.0);

    fn series(values: &[f32], style: Graph) -> Series<'_> {
        Series {
            values,
            count: 60,
            top: 100.0,
            since: -10.0,
            style,
            color: Color::WHITE,
        }
    }

    fn seen(bench: &Bench, columns: std::ops::Range<usize>) -> bool {
        let lit = |x: usize| (0..20).any(|y| bench.target.row(y)[x] >> 24 > 90);
        columns.into_iter().any(lit)
    }

    #[test]
    fn new_values_come_in_from_the_right() {
        for style in Graph::ALL {
            let mut bench = Bench::new(60, 20);
            bench.paint(|ui| ui.graph(AREA, &series(&[90.0, 80.0, 90.0], *style)));
            assert!(seen(&bench, 55..60), "{style:?}");
            assert!(!seen(&bench, 0..40), "{style:?}");
        }
    }

    #[test]
    fn a_graph_moves_until_the_newest_value_has_its_place() {
        for style in Graph::ALL {
            let mut bench = Bench::new(60, 20);
            let values = [90.0; 3];
            let new = |since| Series {
                since,
                ..series(&values, *style)
            };
            bench.now = 10.0;
            bench.paint(|ui| ui.graph(AREA, &new(9.8)));
            assert!(!bench.memory.wakes.is_empty(), "{style:?} goes on");
            bench.now = 11.0;
            bench.paint(|ui| ui.graph(AREA, &new(9.8)));
            assert!(bench.memory.wakes.is_empty(), "{style:?} has arrived");
        }
    }

    #[test]
    fn few_or_strange_values_are_no_problem() {
        let mut bench = Bench::new(60, 20);
        for style in Graph::ALL {
            for values in [&[][..], &[5.0], &[f32::NAN, -3.0, 1e9]] {
                let strange = Series {
                    top: 0.0,
                    ..series(values, *style)
                };
                bench.paint(|ui| ui.graph(AREA, &strange));
            }
        }
    }
}
