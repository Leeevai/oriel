//! Lists of options that open above everything else.

use crate::{
    Event, Id, Key, Pointer, Ui, header,
    spoken::{Kind, Wish},
    ui::Response,
};
use oriel_draw::{Align, Color, Icon, IconStyle, Point, Rect, Shape, TextStyle};
use std::hash::Hash;

const ROW: f32 = 25.0;
const MARGIN: f32 = 5.0;
/// Room for a dot behind an option.
const DOT: f32 = 14.0;
/// Space between an option and its keys.
const BEFORE: f32 = 18.0;
/// How far the shadow reaches.
const SHADOW: f32 = 32.0;
/// The least height that is good enough for a long menu.
const ENOUGH: f32 = 150.0;
/// After so many seconds, typing begins with another option.
const PAUSE: f64 = 1.0;

/// The menu that is open.
pub(crate) struct Menu {
    /// The widget it belongs to.
    id: Id,
    /// What it opened from.
    anchor: Rect,
    labels: Vec<String>,
    /// An icon for every option, if it is a list of things to do.
    icons: Vec<Icon>,
    /// The option that is chosen at the moment, if it is about a choice.
    chosen: Option<usize>,
    /// After how many options there is a line.
    line: Option<usize>,
    /// The options where something waits for the person.
    calls: Vec<usize>,
    /// The keys that do the same, for the first options.
    keys: Vec<String>,
    /// Whether it begins where the anchor does, and not ends there.
    leads: bool,
    /// The option that the pointer or the keyboard is at.
    at: Option<usize>,
    /// Whether the pointer was used last. One that only lies there is no reason to
    /// leave what the keyboard went to.
    by_pointer: bool,
    /// The width of all of it, once that is known.
    width: Option<f32>,
    /// What was typed to find an option, and when.
    typed: (String, f64),
}

impl Menu {
    /// Draws a line after the first options.
    pub fn line_after(&mut self, count: usize) -> &mut Self {
        self.line = Some(count);
        self
    }

    /// Puts an icon before every option.
    pub fn with_icons(&mut self, icons: Vec<Icon>) -> &mut Self {
        self.icons = icons;
        self
    }

    /// Shows at the right which keys do the same. The last options may have none.
    pub fn with_keys(&mut self, keys: Vec<String>) -> &mut Self {
        self.keys = keys;
        self
    }

    /// Puts a dot behind some of the options.
    pub fn with_dots(&mut self, calls: Vec<usize>) -> &mut Self {
        self.calls = calls;
        self
    }

    /// Has it begin where the widget does that it belongs to.
    pub fn align_left(&mut self) {
        self.leads = true;
    }

    /// The options with a dot.
    #[cfg(test)]
    pub fn dots(&self) -> &[usize] {
        &self.calls
    }

    /// The option that is chosen at the moment.
    #[cfg(test)]
    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// Goes to the first option that begins with what was typed.
    fn look_for(&mut self, text: &str, now: f64) {
        let (typed, last) = &mut self.typed;
        if now - *last > PAUSE {
            typed.clear();
        }
        *last = now;
        *typed += &text.to_lowercase();
        let begins = |label: &String| label.to_lowercase().starts_with(typed.as_str());
        self.at = self.labels.iter().position(begins).or(self.at);
    }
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
        let response = self.choice(id, area, labels.get(chosen).unwrap_or(&""));
        if response.clicked {
            self.open_menu(id, area, labels, Some(chosen));
        }
        self.picked(id).filter(|picked| *picked != chosen)
    }

    /// What a menu opens from: text with an arrow.
    pub fn choice(&mut self, id: Id, area: Rect, text: &str) -> Response {
        let look = self.look;
        let radius = (area.h / 2.0).min(9.0);
        self.canvas.rounded(area, radius, look.fill);
        let response = self.tile(id, area, radius);
        self.about(id, |part| part.kind = Kind::Opener);
        self.point_with(&response, Pointer::Hand);
        let mut inside = area.inset_xy(10.0, 0.0);
        let arrow = inside.cut_right(10.0).centered(10.0, 10.0);
        self.canvas
            .icon(arrow, Icon::CaretDown, look.icons, look.dim);
        inside.cut_right(5.0);
        self.changing_text(id.part("text"), inside, text, &look.text(12.0), false);
        response
    }

    /// Opens a menu for a widget, below or above `anchor`.
    pub(crate) fn open_menu(
        &mut self,
        id: Id,
        anchor: Rect,
        labels: &[&str],
        chosen: Option<usize>,
    ) -> &mut Menu {
        self.memory.again = true;
        self.redraw_everything();
        let labels = labels.iter().map(|&label| label.to_owned()).collect();
        self.memory.menu.insert(Menu {
            id,
            anchor,
            labels,
            icons: Vec::new(),
            chosen,
            line: None,
            calls: Vec::new(),
            keys: Vec::new(),
            leads: false,
            at: None,
            by_pointer: true,
            width: None,
            typed: Default::default(),
        })
    }

    /// Opens a list of things to do when the second button goes down on a widget, or when
    /// the keyboard acts on it and asks for that. Returns what was picked from it.
    pub fn actions<T>(
        &mut self,
        id: Id,
        area: Rect,
        response: &Response,
        list: impl Fn() -> Vec<(Icon, &'static str, T)>,
    ) -> Option<T> {
        self.about(id, |part| part.actions = true);
        let asked = self.wished(id, |wish| (*wish == Wish::Actions).then_some(()));
        let id = id.part("actions");
        let by_keys = response.focused && self.asks_for_menu() || asked.is_some();
        if response.secondary || by_keys {
            let anchor = if by_keys {
                self.event = None;
                let area = self.in_sight(area);
                Rect { w: 0.0, ..area }
            } else {
                let at = self.memory.pointer.unwrap_or_default();
                Rect::new(at.x, at.y, 0.0, 0.0)
            };
            let list = list();
            self.memory.menu = Some(Menu {
                id,
                anchor,
                labels: list.iter().map(|(_, label, _)| (*label).into()).collect(),
                icons: list.iter().map(|(icon, _, _)| *icon).collect(),
                chosen: None,
                line: None,
                calls: Vec::new(),
                keys: Vec::new(),
                leads: true,
                at: by_keys.then_some(0),
                by_pointer: !by_keys,
                width: None,
                typed: Default::default(),
            });
            self.memory.again = true;
            self.redraw_everything();
        }
        let picked = self.picked(id)?;
        list().into_iter().nth(picked).map(|(_, _, action)| action)
    }

    /// The option that was just picked from the menu of a widget.
    pub fn picked(&mut self, id: Id) -> Option<usize> {
        let picked = self.memory.picked.take_if(|(menu, _)| *menu == id);
        picked.map(|(_, option)| option)
    }

    /// Draws what is above everything else, inside `bounds`. Call this last.
    pub fn overlays(&mut self, bounds: Rect) {
        self.draw_tip(bounds);
        if let Some(menu) = self.memory.menu.take() {
            self.covered = false;
            self.event = self.kept.take().or(self.event.take());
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

        let opens = menu.width.is_none();
        let widest = menu.width.unwrap_or_else(|| {
            let style = look.text(12.0);
            let mut width = |label: &String| self.canvas.measure(label, &style, f32::MAX).w;
            let mut widest = |texts: &[String]| texts.iter().map(&mut width).fold(0.0, f32::max);
            let keys = widest(&menu.keys);
            widest(&menu.labels) + if keys > 0.0 { keys + BEFORE } else { 0.0 }
        });
        menu.width = Some(widest);
        let bounds = bounds.inset(4.0);
        let dots = if menu.calls.is_empty() { 0.0 } else { DOT };
        let width = widest.ceil() + dots + 46.0;
        let width = width.max(menu.anchor.w).min(bounds.w);
        let rows = menu.labels.len() as f32 * ROW;
        let (y, height) = place(menu.anchor, rows + 2.0 * MARGIN, bounds);
        let x = if menu.leads {
            menu.anchor.x
        } else {
            menu.anchor.right() - width
        };
        let x = x.clamp(bounds.x, bounds.right() - width);
        let area = Rect::new(x, y, width, height);

        let mut picked = None;
        let inside = area.inset(MARGIN);
        let scroll = menu.id.part("scroll");
        if opens {
            let chosen = menu.chosen.unwrap_or(0) as f32;
            self.start_scrolled(scroll, inside, (chosen + 0.5) * ROW);
        }
        let entered = self.enter(menu.id, Kind::Menu, "Menu", area);
        let at = menu.at.or(menu.chosen);
        let at = at.map_or(menu.id, |at| menu.id.part(at));
        self.listing
            .iter_mut()
            .for_each(|listing| listing.at = Some(at));
        let shadow = area.inset(-SHADOW);
        let shown = self.ease_from(menu.id.part("shown"), 0.0, 1.0, 0.14, shadow);
        self.faded(shown, |ui| {
            let shape = Shape::Rounded(area, 11.0.into());
            let dark = Color::BLACK.faded(0.45);
            ui.canvas.shadow(shape, SHADOW / 2.0, dark);
            ui.canvas.fill(shape, look.background.mix(look.text, 0.13));
            ui.canvas.outline(shape, 0.5, look.line);
            ui.scroll(scroll, inside, rows, |ui, whole| {
                picked = ui.options(&mut menu, whole);
            });
        });
        self.leave(entered);
        let before = menu.at;
        match &self.event {
            Some(Event::Typed(_) | Event::Key { .. }) => menu.by_pointer = false,
            Some(Event::Moved(_) | Event::Scrolled { .. }) => menu.by_pointer = true,
            _ => {}
        }
        if let Some(Event::Typed(text)) = &self.event {
            let (typed, last) = &menu.typed;
            let names = !typed.is_empty() && self.now() - last <= PAUSE;
            if text == " " && !names {
                picked = menu.at.or(menu.chosen);
            } else {
                menu.look_for(text, self.now());
            }
            self.event = None;
        } else if let Some(Event::Key { key, .. }) = self.event {
            if key == Key::Escape || self.asks_for_menu() {
                // What opened it closes it too.
                self.event = None;
                return None;
            }
            let last = menu.labels.len().saturating_sub(1);
            let at = menu.at.or(menu.chosen);
            match key {
                Key::Enter => picked = at,
                Key::Down => menu.at = Some(at.map_or(0, |at| (at + 1).min(last))),
                Key::Up => menu.at = Some(at.map_or(last, |at| at.saturating_sub(1))),
                _ => {}
            }
            self.event = None;
        }
        if let Some(at) = menu.at.filter(|_| menu.at != before) {
            let top = at as f32 * ROW;
            self.scroll_to(scroll, inside, top, top + ROW);
            self.redraw(area);
        }
        if let Some(option) = picked {
            self.memory.picked = Some((menu.id, option));
            return None;
        }
        keep.then_some(menu)
    }

    /// Draws the options. Returns the one that was clicked.
    fn options(&mut self, menu: &mut Menu, whole: Rect) -> Option<usize> {
        let look = self.look;
        let count = menu.labels.len();
        let mut picked = None;
        for (index, row) in whole.rows(count, 0.0).enumerate() {
            let response = self.interact(menu.id.part(index), row);
            if response.hovered && menu.by_pointer {
                menu.at = Some(index);
            }
            let id = menu.id.part(index);
            if response.clicked || self.wants_press(id) {
                picked = Some(index);
            }
            if self.describes() && self.sees(row) {
                self.describe(id, Kind::Entry, row);
                let chosen = menu.chosen.map(|chosen| chosen == index);
                self.about(id, |part| (part.on, part.keys) = (chosen, true));
                if menu.calls.contains(&index) {
                    self.about(id, |part| part.more = header::WAITS.into());
                }
            }
        }
        if let Some(after) = menu.line {
            let y = whole.y + after as f32 * ROW - 0.25;
            let line = Rect::new(whole.x + 8.0, y, whole.w - 16.0, 0.5);
            self.canvas.rect(line, look.line);
        }
        // The light slides to the option that the pointer or the keyboard is at.
        if let Some(at) = menu.at {
            let at = at as f32;
            let at = self.ease_from(menu.id.part("light"), at, at, 0.1, whole);
            let light = Rect::new(whole.x, whole.y + at * ROW, whole.w, ROW);
            self.exactly(|ui| ui.canvas.rounded(light, 7.0, look.accent));
        }
        for (index, row) in whole.rows(count, 0.0).enumerate() {
            if !self.sees(row) {
                continue;
            }
            let color = if menu.at == Some(index) {
                look.on_accent
            } else {
                look.text
            };
            let mut line = row.inset_xy(8.0, 0.0);
            let mark = line.cut_left(13.0);
            if let Some(icon) = menu.icons.get(index) {
                let mark = mark.centered(13.0, 13.0);
                self.canvas.icon(mark, *icon, look.icons, color);
            } else if menu.chosen == Some(index) {
                let mark = mark.centered(11.0, 11.0);
                self.canvas
                    .icon(mark, Icon::Check, IconStyle::Outlined, color);
            }
            line.cut_left(6.0);
            if let Some(keys) = menu.keys.get(index) {
                let quiet = if menu.at == Some(index) {
                    color
                } else {
                    look.dim
                };
                let style = look.text(12.0).align(Align::Right);
                let style = TextStyle {
                    color: quiet,
                    ..style
                };
                self.silent(|ui| ui.text(line, keys, &style));
            }
            let style = TextStyle {
                color,
                ..look.text(12.0)
            };
            let label = &menu.labels[index];
            self.text(line, label, &style);
            if menu.calls.contains(&index) {
                let end = line.x + self.canvas.measure(label, &style, line.w).w;
                let at = Point::new(end + DOT / 2.0 + 1.0, line.center().y);
                let color = if menu.at == Some(index) {
                    color
                } else {
                    look.warning
                };
                self.canvas.circle(at, 2.75, color);
            }
        }
        picked
    }
}

/// The top and the height of a menu that would like to be `wanted` high. It is
/// below its anchor, or above it if there is more space. A long one can be scrolled,
/// so that it does not hide what it belongs to.
fn place(anchor: Rect, wanted: f32, bounds: Rect) -> (f32, f32) {
    let (above, below) = (anchor.y - 4.0, anchor.bottom() + 4.0);
    let (over, under) = (above - bounds.y, bounds.bottom() - below);
    if wanted <= under || (under >= over && under >= ENOUGH) {
        (below, wanted.min(under))
    } else if wanted <= over || over >= ENOUGH {
        let height = wanted.min(over);
        (above - height, height)
    } else {
        let height = wanted.min(bounds.h);
        (bounds.bottom() - height, height)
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
    fn the_second_button_opens_what_can_be_done() {
        let page = |ui: &mut Ui| {
            let id = Id::new("thing");
            let response = ui.interact(id, Rect::new(0.0, 0.0, 200.0, 40.0));
            let list = || vec![(Icon::Copy, "Copy", 'c'), (Icon::Trash, "Forget", 'f')];
            let picked = ui.actions(id, Rect::default(), &response, list);
            ui.overlays(BOUNDS);
            picked
        };
        let mut bench = Bench::new(200, 160);
        bench.send(Event::Moved(Point::new(50.0, 20.0)), page);
        let pressed = Event::Pressed {
            button: crate::Button::Secondary,
            clicks: 1,
            held: Modifiers::default(),
        };
        assert_eq!(bench.send(pressed, page), None);
        bench.paint(page);
        bench.click(80.0, 24.0 + MARGIN + 1.5 * ROW, page);
        assert_eq!(bench.send(Event::Left, page), Some('f'));
    }

    #[test]
    fn keys_open_what_can_be_done() {
        const THING: Rect = Rect::new(10.0, 0.0, 180.0, 40.0);
        let page = |ui: &mut Ui| {
            let id = Id::new("thing");
            let response = ui.tile(id, THING, 0.0);
            let list = || vec![(Icon::Copy, "Copy", 'c'), (Icon::Trash, "Forget", 'f')];
            let picked = ui.actions(id, THING, &response, list);
            ui.overlays(BOUNDS);
            assert!(!response.clicked);
            picked
        };
        let mut bench = Bench::new(200, 160);
        let mut send = |key, held| {
            let picked = bench.send(Event::Key { key, held }, page);
            let again = std::mem::take(&mut bench.memory.again);
            let picked = picked.or(again.then(|| bench.send(Event::Left, page)).flatten());
            let menu = bench.memory.menu.as_ref();
            (menu.map(|menu| (menu.anchor.y, menu.at)), picked)
        };
        let none = Modifiers::default();
        assert_eq!(send(Key::Menu, none), (None, None), "it is for nothing yet");
        assert_eq!(send(Key::Tab, none), (None, None));
        let shift = Modifiers {
            shift: true,
            ..none
        };
        let control = Modifiers {
            control: true,
            ..none
        };
        let mut shortcuts = vec![(Key::Menu, none), (Key::Function(10), shift)];
        if cfg!(target_os = "macos") {
            shortcuts.push((Key::Enter, control));
        }
        for (key, held) in shortcuts {
            let open = (Some((THING.y, Some(0))), None);
            assert_eq!(send(key, held), open);
            assert_eq!(send(key, held), (None, None), "it closes it too");
            assert_eq!(send(key, held), open);
            send(Key::Down, none);
            assert_eq!(send(Key::Enter, none), (None, Some('f')));
        }
    }

    #[test]
    fn what_is_behind_a_menu_does_not_notice_the_keyboard() {
        let mut behind = Vec::new();
        let mut page = |ui: &mut Ui| {
            ui.menu("size", Rect::new(20.0, 10.0, 100.0, 24.0), &["S", "M"], 0);
            behind.extend(ui.event.clone());
            ui.overlays(BOUNDS);
            ui.event.is_none()
        };
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, &mut page);
        let (key, held) = (Key::Down, Modifiers::default());
        assert!(bench.send(Event::Key { key, held }, &mut page));
        let (dx, dy, exact) = (0.0, -9.0, true);
        bench.send(Event::Scrolled { dx, dy, exact }, &mut page);
        let is_seen = |event: &Event| matches!(event, Event::Key { .. } | Event::Scrolled { .. });
        assert!(!behind.iter().any(is_seen), "{behind:?}");
    }

    #[test]
    fn menus_leave_what_they_belong_to_in_sight() {
        let bounds = Rect::new(0.0, 0.0, 300.0, 400.0);
        let at = |y| Rect::new(20.0, y, 80.0, 20.0);
        assert_eq!(place(at(40.0), 100.0, bounds), (64.0, 100.0));
        assert_eq!(place(at(320.0), 100.0, bounds), (216.0, 100.0), "above");
        assert_eq!(place(at(40.0), 900.0, bounds), (64.0, 336.0), "scrolls");
        assert_eq!(place(at(320.0), 900.0, bounds), (0.0, 316.0));
        // Where neither side is enough, it covers everything.
        let small = Rect { h: 120.0, ..bounds };
        assert_eq!(place(at(50.0), 900.0, small), (0.0, 120.0));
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

    #[test]
    fn the_space_bar_picks_unless_it_is_part_of_a_name() {
        const PLACES: [&str; 3] = ["New Delhi", "New York", "Nice"];
        let page = |ui: &mut Ui| {
            let picked = ui.menu("where", Rect::new(20.0, 10.0, 100.0, 24.0), &PLACES, 2);
            ui.overlays(BOUNDS);
            picked
        };
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, page);
        for letter in ["n", "e", "w", " ", "y"] {
            bench.send(Event::Typed(letter.into()), page);
        }
        bench.now += PAUSE + 0.1;
        bench.send(Event::Typed(" ".into()), page);
        assert_eq!(bench.send(Event::Left, page), Some(1));
        // Right after it opened, it stays with what is chosen.
        bench.click(50.0, 20.0, page);
        assert!(bench.memory.menu.is_some());
        bench.send(Event::Typed(" ".into()), page);
        assert!(bench.memory.menu.is_none());
        assert_eq!(bench.send(Event::Left, page), None);
    }

    #[test]
    fn typing_goes_to_an_option() {
        const LANGUAGES: [&str; 9] = [
            "Arabic", "Basque", "Danish", "English", "Finnish", "French", "German", "Greek",
            "Welsh",
        ];
        let page = |ui: &mut Ui| {
            let picked = ui.menu("to", Rect::new(20.0, 10.0, 100.0, 24.0), &LANGUAGES, 8);
            ui.overlays(BOUNDS);
            picked
        };
        let mut bench = Bench::new(200, 160);
        bench.click(50.0, 20.0, page);
        bench.paint(page);
        // The chosen option is the last one, so it can be seen at the bottom.
        bench.click(60.0, 145.0, page);
        assert_eq!(bench.send(Event::Left, page), None, "it is chosen already");
        bench.click(50.0, 20.0, page);
        bench.send(Event::Moved(Point::new(60.0, 100.0)), page);
        let at = |bench: &Bench| bench.memory.menu.as_ref().and_then(|menu| menu.at);
        for (letter, expected) in [("f", 4), ("r", 5), ("x", 5)] {
            bench.send(Event::Typed(letter.into()), page);
            bench.paint(page);
            assert_eq!(at(&bench), Some(expected), "{letter}");
        }
        bench.now += PAUSE + 0.1;
        bench.send(Event::Typed("G".into()), page);
        assert_eq!(at(&bench), Some(6), "after a pause, it starts anew");
        let (key, held) = (Key::Enter, Modifiers::default());
        bench.send(Event::Key { key, held }, page);
        assert_eq!(bench.send(Event::Left, page), Some(6));
    }
}
