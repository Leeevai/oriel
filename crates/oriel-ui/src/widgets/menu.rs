//! Lists of options that open above everything else.

use crate::{Event, Id, Key, Pointer, Ui};
use oriel_draw::{Color, Icon, Rect, Shape};
use std::hash::Hash;

const ROW: f32 = 25.0;
const MARGIN: f32 = 5.0;

/// The menu that is open.
pub(crate) struct Menu {
    /// The widget it belongs to.
    id: Id,
    /// What it opened from.
    anchor: Rect,
    labels: Vec<String>,
    /// The option that is chosen at the moment, if it is about a choice.
    chosen: Option<usize>,
    /// The option the keyboard is at.
    at: Option<usize>,
}

impl Ui<'_> {
    /// Shows the chosen option, and a list of all when it is clicked. Returns
    /// the one that was picked.
    pub fn menu(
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
        let response = self.tile(id, area, radius);
        self.point_with(&response, Pointer::Hand);
        let mut inside = area.inset_xy(10.0, 0.0);
        let arrow = inside.cut_right(10.0).centered(10.0, 10.0);
        self.canvas
            .icon(arrow, Icon::CaretDown, look.icons, look.dim);
        inside.cut_right(5.0);
        self.text(inside, labels.get(chosen).unwrap_or(&""), &look.text(12.0));
        if response.clicked {
            self.open_menu(id, area, labels, Some(chosen));
        }
        self.picked(id).filter(|picked| *picked != chosen)
    }

    /// Opens a menu for a widget, below or above `anchor`.
    pub fn open_menu(&mut self, id: Id, anchor: Rect, labels: &[&str], chosen: Option<usize>) {
        let labels = labels.iter().map(|&label| label.to_owned()).collect();
        self.memory.menu = Some(Menu {
            id,
            anchor,
            labels,
            chosen,
            at: None,
        });
        self.memory.again = true;
        self.redraw_everything();
    }

    /// The option that was just picked from the menu of a widget.
    pub fn picked(&mut self, id: Id) -> Option<usize> {
        let picked = self.memory.picked.take_if(|(menu, _)| *menu == id);
        picked.map(|(_, option)| option)
    }

    /// Asks for everything to be painted again.
    pub fn redraw_everything(&mut self) {
        self.redraw(Rect::new(-1e5, -1e5, 2e5, 2e5));
    }

    /// Draws what is above everything else, inside `bounds`. Call this last.
    pub fn overlays(&mut self, bounds: Rect) {
        self.draw_tip(bounds);
        if let Some(menu) = self.memory.menu.take() {
            self.covered = false;
            if let Some(menu) = self.draw_menu(menu, bounds) {
                self.memory.menu = Some(menu);
            } else {
                self.memory.again = true;
                self.redraw_everything();
            }
        }
    }

    /// Returns the menu if it stays open.
    fn draw_menu(&mut self, mut menu: Menu, bounds: Rect) -> Option<Menu> {
        let look = self.look;
        // A click next to the menu closes it and does nothing else.
        let behind = self.interact(menu.id.part("behind"), bounds);
        let keep = behind.pressed.is_none() && !behind.secondary;

        let widest = menu
            .labels
            .iter()
            .map(|label| self.canvas.measure(label, &look.text(12.0), f32::MAX).w);
        let widest = widest.fold(0.0, f32::max).ceil() + 46.0;
        let bounds = bounds.inset(4.0);
        let width = widest.max(menu.anchor.w).min(bounds.w);
        let rows = menu.labels.len() as f32 * ROW;
        let height = (rows + 2.0 * MARGIN).min(bounds.h);
        let below = menu.anchor.bottom() + 4.0;
        let y = if below + height <= bounds.bottom() {
            below
        } else {
            (menu.anchor.y - 4.0 - height).max(bounds.y)
        };
        let x = (menu.anchor.right() - width).clamp(bounds.x, bounds.right() - width);
        let area = Rect::new(x, y, width, height);

        let shape = Shape::Rounded(area, 11.0.into());
        self.canvas.shadow(shape, 16.0, Color::BLACK.faded(0.45));
        self.canvas
            .fill(shape, look.background.mix(look.text, 0.13));
        self.canvas.outline(shape, 0.5, look.line);

        let mut picked = None;
        let inside = area.inset(MARGIN);
        let scroll = menu.id.part("scroll");
        self.scroll(scroll, inside, rows, |ui, whole| {
            for (index, (label, row)) in menu
                .labels
                .iter()
                .zip(whole.rows(menu.labels.len(), 0.0))
                .enumerate()
            {
                if !ui.sees(row) {
                    continue;
                }
                let response = ui.interact(menu.id.part(index), row);
                if response.hovered {
                    menu.at = Some(index);
                }
                let lit = menu.at == Some(index);
                if lit {
                    ui.canvas.rounded(row, 7.0, look.accent);
                }
                let color = if lit { look.on_accent } else { look.text };
                let mut line = row.inset_xy(8.0, 0.0);
                let check = line.cut_left(13.0).centered(11.0, 11.0);
                if menu.chosen == Some(index) {
                    ui.canvas
                        .icon(check, Icon::Check, oriel_draw::IconStyle::Outlined, color);
                }
                line.cut_left(6.0);
                let style = oriel_draw::TextStyle {
                    color,
                    ..look.text(12.0)
                };
                ui.text(line, label, &style);
                if response.clicked {
                    picked = Some(index);
                }
            }
        });
        if let Some(Event::Key { key, .. }) = self.event {
            let last = menu.labels.len().saturating_sub(1);
            let at = menu.at.or(menu.chosen);
            match key {
                Key::Escape => {
                    self.event = None;
                    return None;
                }
                Key::Enter => picked = menu.at,
                Key::Down => menu.at = Some(at.map_or(0, |at| (at + 1).min(last))),
                Key::Up => menu.at = Some(at.map_or(last, |at| at.saturating_sub(1))),
                _ => {}
            }
            if let Some(at) = menu.at {
                let top = at as f32 * ROW;
                self.scroll_to(scroll, inside, top, top + ROW);
            }
            self.event = None;
            self.redraw(area);
        }
        if let Some(option) = picked {
            self.memory.picked = Some((menu.id, option));
            return None;
        }
        keep.then_some(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modifiers, bench::Bench};

    const BOUNDS: Rect = Rect::new(0.0, 0.0, 200.0, 160.0);

    fn page(ui: &mut Ui) -> (Option<usize>, bool) {
        let picked = ui.menu(
            "size",
            Rect::new(20.0, 10.0, 100.0, 24.0),
            &["S", "M", "L"],
            0,
        );
        let below = ui.interact(Id::new("below"), Rect::new(0.0, 40.0, 200.0, 120.0));
        ui.overlays(BOUNDS);
        (picked, below.clicked)
    }

    #[test]
    fn an_option_can_be_picked_with_the_pointer() {
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, page);
        assert!(bench.memory.menu.is_some());
        bench.paint(page);
        // The third row is two rows below the first.
        let (_, below) = bench.click(60.0, 38.0 + MARGIN + 2.5 * ROW, page);
        assert!(!below, "what is behind the menu does not notice");
        assert!(bench.memory.menu.is_none() && bench.memory.again);
        assert_eq!(bench.send(Event::Left, page).0, Some(2));
        assert_eq!(bench.send(Event::Left, page).0, None, "only once");
    }

    #[test]
    fn a_click_next_to_a_menu_closes_it() {
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, page);
        bench.paint(page);
        assert!(!bench.click(190.0, 150.0, page).1);
        assert!(bench.memory.menu.is_none() && bench.memory.picked.is_none());
        assert!(bench.click(190.0, 150.0, page).1, "now it is reached again");
    }

    #[test]
    fn a_menu_can_be_used_with_the_keyboard() {
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, page);
        for key in [Key::Down, Key::Down, Key::Down, Key::Up, Key::Enter] {
            bench.send(
                Event::Key {
                    key,
                    held: Modifiers::default(),
                },
                page,
            );
        }
        assert_eq!(bench.send(Event::Left, page).0, Some(1));
    }
}
