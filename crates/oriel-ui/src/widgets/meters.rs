//! Showing how much of something is used.

use crate::Ui;
use oriel_draw::{Color, Path, Rect};

impl Ui<'_> {
    /// A bar that is filled up to `share`, from 0 to 1.
    pub fn meter(&mut self, area: Rect, share: f32, color: Color) {
        let area = self.canvas.snapped(area);
        let radius = area.h / 2.0;
        self.canvas.rounded(area, radius, color.faded(0.22));
        let share = share.clamp(0.0, 1.0);
        if share > 0.0 {
            // Less than its height would not look like a bar.
            let filled = Rect {
                w: (area.w * share).max(area.h),
                ..area
            };
            self.exactly(|ui| ui.canvas.rounded(filled, radius, color));
        }
    }

    /// A ring that is closed up to `share`, as large as fits into `area`.
    pub fn ring(&mut self, area: Rect, thickness: f32, share: f32, color: Color) {
        let radius = (area.w.min(area.h) - thickness) / 2.0;
        let mut path = Path::new();
        path.arc(area.center(), radius, 0.0, 1.0);
        self.canvas.stroke_path(&path, thickness, color.faded(0.22));
        let share = share.clamp(0.0, 1.0);
        if share > 0.0 {
            let mut path = Path::new();
            path.arc(area.center(), radius, 0.0, share);
            self.canvas.stroke_path(&path, thickness, color);
        }
    }
}
