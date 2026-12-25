//! A choice between a few things.

use crate::{Id, Pointer, Ui, spoken::Kind};
use oriel_draw::{Align, Rect};
use std::hash::Hash;

impl Ui<'_> {
    /// Shows a few options side by side. Returns the one that is clicked.
    pub fn segments(
        &mut self,
        id: impl Hash,
        area: Rect,
        labels: &[&str],
        chosen: usize,
    ) -> Option<usize> {
        let id = Id::new(id);
        let look = self.look;
        let radius = (area.h / 2.0).min(9.0);
        self.canvas.rounded(area, radius, look.fill);
        let count = labels.len().max(1);
        let inside = area.inset(2.0);
        let width = inside.w / count as f32;
        let at = self.ease(id, chosen as f32, area);
        let thumb = Rect::new(inside.x + at * width, inside.y, width, inside.h);
        self.canvas.rounded(thumb, radius - 2.0, look.fill_strong);

        // Words get smaller before they are cut.
        let style = look.text(11.5).weight(550).align(Align::Center);
        let widths = labels
            .iter()
            .map(|label| self.canvas.measure(label, &style, f32::MAX).w);
        let widest = widths.fold(1.0, f32::max);
        let size = style.size * ((width - 8.0) / widest).clamp(0.75, 1.0);
        let style = oriel_draw::TextStyle { size, ..style };

        let mut clicked = None;
        let entered = self.enter(id, Kind::Choices, "", area);
        for (index, (label, place)) in labels.iter().zip(inside.columns(count, 0.0)).enumerate() {
            let mut response = self.interact(id.part(index), place);
            self.focusable(id.part(index), place, &mut response);
            let chosen_now = Some(index == chosen);
            self.about(id.part(index), |part| {
                (part.kind, part.on) = (Kind::Choice, chosen_now);
            });
            self.focus_ring(&response, place, radius - 2.0);
            self.point_with(&response, Pointer::Hand);
            let on = index == chosen || response.hovered;
            let lit = self.ease_bool(id.part(index), on, place);
            let color = look.dim.mix(look.text, lit);
            let style = oriel_draw::TextStyle { color, ..style };
            self.text(place.inset_xy(3.0, 0.0), label, &style);
            if response.clicked && index != chosen {
                clicked = Some(index);
            }
        }
        self.leave(entered);
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn the_option_under_the_pointer_is_chosen() {
        let mut bench = Bench::new(90, 24);
        let area = Rect::new(0.0, 0.0, 90.0, 24.0);
        let page = |ui: &mut Ui| ui.segments("side", area, &["Left", "Middle", "Right"], 1);
        assert_eq!(bench.click(75.0, 12.0, page), Some(2));
        assert_eq!(bench.click(10.0, 12.0, page), Some(0));
        assert_eq!(bench.click(45.0, 12.0, page), None, "it is already chosen");
    }
}
