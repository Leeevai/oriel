//! Names of things that only show an icon.

use crate::{Response, Ui};
use oriel_draw::{Align, Color, Rect, Shape};

/// How long the pointer has to rest until a tip is shown, in seconds.
const DELAY: f64 = 0.6;

/// The tip to show in this pass.
pub(crate) struct Tip {
    /// What it is about.
    area: Rect,
    text: String,
}

impl Ui<'_> {
    /// Explains a widget when the pointer rests on it.
    pub fn tip(&mut self, response: &Response, area: Rect, text: &str) {
        self.label(response, text);
        if !response.hovered || response.held {
            return;
        }
        let due = self.memory.hot_since + DELAY;
        if self.now() < due {
            // Whoever clicked knows what it is, and would see what is below.
            if due.is_finite() {
                self.redraw_at(due, area);
            }
        } else {
            self.memory.tip = Some(Tip {
                area,
                text: text.to_owned(),
            });
        }
    }

    pub(crate) fn draw_tip(&mut self, bounds: Rect) {
        let place = self.memory.tip.take().map(|tip| {
            let look = self.look;
            let style = look.text(11.0).align(Align::Center);
            let size = self.canvas.measure(&tip.text, &style, bounds.w);
            let (width, height) = (size.w.ceil() + 14.0, size.h.ceil() + 7.0);
            let x = tip.area.center().x - width / 2.0;
            let x = x.min(bounds.right() - width - 4.0).max(bounds.x + 4.0);
            let below = tip.area.bottom() + 4.0;
            let fits = below + height < bounds.bottom();
            let y = if fits {
                below
            } else {
                tip.area.y - 4.0 - height
            };
            let area = Rect::new(x, y, width, height);
            let shape = Shape::Rounded(area, 6.5.into());
            self.canvas.shadow(shape, 8.0, Color::BLACK.faded(0.4));
            self.canvas
                .fill(shape, look.background.mix(look.text, 0.17));
            self.silent(|ui| ui.text(area, &tip.text, &style));
            area.inset(-8.0)
        });
        // Paint what is below it again once it goes, and all of it when it comes.
        if place != self.memory.tip_area {
            for area in [place, self.memory.tip_area].into_iter().flatten() {
                self.redraw(area);
            }
            self.memory.tip_area = place;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Id, bench::Bench};
    use oriel_draw::Point;

    #[test]
    fn a_tip_takes_a_moment_and_goes_with_the_pointer() {
        let mut bench = Bench::new(120, 80);
        let page = |ui: &mut Ui| {
            let area = Rect::new(50.0, 10.0, 20.0, 20.0);
            let response = ui.interact(Id::new("icon"), area);
            ui.tip(&response, area, "Settings");
            ui.overlays(Rect::new(0.0, 0.0, 120.0, 80.0));
        };
        bench.send(Event::Moved(Point::new(60.0, 20.0)), page);
        bench.paint(page);
        assert!(bench.memory.tip_area.is_none() && !bench.memory.wakes.is_empty());
        bench.now += DELAY;
        bench.paint(page);
        let area = bench.memory.tip_area.expect("it is shown");
        assert!(area.y > 20.0 && area.x > 0.0 && area.right() < 120.0);
        // Leaving takes it away in the same pass, and has it painted over.
        bench.send(Event::Moved(Point::new(5.0, 5.0)), page);
        assert!(bench.memory.tip_area.is_none());
        assert!(
            bench
                .memory
                .dirty
                .iter()
                .any(|dirty| dirty.contains(area.center()))
        );
        bench.paint(page);
        assert!(bench.memory.tip_area.is_none());
    }

    #[test]
    fn a_click_takes_the_tip_away() {
        let mut bench = Bench::new(120, 80);
        let page = |ui: &mut Ui| {
            let area = Rect::new(50.0, 10.0, 20.0, 20.0);
            let response = ui.interact(Id::new("icon"), area);
            ui.tip(&response, area, "Settings");
            ui.overlays(Rect::new(0.0, 0.0, 120.0, 80.0));
        };
        let over = Event::Moved(Point::new(60.0, 20.0));
        bench.send(over.clone(), page);
        bench.paint(page);
        bench.now += DELAY;
        bench.paint(page);
        assert!(bench.memory.tip_area.is_some());
        bench.click(60.0, 20.0, page);
        bench.now += 10.0;
        bench.paint(page);
        assert!(bench.memory.tip_area.is_none(), "it was understood");
        // It comes back with the pointer.
        bench.send(Event::Moved(Point::new(5.0, 5.0)), page);
        bench.send(over, page);
        bench.now += DELAY;
        bench.paint(page);
        assert!(bench.memory.tip_area.is_some());
    }
}
