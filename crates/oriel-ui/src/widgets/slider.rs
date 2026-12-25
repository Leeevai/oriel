//! A slider for numbers.

use crate::{Id, Pointer, Ui, spoken::Number};
use oriel_draw::{Color, Point, Rect, Shape};
use std::{hash::Hash, ops::RangeInclusive};

impl Ui<'_> {
    /// A slider for a number in `range`. Returns the number while it is moved.
    pub fn slider(
        &mut self,
        id: impl Hash,
        area: Rect,
        value: f32,
        range: RangeInclusive<f32>,
        step: f32,
    ) -> Option<f32> {
        let id = Id::new(id);
        let (min, max) = range.into_inner();
        let radius = 7.0;
        let place = area.centered(area.w, 22.0_f32.min(area.h));
        let mut response = self.interact(id, place);
        self.focusable(id, place, &mut response);
        let number = Number {
            now: value,
            least: min,
            most: max,
            step,
        };
        let wished = self.slides(id, number);
        self.point_with(&response, Pointer::Hand);
        let lit = self.ease_bool(id, response.hovered || response.held, place);
        let snap = |value: f32| {
            let steps = ((value - min) / step).round();
            (min + steps * step).clamp(min, max)
        };
        if response.pressed.is_some() {
            self.memory.grip = Some((id, area));
        }
        let length = |area: Rect| (area.w - 2.0 * radius).max(1.0);
        let moved = response.drag.map(|at| {
            // The panel may change its size under the pointer, and take the slider along.
            // It would run away if it was measured where it is now.
            let grip = self.memory.grip.filter(|(gripped, _)| *gripped == id);
            let grip = grip.map_or(area, |(_, grip)| grip);
            let share = ((at.x - grip.x - radius) / length(grip)).clamp(0.0, 1.0);
            snap(min + share * (max - min))
        });
        let moved = moved.or_else(|| {
            let to = match wished {
                Some(to) => to,
                None => value + self.step(&response)? * step,
            };
            self.redraw(place);
            Some(snap(to))
        });
        let shown = moved.unwrap_or(value);
        let share = ((shown - min) / (max - min)).clamp(0.0, 1.0);

        let look = self.look;
        let thick = 4.0 + 2.0 * lit;
        let track = area.centered(area.w, thick);
        let knob = Point::new(area.x + radius + share * length(area), area.center().y);
        self.canvas.rounded(track, thick / 2.0, look.fill_strong);
        let filled = Rect::new(track.x, track.y, knob.x - track.x, thick);
        self.canvas.rounded(filled, thick / 2.0, look.accent);
        let side = 2.0 * radius;
        let body = Rect::new(knob.x - radius, knob.y - radius, side, side);
        let shape = Shape::Rounded(body, radius.into());
        self.canvas.shadow(shape, 3.0, Color::BLACK.faded(0.4));
        self.canvas.circle(knob, radius, Color::WHITE);
        self.focus_ring(&response, body, radius);
        moved.filter(|moved| *moved != value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Event, Modifiers, bench::Bench};

    #[test]
    fn a_slider_follows_the_pointer_in_steps() {
        let mut bench = Bench::new(114, 30);
        let area = Rect::new(0.0, 0.0, 114.0, 30.0);
        let page = |ui: &mut Ui| ui.slider(1, area, 0.0, 0.0..=50.0, 5.0);
        let (button, held) = (Button::Primary, Modifiers::default());
        bench.send(Event::Moved(Point::new(57.0, 15.0)), page);
        assert_eq!(
            bench.send(
                Event::Pressed {
                    button,
                    clicks: 1,
                    held
                },
                page
            ),
            Some(25.0)
        );
        assert_eq!(
            bench.send(Event::Moved(Point::new(70.0, 15.0)), page),
            Some(30.0)
        );
        assert_eq!(
            bench.send(Event::Moved(Point::new(900.0, 15.0)), page),
            Some(50.0)
        );
        assert_eq!(
            bench.send(Event::Moved(Point::new(-9.0, 15.0)), page),
            None,
            "still 0"
        );
        bench.send(Event::Released(button), page);
        assert_eq!(bench.send(Event::Moved(Point::new(57.0, 15.0)), page), None);
    }

    #[test]
    fn a_slider_that_moves_itself_does_not_run_away() {
        let mut bench = Bench::new(300, 30);
        let mut value = 50.0;
        // As in a panel in the middle: the wider it is, the further left it begins, and the
        // longer everything in it is.
        let mut page = |ui: &mut Ui| {
            let area = Rect::new(100.0 - value, 0.0, 64.0 + value, 30.0);
            value = ui.slider(1, area, value, 0.0..=100.0, 1.0).unwrap_or(value);
            value
        };
        let (button, held) = (Button::Primary, Modifiers::default());
        bench.send(Event::Moved(Point::new(107.0, 15.0)), &mut page);
        let press = Event::Pressed {
            button,
            clicks: 1,
            held,
        };
        assert_eq!(bench.send(press, &mut page), 50.0);
        for step in 1..=50 {
            let at = Point::new(107.0 + step as f32, 15.0);
            let value = bench.send(Event::Moved(at), &mut page);
            assert_eq!(value, 50.0 + step as f32, "it follows the pointer");
        }
        // The next time, it is where it is then.
        bench.send(Event::Released(button), &mut page);
        let press = Event::Pressed {
            button,
            clicks: 1,
            held,
        };
        bench.send(Event::Moved(Point::new(82.0, 15.0)), &mut page);
        assert_eq!(bench.send(press, &mut page), 50.0);
    }
}
