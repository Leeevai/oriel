//! Showing how much of something is used.

use crate::Ui;
use oriel_draw::{Color, Rect};

impl Ui<'_> {
    /// A bar that is filled up to `share`, from 0 to 1.
    pub fn meter(&mut self, area: Rect, share: f32, color: Color) {
        let radius = area.h / 2.0;
        self.canvas.rounded(area, radius, color.faded(0.22));
        let share = share.clamp(0.0, 1.0);
        if share > 0.0 {
            // Less than its height would not look like a bar.
            let filled = Rect {
                w: (area.w * share).max(area.h),
                ..area
            };
            self.canvas.rounded(filled, radius, color);
        }
    }
}
