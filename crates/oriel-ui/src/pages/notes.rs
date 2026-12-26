//! Writing things down.

use super::{Local, files};
use crate::{
    Action, Event, Id, Key, State, Ui,
    panel::Panel,
    widgets::{Field, Tone},
};
use oriel_core::{
    format,
    notes::{self, Note},
};
use oriel_draw::{Icon, Rect, TextStyle};

pub(crate) const HEIGHT: f32 = 236.0;
const FIELD: &str = "note";
/// The list of notes.
const LIST: &str = "notes";
const ROW: f32 = 42.0;
/// The row above the list, or above a note that has no list beside it.
const TOP: f32 = 26.0;
/// The space between that and what is below.
const UNDER: f32 = 4.0;
/// How wide the page has to be for the list beside the note.
const BESIDE: f32 = 340.0;
/// How long going from one to the other takes, in seconds.
const TURN: f32 = 0.2;
/// How long the button to delete a note waits for a second click, in seconds.
const SURE: f64 = 3.0;

/// The note that is shown, with the text as it is typed.
#[derive(Default)]
pub(crate) struct Draft {
    file: String,
    text: String,
    /// How many words that has, once somebody asked.
    words: Option<usize>,
    /// Until when a second click deletes it.
    goes_until: f64,
}

impl Draft {
    fn of(note: &Note) -> Self {
        Self {
            file: note.file.clone(),
            text: note.text.clone(),
            ..Self::default()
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
    if super::width(state) < BESIDE {
        one_of_both(ui, area, state, panel);
        return;
    }
    let side = area.cut_left((area.w * 0.34).clamp(120.0, 180.0));
    area.cut_left(10.0);
    list(ui, side, state, panel);
    let mut below = area.cut_bottom(22.0);
    area.cut_bottom(UNDER);
    write(ui, area, state, panel);
    below.cut_left(10.0);
    tools(ui, below, state, panel);
}

/// The note or the list, where there is no room for both.
fn one_of_both(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    // Whoever writes sees what.
    panel.local.lists_notes &= !ui.is_editing(FIELD);
    let lists = panel.local.lists_notes;
    let target = f32::from(lists);
    let listed = ui.ease_from(Id::new("list of notes"), target, target, TURN, area);
    let there = if lists { listed } else { 1.0 - listed };
    // The one that leaves is quicker, so that the two do not get in each other's way.
    let left = (1.0 - there * 2.2).max(0.0);
    if ui.is_painting() && left > 0.0 {
        slide(ui, area, !lists, left, state, panel);
    }
    slide(ui, area, lists, there, state, panel);
    if panel.local.lists_notes && !lists && !ui.is_painting() {
        // The keyboard may have gone to a note in it.
        list(ui, area, state, panel);
    }
}

/// Shows the list or the note, of which only a `share` is there. The list is at the left.
fn slide(ui: &mut Ui, area: Rect, lists: bool, share: f32, state: &State, panel: &mut Panel) {
    let side = if lists { -30.0 } else { 30.0 };
    let saved = ui.canvas.save();
    ui.canvas.shift((1.0 - share) * side, 0.0);
    ui.faded(share, |ui| {
        if lists {
            list(ui, area, state, panel);
        } else {
            alone(ui, area, state, panel);
        }
    });
    ui.canvas.restore(saved);
}

/// The note without a list beside it, below the way back to that.
fn alone(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let mut top = area.cut_top(TOP);
    area.cut_top(UNDER);
    back(ui, &mut top, area, state, &mut panel.local);
    write(ui, area, state, panel);
    new_button(ui, &mut top, state, &mut panel.local);
    top.cut_left(8.0);
    tools(ui, top, state, panel);
}

/// The button that leads to the list, which has its rows in `area` then.
fn back(ui: &mut Ui, row: &mut Rect, area: Rect, state: &State, local: &mut Local) {
    let (look, label) = (ui.look, "Notes");
    let style = look.bold(12.0);
    let width = ui.canvas.measure(label, &style, f32::MAX).w.ceil();
    let place = row.cut_left(width + 29.0);
    ui.canvas.rounded(place, 9.0, look.fill);
    let response = ui.tile(Id::new("list the notes"), place, 9.0);
    let mut inside = place.inset_xy(8.0, 0.0);
    let arrow = inside.cut_left(9.0).centered(10.0, 10.0);
    ui.canvas
        .icon(arrow, Icon::CaretLeft, look.icons, look.text);
    inside.cut_left(3.0);
    ui.text(inside, label, &style);
    if !response.clicked {
        return;
    }
    local.lists_notes = true;
    ui.memory.editing = None;
    let file = &local.note.file;
    let at = state.notes.iter().position(|note| note.file == *file);
    let height = row_height(ui);
    let top = at.unwrap_or(0) as f32 * height;
    ui.scroll_to(LIST, area, top, top + height);
    // The keyboard goes on from the note that was shown.
    ui.go_along(row_id(file));
    ui.redraw_everything();
}

/// How high a note is in the list. Larger text needs more.
fn row_height(ui: &Ui) -> f32 {
    (ROW * ui.look.type_scale.max(1.0)).round()
}

fn row_id(file: &str) -> Id {
    Id::new(("note", file))
}

/// The button for a new note, at the right end of a row.
fn new_button(ui: &mut Ui, row: &mut Rect, state: &State, local: &mut Local) {
    let place = row.cut_right(30.0);
    let response = ui.icon_button("new note", place, Icon::NotePencil, 16.0, false);
    ui.tip(&response, place, "New note");
    if response.clicked {
        begin(ui, state, local);
    }
}

/// Shows the note that was changed last, unless someone chose another one.
fn follow(ui: &mut Ui, state: &State, local: &mut Local) {
    let edits = ui.is_editing(FIELD);
    let draft = &mut local.note;
    let same = state.notes.get(&draft.file);
    // One that somebody has just begun is no file yet.
    let begins = edits && same.is_none() && draft.text.is_empty();
    // The files may be read when the cursor is there already. Whoever types then goes on
    // from what they say now.
    if ui.is_untouched(FIELD) && !begins {
        let old = (draft.file.clone(), draft.text.clone());
        match same.or_else(|| state.notes.iter().next()) {
            Some(note) if draft.file != note.file || draft.text != note.text => {
                *draft = Draft::of(note);
            }
            Some(_) => {}
            None => *draft = Draft::new(state),
        }
        if edits && old != (draft.file.clone(), draft.text.clone()) {
            ui.edit(FIELD, &draft.text);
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
    let mut top = area.cut_top(TOP);
    area.cut_top(UNDER);
    new_button(ui, &mut top, state, &mut panel.local);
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
    walk(ui, area, &notes);
    let height = row_height(ui);
    ui.scroll(LIST, area, notes.len() as f32 * height, |ui, full| {
        let place = |top: f32| Rect::new(full.x, full.y + top, full.w, height);
        if let Some(at) = notes.iter().position(|note| note.file == file) {
            let light = place(ui.ease(Id::new("note light"), at as f32 * height, full));
            let color = ui.look.fill_strong;
            ui.exactly(|ui| {
                ui.canvas.rounded(light.inset_xy(0.0, 1.0), 9.0, color);
            });
        }
        for (index, note) in notes.iter().enumerate() {
            let top = index as f32 * height;
            if ui.sees(place(top)) {
                let id = Id::new(("note place", &note.file));
                let row = place(ui.ease(id, top, full));
                let is_fresh = index == 0 && fresh.is_some();
                draw_row(ui, row, note, is_fresh, state, panel);
            }
        }
    });
}

/// The arrow keys go from the note that the Tab key went to on to the others.
fn walk(ui: &mut Ui, area: Rect, notes: &[&Note]) {
    let tabbed = ui.memory.tabbed();
    let at = notes
        .iter()
        .position(|note| tabbed == Some(row_id(&note.file)));
    let next = match (at, &ui.event) {
        (Some(at), Some(Event::Key { key: Key::Up, .. })) => at.saturating_sub(1),
        (Some(at), Some(Event::Key { key: Key::Down, .. })) => (at + 1).min(notes.len() - 1),
        _ => return,
    };
    ui.go_along(row_id(&notes[next].file));
    let height = row_height(ui);
    let top = next as f32 * height;
    ui.scroll_to(LIST, area, top, top + height);
    ui.event = None;
    ui.redraw(area);
}

fn draw_row(ui: &mut Ui, row: Rect, note: &Note, fresh: bool, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = row_id(&note.file);
    let response = ui.tile(id, row.inset_xy(0.0, 1.0), 9.0);
    ui.row(&response, note.file == panel.local.note.file);
    if response.clicked {
        let local = &mut panel.local;
        if note.file != local.note.file {
            local.note = Draft::of(note);
            ui.memory.editing = None;
        }
        if std::mem::take(&mut local.lists_notes) && response.focused {
            // There is nothing else to do with it for the keyboard.
            ui.edit(FIELD, &local.note.text);
        }
        ui.redraw_everything();
    }
    let (title, when, more) = if fresh {
        let (title, more) = ("New note", "Nothing written yet");
        (title.into(), String::new(), more.into())
    } else {
        let done = ui.actions(id, row, &response, || things_to_do(note));
        panel.actions.extend(done);
        let when = format::ago(note.changed, state.unix);
        (note.title(), when, note.more())
    };
    let mut lines = row.inset_xy(9.0, 5.0);
    ui.text(lines.cut_top(lines.h * 0.53), &title, &look.bold(12.0));
    let style = look.dim(10.5);
    if !when.is_empty() {
        let width = ui.canvas.measure(&when, &style, lines.w).w;
        let place = lines.cut_left(width + 1.0);
        ui.later(|ui| ui.text(place, &when, &style));
        lines.cut_left(6.0);
    }
    let faint = TextStyle {
        color: look.faint,
        ..style
    };
    ui.text(lines, &more, &faint);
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

/// The text of the note.
fn write(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let field = Field {
        hint: "Write something down",
        lines: true,
        marks: state.settings.notes.marks,
        size: state.settings.notes.size,
        ..Field::default()
    };
    let draft = &mut panel.local.note;
    let edited = ui.field(FIELD, area, &draft.text, field);
    panel.actions.extend(edited.link.map(Action::OpenLink));
    if let Some(text) = edited.text {
        draft.text.clone_from(&text);
        draft.words = None;
        let file = draft.file.clone();
        panel.actions.push(Action::WriteNote { file, text });
        ui.redraw_everything();
    }
}

/// What there is to say about the note, and to do with it.
fn tools(ui: &mut Ui, mut row: Rect, state: &State, panel: &mut Panel) {
    let draft = &mut panel.local.note;
    let Some(note) = state.notes.get(&draft.file) else {
        return;
    };
    let sure = ui.now() < draft.goes_until;
    if sure {
        ui.redraw_at(draft.goes_until, row);
        let mut label = "Move to the trash";
        if ui.button_width(label) > row.w {
            label = "Delete";
        }
        let place = row.cut_right(ui.button_width(label)).inset_xy(0.0, 1.0);
        if ui.button("delete note", place, label, Tone::Danger) {
            panel.actions.push(Action::DeleteNote(note.file.clone()));
            draft.goes_until = 0.0;
            ui.memory.editing = None;
            // Which one comes next is only seen there, if the list is not beside it.
            panel.local.lists_notes = true;
        }
    } else {
        let place = row.cut_right(24.0);
        let response = ui.icon_button("ask to delete", place, Icon::Trash, 14.0, false);
        ui.tip(&response, place, "Delete");
        if response.clicked {
            draft.goes_until = ui.now() + SURE;
            ui.redraw_everything();
        }
        let place = row.cut_right(24.0);
        if ui.copy_button("copy note", place, 14.0) {
            panel.actions.push(Action::Copy(note.text.clone()));
        }
    }
    let style = ui.look.dim(11.0).digits();
    let lines = about(draft, note.changed, state);
    let fits = |line: &&String| ui.canvas.measure(line, &style, f32::MAX).w <= row.w;
    if let Some(line) = lines.iter().find(fits) {
        ui.text(row, line, &style);
    }
    // What it says about the time is right for a minute.
    ui.redraw_at(ui.now() + 60.0, row);
}

/// How long a note is, and when it was changed. After that, the same in fewer words.
fn about(draft: &mut Draft, changed: u64, state: &State) -> Vec<String> {
    let when = match format::ago(changed, state.unix).as_str() {
        "now" => "changed just now".into(),
        ago => format!("changed {ago}"),
    };
    if !state.settings.notes.words {
        return vec![when];
    }
    let text = &draft.text;
    let words = match draft.words.get_or_insert_with(|| notes::words(text)) {
        1 => "1 word".into(),
        count => format!("{count} words"),
    };
    vec![format!("{words}, {when}"), words]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modifiers, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    struct Desk {
        bench: Bench,
        state: State,
        panel: Panel,
        area: Rect,
        /// What was asked for that the notes themselves cannot do.
        asked: Vec<Action>,
    }

    impl Desk {
        fn new(texts: &[&str]) -> Self {
            Self::with(texts, Settings::default())
        }

        fn narrow(texts: &[&str]) -> Self {
            let mut settings = Settings::default();
            settings.panel.width = 280.0;
            Self::with(texts, settings)
        }

        fn with(texts: &[&str], settings: Settings) -> Self {
            let screen = Screen {
                size: Size { w: 800.0, h: 600.0 },
                scale: 1.0,
                notch: None,
            };
            let mut state = State::new(settings, screen);
            let notes = texts.iter().enumerate().map(|(index, text)| Note {
                file: format!("{index}.md"),
                text: (*text).into(),
                changed: index as u64,
            });
            state.notes.take_in(notes.collect());
            let panel = Panel::new(&state);
            Self {
                bench: Bench::new(504, 236),
                area: Rect::new(0.0, 0.0, super::super::width(&state), HEIGHT),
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
            let (state, panel, area) = (&self.state, &mut self.panel, self.area);
            self.bench.send(event, |ui| draw(ui, area, state, panel));
            self.obey();
        }

        fn press(&mut self, key: Key, held: Modifiers) {
            self.send(Event::Key { key, held });
        }

        fn click(&mut self, x: f32, y: f32) {
            let (state, panel, area) = (&self.state, &mut self.panel, self.area);
            self.bench.click(x, y, |ui| draw(ui, area, state, panel));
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
    fn a_link_in_a_note_opens() {
        let mut desk = Desk::narrow(&["https://example.org/a"]);
        desk.click(40.0, TOP + UNDER + 16.0);
        assert!(desk.asked.is_empty());
        desk.send(Event::Held(Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        }));
        desk.click(40.0, TOP + UNDER + 16.0);
        let link = Action::OpenLink("https://example.org/a".into());
        assert_eq!(desk.asked, [link]);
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
        let (x, y) = (desk.area.right() - 12.0, desk.area.bottom() - 11.0);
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
    fn a_narrow_page_has_the_note_or_the_list() {
        let mut desk = Desk::narrow(&["first", "last"]);
        let list = (30.0, TOP / 2.0);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "last");
        desk.click(list.0, list.1);
        desk.click(40.0, TOP + UNDER + 1.5 * ROW);
        assert_eq!(desk.panel.local.note.text, "first");
        assert!(!desk.panel.local.lists_notes);
        // What is typed goes to the note, wherever the list is.
        desk.click(list.0, list.1);
        assert!(desk.panel.local.lists_notes);
        desk.send(Event::Typed("!".into()));
        desk.send(Event::Left);
        assert!(!desk.panel.local.lists_notes);
        assert_eq!(desk.texts(), ["first!", "last"]);
        // After a note is gone, there is a choice of others.
        let (x, y) = (desk.area.right() - 30.0 - 12.0, TOP / 2.0);
        desk.click(x, y);
        desk.click(x, y);
        assert_eq!(desk.texts(), ["last"]);
        assert!(desk.panel.local.lists_notes);
    }

    #[test]
    fn the_keyboard_goes_to_the_list_and_back() {
        let mut desk = Desk::narrow(&["first", "last"]);
        let none = Modifiers::default();
        desk.press(Key::Tab, none);
        desk.press(Key::Enter, none);
        assert!(desk.panel.local.lists_notes);
        // It is at the note that was shown.
        desk.press(Key::Down, none);
        desk.press(Key::Down, none);
        desk.press(Key::Enter, none);
        assert!(!desk.panel.local.lists_notes);
        desk.send(Event::Typed("!".into()));
        assert_eq!(desk.texts(), ["first!", "last"]);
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
    fn typing_goes_on_from_what_a_note_says_now() {
        let mut desk = Desk::new(&["old"]);
        desk.panel.local.starts_search = true;
        desk.send(Event::Left);
        // The cursor is there before the files are read.
        let note = |file: &str, text: &str| Note {
            file: file.into(),
            text: text.into(),
            changed: 5,
        };
        desk.state.notes.take_in(vec![note("0.md", "from a phone")]);
        desk.send(Event::Typed("!".into()));
        assert_eq!(desk.state.notes.get("0.md").unwrap().text, "from a phone!");
        // Somebody begins a new one, and nothing takes its place.
        let mut desk = Desk::new(&["old"]);
        let held = Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        };
        desk.press(Key::Character('n'), held);
        desk.state.notes.take_in(vec![note("1.md", "another")]);
        desk.send(Event::Typed("new".into()));
        assert_eq!(desk.state.notes.iter().len(), 2);
        assert_eq!(desk.state.notes.get("1.md").unwrap().text, "another");
    }

    #[test]
    fn the_cursor_leaves_a_note_that_was_deleted_elsewhere() {
        let mut desk = Desk::new(&["first", "second"]);
        desk.panel.local.starts_search = true;
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.text, "second");
        let left = desk.state.notes.get("0.md").cloned();
        desk.state.notes.take_in(left.into_iter().collect());
        desk.send(Event::Typed("!".into()));
        assert_eq!(desk.panel.local.note.text, "first!");
        assert_eq!(desk.state.notes.iter().len(), 1);
    }

    #[test]
    fn the_line_below_counts_words() {
        let mut desk = Desk::new(&["one two"]);
        desk.state.unix = 100_000;
        desk.send(Event::Left);
        let draft = &mut desk.panel.local.note;
        let lines = ["2 words, changed 1 min ago", "2 words"];
        assert_eq!(about(draft, 0, &desk.state), lines);
        desk.state.settings.notes.words = false;
        desk.state.unix = 0;
        assert_eq!(about(draft, 0, &desk.state), ["changed just now"]);
    }

    #[test]
    fn words_are_counted_again_when_the_text_changes() {
        let mut desk = Desk::new(&["one two", "three"]);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.words, Some(1));
        desk.send(Event::Typed(" and four".into()));
        assert_eq!(desk.panel.local.note.words, Some(3));
        let row = Rect::new(0.0, TOP + UNDER + ROW, 100.0, ROW).center();
        desk.click(row.x, row.y);
        desk.send(Event::Left);
        assert_eq!(desk.panel.local.note.words, Some(2));
    }
}
