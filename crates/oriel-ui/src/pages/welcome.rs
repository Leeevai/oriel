//! What the panel shows when Oriel starts for the first time.

use crate::{Action, Event, Id, Key, Pointer, State, Ui, View, panel::Panel, widgets::Tone};
use oriel_core::{keys::Chord, settings::OpenOn};
use oriel_draw::{Icon, Rect};

const RADIUS: f32 = 13.0;
/// Width of a switch.
const SWITCH: f32 = 36.0;

/// Height of the page. On a narrow panel, the words need one line more.
pub(super) fn height(state: &State) -> f32 {
    if state.settings.panel.width < 520.0 {
        187.0
    } else {
        174.0
    }
}

pub(super) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    ui.text(
        area.cut_top(24.0 * look.room),
        "Welcome to Oriel",
        &look.bold(17.0),
    );
    let about = "It stays at the top of your screen, and out of your way.";
    ui.text(area.cut_top(18.0 * look.room), about, &look.dim(12.0));
    area.cut_top(9.0);
    let row = area.cut_bottom(28.0);
    area.cut_bottom(11.0);
    let mut cards = area.columns(3, 10.0);
    let mut place = || cards.next().unwrap_or_default();
    let (point, keys, files) = (place(), place(), place());

    let settings = &state.settings;
    let hovers = settings.panel.open_on == OpenOn::Hover;
    let titles = if hovers {
        ["Point up here", "Point here"]
    } else {
        ["Click up here", "Click here"]
    };
    let more = "It opens, and closes when you leave.";
    card(ui, point, Icon::CursorClick, &titles, more);
    if let Some(chord) = Chord::parse(&settings.shortcuts.toggle) {
        let inside = card(
            ui,
            keys,
            Icon::Keyboard,
            &[],
            "Then type to find an app or to calculate.",
        );
        let words = || format!("Or press {}", chord.words());
        ui.says(inside, words, |ui| ui.caps(inside, &chord));
    } else {
        let more = "Choose keys that open it in the settings.";
        card(
            ui,
            keys,
            Icon::Keyboard,
            &["Or press keys", "Or keys"],
            more,
        );
    }
    let more = "They wait on the shelf until you need them.";
    let titles = ["Drop files here", "Drop files"];
    card(ui, files, Icon::Tray, &titles, more);
    finish(ui, row, state, panel);
}

/// Draws a card with the first of its `titles` that fits. Returns the line beside its
/// icon.
fn card(ui: &mut Ui, area: Rect, icon: Icon, titles: &[&str], more: &str) -> Rect {
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut inside = area.inset_xy(13.0, 11.0);
    let mut top = inside.cut_top(20.0);
    // On a narrow panel, the words need all of it.
    if top.w > 110.0 * look.room {
        let mark = top.cut_left(18.0);
        ui.canvas.icon(mark, icon, look.icons, look.accent);
        top.cut_left(8.0);
    }
    let style = look.bold(13.0);
    let title = ui.fitting(titles, &style, top.w);
    if !title.is_empty() {
        ui.text(top, title, &style);
    }
    inside.cut_top(7.0);
    ui.text(inside, more, &look.dim(11.5).lines(3));
    top
}

/// The row at the bottom: what most people decide right away.
fn finish(ui: &mut Ui, mut row: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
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
    let (label, style) = ("Open at login", look.text(12.5));
    let width = SWITCH + 10.0 + ui.canvas.measure(label, &style, row.w).w;
    let mut place = row.cut_left(width.min(row.w));
    // A click on the words counts too.
    let words = ui.interact(Id::new("words of login"), place);
    ui.point_with(&words, Pointer::Hand);
    let on = state.settings.general.launch_at_login;
    let switch = place.cut_left(SWITCH);
    let switched = ui.named(label, "", |ui| ui.switch("opens at login", switch, on));
    if let Some(on) = switched.or(words.clicked.then_some(!on)) {
        let set = Action::Set("general.launch_at_login", on.into());
        panel.actions.push(set);
    }
    place.cut_left(10.0);
    ui.silent(|ui| ui.text(place, label, &style));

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

    const HEIGHT: f32 = 174.0;

    /// Shows the page, and does something with it. Returns the view and what is
    /// asked for then.
    fn after(act: impl FnOnce(&mut Bench, &mut dyn FnMut(&mut Ui))) -> (View, Vec<Action>) {
        let screen = Screen {
            size: Size {
                w: 504.0,
                h: HEIGHT,
            },
            scale: 1.0,
            notch: None,
        };
        let state = State::new(Settings::default(), screen);
        assert_eq!(height(&state), HEIGHT);
        let mut panel = Panel::new(&state);
        panel.view = View::Welcome;
        let area = Rect::new(0.0, 0.0, 504.0, HEIGHT);
        let mut bench = Bench::new(504, HEIGHT as usize);
        act(&mut bench, &mut |ui| draw(ui, area, &state, &mut panel));
        (panel.view, panel.actions)
    }

    fn click(x: f32) -> (View, Vec<Action>) {
        after(|bench, page| bench.click(x, HEIGHT - 14.0, page))
    }

    #[test]
    fn it_leads_to_the_first_page_and_the_settings() {
        let first = View::Page(Settings::default().panel.pages[0]);
        assert_eq!(click(490.0).0, first);
        assert_eq!(click(400.0).0, View::Settings);
        let key = Event::Key {
            key: Key::Enter,
            held: crate::Modifiers::default(),
        };
        let enter = |bench: &mut Bench, page: &mut dyn FnMut(&mut Ui)| bench.send(key, page);
        assert_eq!(after(enter).0, first);
    }

    #[test]
    fn the_words_beside_the_switch_belong_to_it() {
        for x in [18.0, 80.0] {
            let login = Action::Set("general.launch_at_login", true.into());
            assert_eq!(click(x), (View::Welcome, vec![login]), "{x}");
        }
        assert_eq!(click(200.0), (View::Welcome, Vec::new()));
    }
}
