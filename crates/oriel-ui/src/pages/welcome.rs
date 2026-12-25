//! What the panel shows when Oriel starts for the first time.

use crate::{Action, Event, Id, Key, Pointer, State, Ui, View, panel::Panel, widgets::Tone};
use oriel_core::settings::OpenOn;
use oriel_draw::{Icon, Rect};

/// Height of the lines at the top.
const HEAD: f32 = 52.0;
/// Height of something that Oriel does, or that can be chosen.
const ROW: f32 = 37.0;
/// Height of the buttons, with some room above them.
const FINISH: f32 = 37.0;
/// How many rows there are.
const ROWS: usize = 5;
/// Width of a switch.
const SWITCH: f32 = 36.0;
/// The most room for keys.
const KEYS: f32 = 132.0;

/// Height of the page. It is there only once, and all of it has to be seen, so the height
/// that somebody chose does not count.
pub(super) fn height(room: f32) -> f32 {
    ((HEAD + ROWS as f32 * ROW + FINISH) * room).round()
}

pub(super) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let mut head = area.cut_top(HEAD * look.room);
    let title = head.cut_top(24.0 * look.room);
    ui.text(title, "Welcome to Oriel", &look.bold(17.0));
    let about = [
        "It stays at the top of your screen, and out of your way.",
        "It stays out of your way.",
    ];
    let style = look.dim(12.0);
    let about = ui.fitting(&about, &style, head.w);
    ui.text(head.cut_top(18.0 * look.room), about, &style);
    let buttons = area.cut_bottom(28.0);
    area.cut_bottom(FINISH * look.room - 28.0);
    let height = ROW * look.room;
    ui.scroll("welcome", area, ROWS as f32 * height, |ui, mut full| {
        let hovers = state.settings.panel.open_on == OpenOn::Hover;
        let point = Thing {
            icon: Icon::CursorClick,
            titles: if hovers {
                &["Point up here"]
            } else {
                &["Click up here"]
            },
            more: &[
                "It opens, and closes when you leave.",
                "It closes when you leave.",
                "It opens.",
            ],
        };
        explain(ui, full.cut_top(height), &point);
        let toggle = Thing {
            icon: Icon::Keyboard,
            titles: &["Open the panel", "Panel"],
            more: &[
                "Then type to find an app or to calculate.",
                "Then type to find an app.",
                "Then type.",
                "",
            ],
        };
        let key = "shortcuts.toggle";
        keys(ui, full.cut_top(height), &toggle, key, state, panel);
        let clipboard = Thing {
            icon: Icon::ClipboardText,
            titles: &["Open the clipboard", "Clipboard", "Copies"],
            more: &["Everything you copied is there.", "Your copies", ""],
        };
        let key = "shortcuts.clipboard";
        keys(ui, full.cut_top(height), &clipboard, key, state, panel);
        let files = Thing {
            icon: Icon::Tray,
            titles: &["Drop files here"],
            more: &[
                "They wait on the shelf until you need them.",
                "They wait until you need them.",
                "They wait on the shelf.",
            ],
        };
        explain(ui, full.cut_top(height), &files);
        login(ui, full.cut_top(height), state, panel);
    });
    finish(ui, buttons, state, panel);
}

/// Something to know or to choose. The first of the `titles` and of `more` that fits is
/// shown, and an empty one says nothing.
struct Thing<'a> {
    icon: Icon,
    titles: &'a [&'a str],
    more: &'a [&'a str],
}

/// A row that only says something.
fn explain(ui: &mut Ui, area: Rect, thing: &Thing) {
    let words = || format!("{}. {}", thing.titles[0], thing.more[0]);
    ui.says(area, words, |ui| row(ui, area, thing, 0.0));
}

/// Draws a row, and returns the place at its right end for something that is `room` wide.
fn row(ui: &mut Ui, mut area: Rect, thing: &Thing, room: f32) -> Rect {
    let look = ui.look;
    let mark = area.cut_left(20.0).centered(18.0, 18.0);
    ui.canvas.icon(mark, thing.icon, look.icons, look.accent);
    area.cut_left(12.0);
    let place = area.cut_right(room);
    if room > 0.0 {
        area.cut_right(8.0);
    }
    let (style, small) = (look.text(12.5).weight(550), look.dim(11.5));
    let title = ui.fitting(thing.titles, &style, area.w);
    let more = ui.fitting(thing.more, &small, area.w);
    let height = if more.is_empty() { 17.0 } else { 33.0 };
    let mut lines = area.centered(area.w, height * look.room);
    ui.text(lines.cut_top(17.0 * look.room), title, &style);
    if !more.is_empty() {
        ui.text(lines, more, &small);
    }
    place
}

/// A row with a shortcut, which can be changed here.
fn keys(
    ui: &mut Ui,
    area: Rect,
    thing: &Thing,
    key: &'static str,
    state: &State,
    panel: &mut Panel,
) {
    let place = ui.silent(|ui| row(ui, area, thing, KEYS.min(area.w * 0.46)));
    let shortcuts = &state.settings.shortcuts;
    let keys = match key {
        "shortcuts.toggle" => &shortcuts.toggle,
        _ => &shortcuts.clipboard,
    };
    let taken = state.taken_keys.contains(keys);
    let place = place.centered(place.w, 25.0);
    let keys = ui.named(thing.titles[0], thing.more[0], |ui| {
        ui.shortcut(key, place, keys, taken)
    });
    if let Some(keys) = keys {
        panel.actions.push(Action::Set(key, keys.into()));
    }
}

/// What most people decide right away.
fn login(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    // A click on the words counts too.
    let words = ui.interact(Id::new("words of login"), area);
    ui.point_with(&words, Pointer::Hand);
    let thing = Thing {
        icon: Icon::Power,
        titles: &["Open at login"],
        more: &[
            "Oriel is there when your computer starts.",
            "When your computer starts.",
            "With your computer.",
            "",
        ],
    };
    let place = ui.silent(|ui| row(ui, area, &thing, SWITCH));
    let on = state.settings.general.launch_at_login;
    let switched = ui.named(thing.titles[0], thing.more[0], |ui| {
        ui.switch("opens at login", place, on)
    });
    if let Some(on) = switched.or(words.clicked.then_some(!on)) {
        let set = Action::Set("general.launch_at_login", on.into());
        panel.actions.push(set);
    }
}

/// The buttons at the bottom.
fn finish(ui: &mut Ui, mut row: Rect, state: &State, panel: &mut Panel) {
    for (id, label, tone, view) in [
        ("begin", "Begin", Tone::Accent, View::first(state)),
        ("look around", "Settings", Tone::Plain, View::Settings),
    ] {
        let width = ui.button_width(label);
        if ui.button(Id::new(id), row.cut_right(width), label, tone) {
            panel.turn_to(ui, state, view);
        }
        row.cut_right(8.0);
    }
    // Enter goes on, unless Tab went to something else.
    let enters = |event: &mut Event| {
        matches!(
            event,
            Event::Key {
                key: Key::Enter,
                ..
            }
        )
    };
    if ui.memory.focus.is_none() && ui.event.take_if(enters).is_some() {
        panel.turn_to(ui, state, View::first(state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const WIDTH: f32 = 504.0;
    const HEIGHT: f32 = 274.0;

    /// Shows the page, and does something with it. Returns the view and what is
    /// asked for then.
    fn after(act: impl FnOnce(&mut Bench, &mut dyn FnMut(&mut Ui))) -> (View, Vec<Action>) {
        let screen = Screen {
            size: Size {
                w: WIDTH,
                h: HEIGHT,
            },
            scale: 1.0,
            notch: None,
        };
        let state = State::new(Settings::default(), screen);
        assert_eq!(height(1.0), HEIGHT);
        let mut panel = Panel::new(&state);
        panel.view = View::Welcome;
        let area = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let mut bench = Bench::new(WIDTH as usize, HEIGHT as usize);
        act(&mut bench, &mut |ui| draw(ui, area, &state, &mut panel));
        (panel.view, panel.actions)
    }

    fn click(x: f32, y: f32) -> (View, Vec<Action>) {
        after(|bench, page| bench.click(x, y, page))
    }

    /// The middle of a row.
    fn middle(row: usize) -> f32 {
        HEAD + (row as f32 + 0.5) * ROW
    }

    fn press(key: Key, held: crate::Modifiers) -> Event {
        Event::Key { key, held }
    }

    #[test]
    fn it_leads_to_the_first_page_and_the_settings() {
        let first = View::Page(Settings::default().panel.pages[0]);
        assert_eq!(click(490.0, HEIGHT - 14.0).0, first);
        assert_eq!(click(400.0, HEIGHT - 14.0).0, View::Settings);
        let key = press(Key::Enter, crate::Modifiers::default());
        let enter = |bench: &mut Bench, page: &mut dyn FnMut(&mut Ui)| bench.send(key, page);
        assert_eq!(after(enter).0, first);
    }

    #[test]
    fn the_words_beside_the_switch_belong_to_it() {
        for x in [18.0, 80.0, 490.0] {
            let login = Action::Set("general.launch_at_login", true.into());
            assert_eq!(click(x, middle(4)), (View::Welcome, vec![login]), "{x}");
        }
    }

    #[test]
    fn what_only_explains_does_nothing() {
        for row in [0, 3] {
            for x in [18.0, 80.0, 490.0] {
                let nothing = (View::Welcome, Vec::new());
                assert_eq!(click(x, middle(row)), nothing, "{row} {x}");
            }
        }
    }

    #[test]
    fn both_shortcuts_can_be_changed() {
        let held = crate::Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        };
        for (row, key) in [(1, "shortcuts.toggle"), (2, "shortcuts.clipboard")] {
            let (view, actions) = after(|bench, page| {
                bench.click(WIDTH - 20.0, middle(row), &mut *page);
                bench.send(press(Key::Character('k'), held), page);
            });
            assert_eq!(view, View::Welcome);
            assert_eq!(actions, [Action::Set(key, "Alt+Shift+K".into())]);
        }
    }

    #[test]
    fn enter_does_not_go_on_while_keys_are_recorded() {
        let (view, actions) = after(|bench, page| {
            bench.click(WIDTH - 20.0, middle(1), &mut *page);
            bench.send(press(Key::Enter, crate::Modifiers::default()), page);
        });
        assert_eq!((view, actions), (View::Welcome, Vec::new()));
    }
}
