//! A switch between on and off.

use crate::{Id, Pointer, Ui, spoken::Kind};
use oriel_draw::{Color, Point, Rect, Shape};
use std::hash::Hash;

impl Ui<'_> {
    /// Draws a switch at the right of `area`. Returns the new state when it is clicked.
    pub fn switch(&mut self, id: impl Hash, area: Rect, on: bool) -> Option<bool> {
        let id = Id::new(id);
        let (width, height) = (36.0, 21.0);
        let place = Rect::new(
            area.right() - width,
            area.y + (area.h - height) / 2.0,
            width,
            height,
        );
        let mut response = self.interact(id, place);
        self.focusable(id, place, &mut response);
        self.about(id, |part| (part.kind, part.on) = (Kind::Switch, Some(on)));
        self.focus_ring(&response, place, height / 2.0);
        self.point_with(&response, Pointer::Hand);
        let share = self.ease_bool(id, on, place);
        let look = self.look;
        let track = look.fill_strong.mix(look.accent, share);
        self.canvas.rounded(place, height / 2.0, track);
        let radius = height / 2.0 - 2.5;
        let travel = width - height;
        let middle = Point::new(place.x + height / 2.0 + travel * share, place.center().y);
        let side = 2.0 * radius;
        let knob = Rect::new(middle.x - radius, middle.y - radius, side, side);
        let shape = Shape::Rounded(knob, radius.into());
        self.canvas.shadow(shape, 3.0, Color::BLACK.faded(0.35));
        self.canvas.circle(middle, radius, Color::WHITE);
        response.clicked.then_some(!on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn a_switch_turns_what_it_shows_around() {
        let mut bench = Bench::new(100, 30);
        let area = Rect::new(0.0, 0.0, 100.0, 30.0);
        assert_eq!(
            bench.click(80.0, 15.0, |ui| ui.switch(1, area, false)),
            Some(true)
        );
        assert_eq!(
            bench.click(80.0, 15.0, |ui| ui.switch(1, area, true)),
            Some(false)
        );
        assert_eq!(bench.click(20.0, 15.0, |ui| ui.switch(1, area, true)), None);
    }
}
