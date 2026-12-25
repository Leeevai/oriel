//! Links in a text: a click while a key is held opens them, and so does a menu.

use super::marked::Marked;
use crate::{Id, Pointer, Response, Ui};
use oriel_draw::{Icon, Point, Rect};

/// What was done with the links in a text.
#[derive(Default)]
pub(crate) struct Followed {
    /// What is to be opened.
    pub address: Option<String>,
    /// Whether a button went down on one, or the keyboard asked for its menu.
    pub used: bool,
}

/// What a link is asked for.
#[derive(Clone, Copy)]
enum Wish {
    Open,
    Copy,
}

impl Marked {
    /// Makes links something to click while the key for that is held. The second button
    /// has a menu for them. `response` is that of the whole text.
    pub fn links(&mut self, ui: &mut Ui, id: Id, origin: Point, response: &Response) -> Followed {
        let mut followed = Followed::default();
        let by_keys = response.focused && ui.asks_for_menu();
        let mut asked = None;
        for (line, known) in self.laid_out() {
            let cursor = self.cursor.and_then(|at| at.checked_sub(line.range.start));
            let place = |row: &Rect| row.shifted(origin.x, origin.y + line.top);
            let links = known.read.links.iter().zip(&known.links).enumerate();
            for (index, (link, [rows, words])) in links {
                let rows = rows.iter().map(place);
                let Some(whole) = rows.clone().reduce(Rect::union) else {
                    continue;
                };
                if !ui.sees(whole) {
                    continue;
                }
                let id = id.part(("link", line.key, index));
                let mut on = Response::default();
                if ui.memory.follows || ui.memory.held.is_some_and(|(held, _)| held == id) {
                    for row in rows.clone() {
                        let part = ui.interact(id, row);
                        ui.point_with(&part, Pointer::Hand);
                        on.hovered |= part.hovered;
                        on.secondary |= part.secondary;
                        on.clicked |= part.clicked;
                        followed.used |= part.pressed.is_some();
                    }
                }
                if on.clicked {
                    followed.address = Some(link.address.clone());
                }
                let lit = ui.ease_bool(id, on.hovered, whole);
                if lit > 0.0 {
                    underline(ui, words.iter().map(place), lit);
                }
                let pointer = ui.memory.pointer;
                let pointed = |row: Rect| pointer.is_some_and(|at| row.contains(at));
                let has_cursor =
                    cursor.is_some_and(|at| at >= link.range.start && at <= link.range.end);
                if (on.secondary || response.secondary) && rows.clone().any(pointed)
                    || by_keys && has_cursor
                {
                    asked = Some((whole, link.address.clone()));
                }
            }
        }
        followed.used |= asked.is_some();
        self.offer(ui, id, asked, by_keys, &mut followed);
        followed
    }

    /// Opens the menu of the link that is `asked` for, and does what was picked from it.
    fn offer(
        &mut self,
        ui: &mut Ui,
        id: Id,
        asked: Option<(Rect, String)>,
        by_keys: bool,
        followed: &mut Followed,
    ) {
        let mut response = Response::default();
        let mut place = Rect::default();
        if let Some((whole, address)) = asked {
            (place, self.offered) = (whole, address);
            (response.secondary, response.focused) = (!by_keys, by_keys);
        }
        let list = || {
            vec![
                (Icon::ArrowSquareOut, "Open the link", Wish::Open),
                (Icon::Copy, "Copy the link", Wish::Copy),
            ]
        };
        match ui.actions(id.part("links"), place, &response, list) {
            Some(Wish::Open) => followed.address = Some(std::mem::take(&mut self.offered)),
            Some(Wish::Copy) => ui.memory.copied = Some(std::mem::take(&mut self.offered)),
            None => {}
        }
    }
}

fn underline(ui: &mut Ui, rows: impl Iterator<Item = Rect>, lit: f32) {
    let color = ui.look.accent.faded(lit);
    for row in rows {
        let line = Rect::new(row.x, row.y + row.h * 0.88, row.w, 1.0);
        ui.canvas.rect(line, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Button, Event, Key, Modifiers,
        bench::Bench,
        widgets::{Field, field::Edited},
    };

    const AREA: Rect = Rect::new(0.0, 0.0, 300.0, 160.0);
    const TEXT: &str = "a\n[words](https://one.org/a_b)\nhttps://two.org and more";
    /// Somewhere in the first link, and in the second.
    const FIRST: Point = Point::new(30.0, 34.0);
    const SECOND: Point = Point::new(50.0, 51.0);

    fn page(ui: &mut Ui) -> Edited {
        let field = Field {
            lines: true,
            marks: true,
            ..Field::default()
        };
        let edited = ui.field("text", AREA, TEXT, field);
        ui.overlays(AREA);
        edited
    }

    fn hold(on: bool) -> Modifiers {
        Modifiers {
            command: on && cfg!(target_os = "macos"),
            control: on && !cfg!(target_os = "macos"),
            ..Modifiers::default()
        }
    }

    /// Presses a button somewhere. Returns what is opened then or right after.
    fn press(bench: &mut Bench, at: Point, button: Button) -> Option<String> {
        let held = hold(bench.memory.follows);
        let events = [
            Event::Moved(at),
            Event::Pressed {
                button,
                clicks: 1,
                held,
            },
            Event::Released(button),
        ];
        let links = events.map(|event| bench.send(event, page).link);
        links.into_iter().flatten().next()
    }

    fn key(bench: &mut Bench, key: Key) -> Option<String> {
        let held = Modifiers::default();
        let now = bench.send(Event::Key { key, held }, page).link;
        now.or(bench.send(Event::Left, page).link)
    }

    #[test]
    fn a_link_opens_while_the_key_is_held() {
        let mut bench = Bench::new(300, 160);
        assert_eq!(press(&mut bench, FIRST, Button::Primary), None);
        assert_eq!(bench.memory.shape, Pointer::Text);
        assert!(bench.memory.editing.take().is_some());

        bench.send(Event::Held(hold(true)), page);
        assert!(!bench.memory.dirty.is_empty());
        bench.paint(page);
        assert_eq!(
            bench.memory.shape,
            Pointer::Hand,
            "before the pointer moves"
        );
        let opened = press(&mut bench, FIRST, Button::Primary);
        assert_eq!(opened.as_deref(), Some("https://one.org/a_b"));
        assert!(
            bench.memory.editing.is_none(),
            "nobody wants to write there"
        );
        let opened = press(&mut bench, SECOND, Button::Primary);
        assert_eq!(opened.as_deref(), Some("https://two.org"));
        // Next to it is only text.
        let beside = Point::new(SECOND.x + 100.0, SECOND.y);
        assert_eq!(press(&mut bench, beside, Button::Primary), None);
        assert!(bench.memory.editing.is_some());
        // Whoever writes goes on with that afterwards.
        assert!(press(&mut bench, SECOND, Button::Primary).is_some());
        assert!(bench.memory.editing.is_some());

        bench.send(Event::Held(hold(false)), page);
        bench.paint(page);
        assert_eq!(bench.memory.shape, Pointer::Text);
        assert_eq!(press(&mut bench, FIRST, Button::Primary), None);
    }

    #[test]
    fn a_link_is_not_opened_when_the_button_goes_up_elsewhere() {
        let mut bench = Bench::new(300, 160);
        bench.send(Event::Held(hold(true)), page);
        let (button, held) = (Button::Primary, hold(true));
        for event in [
            Event::Moved(FIRST),
            Event::Pressed {
                button,
                clicks: 1,
                held,
            },
            Event::Moved(SECOND),
            Event::Released(button),
        ] {
            assert_eq!(bench.send(event, page).link, None);
        }
    }

    #[test]
    fn the_second_button_offers_to_open_or_copy_a_link() {
        let mut bench = Bench::new(300, 160);
        press(&mut bench, SECOND, Button::Secondary);
        assert!(bench.memory.menu.is_some());
        key(&mut bench, Key::Down);
        let opened = key(&mut bench, Key::Enter);
        assert_eq!(opened.as_deref(), Some("https://two.org"));

        press(&mut bench, FIRST, Button::Secondary);
        for step in [Key::Down, Key::Down, Key::Enter] {
            assert_eq!(key(&mut bench, step), None);
        }
        let copied = bench.memory.copied.take();
        assert_eq!(copied.as_deref(), Some("https://one.org/a_b"));

        let beside = Point::new(SECOND.x + 100.0, SECOND.y);
        press(&mut bench, beside, Button::Secondary);
        assert!(bench.memory.menu.is_none());
    }

    #[test]
    fn the_keyboard_opens_the_link_that_has_the_cursor() {
        let mut bench = Bench::new(300, 160);
        press(&mut bench, FIRST, Button::Primary);
        key(&mut bench, Key::Menu);
        assert!(bench.memory.menu.is_some());
        let opened = key(&mut bench, Key::Enter);
        assert_eq!(opened.as_deref(), Some("https://one.org/a_b"));
        assert!(bench.memory.editing.is_some());

        press(&mut bench, Point::new(150.0, 15.0), Button::Primary);
        key(&mut bench, Key::Menu);
        assert!(bench.memory.menu.is_none(), "there is no link");
    }
}
