//! Writing things down.

use super::{Local, files};
use crate::{
    Action, Event, Id, Key, State, Ui,
    panel::Panel,
    widgets::{Field, Tone},
};
use oriel_core::{format, notes::Note};
use oriel_draw::{Icon, Rect, TextStyle};

pub(crate) const HEIGHT: f32 = 236.0;
const FIELD: &str = "note";
const ROW: f32 = 42.0;
/// How long the button to delete a note waits for a second click, in seconds.
const SURE: f64 = 3.0;

/// The note that is shown, with the text as it is typed.
#[derive(Default)]
pub(crate) struct Draft {
    file: String,
    text: String,
    /// Until when a second click deletes it.
    goes_until: f64,
}

impl Draft {
    fn of(note: &Note) -> Self {
        Self {
            file: note.file.clone(),
            text: note.text.clone(),
            goes_until: 0.0,
        }
    }

    fn new(state: &State) -> Self {
        // Not every system allows colons in the names of files.
        let minute = state.time.strftime("%Y-%m-%d %H.%M").to_string();
        Self {
            file: state.notes.new_file(&minute),
            ..Self::default()
        }
    }
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    follow(ui, state, &mut panel.local);
    press_keys(ui, state, &mut panel.local);
    let side = area.cut_left((area.w * 0.34).clamp(120.0, 180.0));
    area.cut_left(10.0);
    list(ui, side, state, panel);
    write(ui, area, state, panel);
}

/// Shows the note that was changed last, unless someone chose another one.
fn follow(ui: &mut Ui, state: &State, local: &mut Local) {
    if !ui.is_editing(FIELD) {
        let draft = &mut local.note;
        let same = state.notes.get(&draft.file);
        match same.or_else(|| state.notes.iter().next()) {
            Some(note) if draft.file != note.file || draft.text != note.text => {
                *draft = Draft::of(note);
            }
            Some(_) => {}
            None => *draft = Draft::new(state),
        }
    }
    // Whoever comes with the keyboard goes on writing, once the notes are read.
    if state.notes.are_known() && std::mem::take(&mut local.starts_search) {
        ui.edit(FIELD, &local.note.text);
    }
}

/// Begins with an empty note.
fn begin(ui: &mut Ui, state: &State, local: &mut Local) {
    local.note = Draft::new(state);
    ui.edit(FIELD, "");
    ui.redraw_everything();
}

fn press_keys(ui: &mut Ui, state: &State, local: &mut Local) {
    if ui.writes() && !ui.is_editing(FIELD) {
        ui.edit(FIELD, &local.note.text);
    }
    let new = |event: &mut Event| match event {
        Event::Key { key, held } => *key == Key::Character('n') && held.shortcut(),
        _ => false,
    };
    if ui.event.take_if(new).is_some() {
        begin(ui, state, local);
    }
}

/// The notes there are, below how many that is and a button for a new one.
fn list(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let mut top = area.cut_top(26.0);
    area.cut_top(4.0);
    let place = top.cut_right(30.0);
    let response = ui.icon_button("new note", place, Icon::NotePencil, 16.0, false);
    ui.tip(&response, place, "New note");
    if response.clicked {
        begin(ui, state, &mut panel.local);
    }
    let count = match state.notes.iter().len() {
        0 => "No notes yet".into(),
        1 => "1 note".into(),
        count => format!("{count} notes"),
    };
    top.cut_left(9.0);
    let style = ui.look.dim(11.0).digits();
    ui.text(top, &count, &style);
    let file = panel.local.note.file.clone();
    // One that has just begun is in the list before it says anything.
    let fresh = state.notes.get(&file).is_none().then(|| Note {
        file: file.clone(),
        text: String::new(),
        changed: state.unix,
    });
    let notes: Vec<&Note> = fresh.iter().chain(state.notes.iter()).collect();
    let height = notes.len() as f32 * ROW;
    ui.scroll("notes", area, height, |ui, full| {
        let place = |top: f32| Rect::new(full.x, full.y + top, full.w, ROW);
        if let Some(at) = notes.iter().position(|note| note.file == file) {
            let light = place(ui.ease(Id::new("note light"), at as f32 * ROW, full));
            let color = ui.look.fill_strong;
            ui.exactly(|ui| {
                ui.canvas.rounded(light.inset_xy(0.0, 1.0), 9.0, color);
            });
        }
        for (index, note) in notes.iter().enumerate() {
            let top = index as f32 * ROW;
            if ui.sees(place(top)) {
                let id = Id::new(("note place", &note.file));
                let row = place(ui.ease(id, top, full));
                let is_fresh = index == 0 && fresh.is_some();
                draw_row(ui, row, note, is_fresh, state, panel);
            }
        }
    });
}

fn draw_row(ui: &mut Ui, row: Rect, note: &Note, fresh: bool, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = Id::new(("note", &note.file));
    let response = ui.tile(id, row.inset_xy(0.0, 1.0), 9.0);
    if response.clicked && note.file != panel.local.note.file {
        panel.local.note = Draft::of(note);
        ui.memory.editing = None;
        ui.redraw_everything();
    }
    let (title, when, more) = if fresh {
        ("New note", String::new(), "Nothing written yet")
    } else {
        let done = ui.actions(id, row, &response, || things_to_do(note));
        panel.actions.extend(done);
        let when = format::ago(note.changed, state.unix);
        (note.title(), when, note.more())
    };
    let mut lines = row.inset_xy(9.0, 5.0);
    ui.text(lines.cut_top(17.0), title, &look.bold(12.0));
    let style = look.dim(10.5);
    if !when.is_empty() {
        let width = ui.canvas.measure(&when, &style, lines.w).w;
        ui.text(lines.cut_left(width + 1.0), &when, &style);
        lines.cut_left(6.0);
    }
    let faint = TextStyle {
        color: look.faint,
        ..style
    };
    ui.text(lines, more, &faint);
}

/// What the second button offers for a note.
fn things_to_do(note: &Note) -> Vec<(Icon, &'static str, Action)> {
    let file = || note.file.clone();
    vec![
        (Icon::Copy, "Copy the text", Action::Copy(note.text.clone())),
        (Icon::ArrowSquareOut, "Open", Action::OpenNote(file())),
        (Icon::FolderOpen, files::REVEAL, Action::RevealNote(file())),
        (Icon::Trash, "Delete", Action::DeleteNote(file())),
    ]
}

/// The text of the note, with a line below that says something about it.
fn write(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let mut below = area.cut_bottom(22.0);
    area.cut_bottom(4.0);
    let field = Field {
        hint: "Write something down",
        lines: true,
        marks: state.settings.notes.marks,
        size: state.settings.notes.size,
        ..Field::default()
    };
    let draft = &mut panel.local.note;
    let edited = ui.field(FIELD, area, &draft.text, field);
    if let Some(text) = edited.text {
        draft.text.clone_from(&text);
        let file = draft.file.clone();
        panel.actions.push(Action::WriteNote { file, text });
        ui.redraw_everything();
    }
    let Some(note) = state.notes.get(&draft.file) else {
        return;
    };
    let sure = ui.now() < draft.goes_until;
    if sure {
        ui.redraw_at(draft.goes_until, below);
        let label = "Move to the trash";
        let place = below.cut_right(ui.button_width(label));
        if ui.button("delete note", place, label, Tone::Danger) {
            panel.actions.push(Action::DeleteNote(note.file.clone()));
            draft.goes_until = 0.0;
            ui.memory.editing = None;
        }
    } else {
        let place = below.cut_right(24.0);
        let response = ui.icon_button("ask to delete", place, Icon::Trash, 14.0, false);
        ui.tip(&response, place, "Delete");
        if response.clicked {
            draft.goes_until = ui.now() + SURE;
            ui.redraw_everything();
        }
        let place = below.cut_right(24.0);
        if ui.copy_button("copy note", place, 14.0) {
            panel.actions.push(Action::Copy(note.text.clone()));
        }
    }
    below.cut_left(10.0);
    let style = ui.look.dim(11.0).digits();
    ui.text(below, &about(note, state), &style);
    // What it says about the time is right for a minute.
    ui.redraw_at(ui.now() + 60.0, below);
}

/// How long a note is, and when it was changed.
fn about(note: &Note, state: &State) -> String {
    let when = match format::ago(note.changed, state.unix).as_str() {
        "now" => "changed just now".into(),
        ago => format!("changed {ago}"),
    };
    if !state.settings.notes.words {
        return when;
    }
    match note.words() {
        1 => format!("1 word, {when}"),
        count => format!("{count} words, {when}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modifiers, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 504.0, HEIGHT);

    struct Desk {
        bench: Bench,
        state: State,
        panel: Panel,
        /// What was asked for that the notes themselves cannot do.
        asked: Vec<Action>,
    }

    impl Desk {
        fn new(texts: &[&str]) -> Self {
            let screen = Screen {
                size: Size { w: 800.0, h: 600.0 },
                scale: 1.0,
                notch: None,
            };
            let mut state = State::new(Settings::default(), screen);
            let notes = texts.iter().enumerate().map(|(index, text)| Note {
                file: format!("{index}.md"),
                text: (*text).into(),
                changed: index as u64,
            });
            state.notes.take_in(notes.collect());
            let panel = Panel::new(&state);
            Self {
                bench: Bench::new(504, 236),
                state,
                panel,
                asked: Vec::new(),
            }
        }

        /// Does what the program would do with the notes.
        fn obey(&mut self) {
            for action in std::mem::take(&mut self.panel.actions) {
                match action {
                    Action::WriteNote { file, text } => self.state.notes.write(&file, text, 9),
                    Action::DeleteNote(file) => _ = self.state.notes.remove(&file),
                    other => self.asked.push(other),
                }
            }
        }

        fn send(&mut self, event: Event) {
            let (state, panel) = (&self.state, &mut self.panel);
            self.bench.send(event, |ui| draw(ui, AREA, state, panel));
            self.obey();
        }

        fn press(&mut self, key: Key, held: Modifiers) {
            self.send(Event::Key { key, held });
        }

        fn click(&mut self, x: f32, y: f32) {
            let (state, panel) = (&self.state, &mut self.panel);
            self.bench.click(x, y, |ui| draw(ui, AREA, state, panel));
            self.obey();
        }

        fn texts(&self) -> Vec<&str> {
            self.state
                .notes
                .iter()
                .map(|note| note.text.as_str())
                .collect()
        }
    }

    #[test]
    fn typing_goes_on_with_the_last_note() {
        let mut desk = Desk::new(&["first", "last"]);
        desk.send(Event::Typed(" one".into()));
        assert_eq!(desk.texts(), ["last one", "first"]);
        // Clicking on another one shows it.
        desk.click(40.0, 94.0);
        assert_eq!(desk.panel.local.note.text, "first");
        desk.send(Event::Typed("!".into()));
        assert_eq!(desk.texts(), ["first!", "last one"]);
    }

    #[test]
    fn a_note_can_be_written_with_every_keyboard() {
        let mut desk = Desk::new(&["last"]);
        // Some letters are composed first.
        desk.send(Event::Composing("ka".into()));
        desk.send(Event::Typed("か".into()));
        assert_eq!(desk.texts(), ["lastか"]);
        desk.press(Key::Escape, Modifiers::default());
        // The first thing that the Tab key goes to is the button for a new one.
        desk.press(Key::Tab, Modifiers::default());
        desk.send(Event::Typed(" ".into()));
        for letter in ["a", " ", "b"] {
            desk.send(Event::Typed(letter.into()));
        }
        assert_eq!(desk.panel.local.note.text, "a b");
        assert!(desk.texts().contains(&"lastか"), "that is another one");
    }

    #[test]
    fn boxes_are_ticked_with_the_keyboard() {
        let mut desk = Desk::new(&["- [ ] bread\n- [ ] milk"]);
        // They come after the button for a new note, the note in the list and its text.
        for _ in 0..5 {
            desk.press(Key::Tab, Modifiers::default());
        }
        desk.send(Event::Typed(" ".into()));
        assert_eq!(desk.texts(), ["- [ ] bread\n- [x] milk"]);
    }

    #[test]
    fn a_new_note_is_kept_once_it_says_something() {
        let mut desk = Desk::new(&["old"]);
        desk.state.time = jiff::civil::date(2026, 9, 4).at(9, 5, 40, 0);
        desk.click(155.0, 13.0);
        assert_eq!(desk.texts(), ["old"]);
        desk.send(Event::Typed("new".into()));
        assert_eq!(desk.texts(), ["new", "old"]);
        assert_eq!(
            desk.state.notes.iter().next().unwrap().file,
            "2026-09-04 09.05.md"
        );
        let held = Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        };
        desk.press(Key::Character('n'), held);
        desk.send(Event::Typed("newer".into()));
        assert_eq!(desk.texts().len(), 3);
        assert_eq!(desk.panel.local.note.file, "2026-09-04 09.05 2.md");
        // Nothing is left of one that was never written.
        desk.press(Key::Character('n'), held);
        desk.press(Key::Escape, Modifiers::default());
        desk.send(Event::Left);
        assert_eq!(desk.texts().len(), 3);
        assert!(!desk.panel.local.note.text.is_empty());
    }

    #[test]
    fn deleting_takes_a_second_click() {
        let mut desk = Desk::new(&["first", "last"]);
        let (x, y) = (AREA.right() - 12.0, AREA.bottom() - 11.0);
        desk.click(x, y);
        assert_eq!(desk.texts(), ["last", "first"]);
        desk.click(x, y);
        assert_eq!(desk.texts(), ["first"]);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "first");
        desk.click(x - 24.0, y);
        assert_eq!(desk.asked, [Action::Copy("first".into())]);
    }

    #[test]
    fn a_note_that_was_changed_elsewhere_is_shown_as_it_is_now() {
        let mut desk = Desk::new(&["old"]);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "old");
        let note = |text: &str| Note {
            file: "0.md".into(),
            text: text.into(),
            changed: 5,
        };
        desk.state.notes.take_in(vec![note("new")]);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "new");
        // But not while someone writes in it.
        desk.send(Event::Typed("er".into()));
        desk.state.notes.take_unsaved();
        desk.state.notes.take_in(vec![note("other")]);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "newer");
    }

    #[test]
    fn the_line_below_counts_words() {
        let mut desk = Desk::new(&["one two"]);
        desk.state.unix = 100_000;
        let note = desk.state.notes.iter().next().unwrap().clone();
        assert_eq!(about(&note, &desk.state), "2 words, changed 1 min ago");
        desk.state.settings.notes.words = false;
        desk.state.unix = 0;
        assert_eq!(about(&note, &desk.state), "changed just now");
    }
}
