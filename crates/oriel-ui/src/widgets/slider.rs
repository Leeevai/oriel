//! A slider for numbers.

use crate::{Event, Id, Key, Pointer, Ui};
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
        self.point_with(&response, Pointer::Hand);
        let lit = self.ease_bool(id, response.hovered || response.held, place);
        let snap = |value: f32| {
            let steps = ((value - min) / step).round();
            (min + steps * step).clamp(min, max)
        };
        let length = (area.w - 2.0 * radius).max(1.0);
        let moved = response.drag.map(|at| {
            let share = ((at.x - area.x - radius) / length).clamp(0.0, 1.0);
            snap(min + share * (max - min))
        });
        let moved = moved.or_else(|| {
            let Some(Event::Key { key, .. }) = &self.event else {
                return None;
            };
            let to = match key {
                Key::Left if response.focused => snap(value - step),
                Key::Right if response.focused => snap(value + step),
                _ => return None,
            };
            self.event = None;
            self.redraw(place);
            Some(to)
        });
        let shown = moved.unwrap_or(value);
        let share = ((shown - min) / (max - min)).clamp(0.0, 1.0);

        let look = self.look;
        let thick = 4.0 + 2.0 * lit;
        let track = area.centered(area.w, thick);
        let knob = Point::new(area.x + radius + share * length, area.center().y);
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
}
