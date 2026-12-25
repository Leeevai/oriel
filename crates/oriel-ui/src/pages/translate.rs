//! Text in another language.

use super::{Local, nothing, settings};
use crate::{
    Action, Event, Id, Key, State, Ui, View,
    motion::FRAME,
    panel::Panel,
    spoken,
    widgets::{Field, Tone},
};
use oriel_core::{
    clipboard::ClipContent,
    kind::Kind,
    translate::{LANGUAGES, LONGEST, Problem, Question, Translated, known, name, targets},
};
use oriel_draw::{Align, Color, Icon, Rect, Shape, TextStyle};

const HEIGHT: f32 = 204.0;
/// The same with one text below the other.
const STACKED: f32 = 284.0;
/// How wide the page has to be for both texts beside each other.
const BESIDE: f32 = 340.0;
/// The field for the text.
const TEXT: &str = "text to translate";
/// The field with what became of it.
const RESULT: &str = "translated text";
const RADIUS: f32 = 13.0;
/// The rows above and below the text.
const ROW: f32 = 24.0;
/// The space above the first of them.
const ABOVE: f32 = 7.0;
/// The space below the text where no row is there.
const BELOW: f32 = 8.0;
/// The space between the two sides.
const GAP: f32 = 12.0;
/// The button that is on it.
const SWAP: f32 = 24.0;
/// Where macOS lets people get more languages.
const GET_LANGUAGES: &str = "x-apple.systempreferences:com.apple.Localization-Settings.extension";

/// The text, as it is typed, and the languages that were chosen for it.
#[derive(Default)]
pub(crate) struct Draft {
    text: String,
    /// The language it is in, if somebody said so.
    from: Option<&'static str>,
    /// What it is translated into, if that is not what the settings say.
    to: Option<&'static str>,
    /// What was asked last.
    asked: Option<Question>,
}

impl Draft {
    /// Begins with a text from somewhere else.
    pub fn set(&mut self, text: String) {
        self.text = text;
        self.from = None;
    }

    /// What there is to ask, once the text or a language has changed.
    pub fn asks(&mut self, state: &State) -> Option<Action> {
        let question = self.question(state);
        (question != self.asked).then(|| {
            self.asked.clone_from(&question);
            Action::Translate(question)
        })
    }

    /// The language to translate into, and the one for text that is in it already.
    fn pair(&self, state: &State) -> (&'static str, &'static str) {
        let settings = &state.settings.translate;
        let (to, second) = targets(&settings.to, &settings.second, &state.languages);
        let (to, second) = (known(to).unwrap_or("en"), known(second).unwrap_or("es"));
        match self.to {
            Some(chosen) if chosen != to => (chosen, to),
            _ => (to, second),
        }
    }

    fn question(&self, state: &State) -> Option<Question> {
        let text = self.text.trim();
        let (to, second) = self.pair(state);
        (!text.is_empty()).then(|| Question {
            text: text.chars().take(LONGEST).collect(),
            from: self.from.map(Into::into),
            to: to.into(),
            second: second.into(),
        })
    }
}

/// The last translation, if the text is still about the same.
fn answer(state: &State) -> Option<&Result<Translated, Problem>> {
    let answered = state.translation.answered.as_ref();
    answered.map(|(_, answer)| answer)
}

pub(crate) fn height(state: &State) -> f32 {
    if is_stacked(state) { STACKED } else { HEIGHT }
}

/// Whether one text is below the other, because there is no room beside each other.
fn is_stacked(state: &State) -> bool {
    super::width(state) < BESIDE
}

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    if state.translation.nobody {
        explain(ui, area, state, panel);
        return;
    }
    press_keys(ui, state, panel);
    let (first, second, between) = sides(area, is_stacked(state));
    source(ui, first, state, panel);
    result(ui, second, state, panel);
    let place = between.centered(SWAP, SWAP);
    swap_button(ui, place, state, panel);
    if !ui.is_painting()
        && let Some(action) = panel.local.translate.asks(state)
    {
        panel.actions.push(action);
        ui.redraw_everything();
    }
}

/// The places of the two texts, and the one between them that has the button to swap.
fn sides(area: Rect, stacked: bool) -> (Rect, Rect, Rect) {
    let mut second = area;
    if stacked {
        let first = second.cut_top(((area.h - GAP) / 2.0).round());
        let between = second.cut_top(GAP);
        (first, second, between)
    } else {
        let first = second.cut_left((area.w - GAP) / 2.0);
        second.cut_left(GAP);
        let row = Rect::new(area.x, area.y + ABOVE, area.w, ROW);
        (first, second, row)
    }
}

/// Where nothing can translate, it says what is missing.
fn explain(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let label = "Open the settings";
    let below = area.cut_bottom(70.0);
    let hint = "A LibreTranslate server does it on this system. Enter its address once.";
    nothing(
        ui,
        area,
        Icon::Translate,
        "Nothing here can translate yet",
        hint,
    );
    let place = Rect { h: 28.0, ..below }.centered(ui.button_width(label), 28.0);
    if ui.button("translate settings", place, label, Tone::Accent) {
        show_settings(ui, state, panel);
    }
}

fn show_settings(ui: &mut Ui, state: &State, panel: &mut Panel) {
    settings::show(&mut panel.local, "translate");
    panel.turn_to(ui, state, View::Settings);
}

fn press_keys(ui: &mut Ui, state: &State, panel: &mut Panel) {
    let local = &mut panel.local;
    if std::mem::take(&mut local.starts_search) {
        // Typing begins with another text.
        ui.edit_all(TEXT, &local.translate.text);
    }
    let pastes = match &ui.event {
        Some(Event::Key { key, held }) => *key == Key::Character('v') && held.shortcut(),
        _ => false,
    };
    if (pastes || ui.writes()) && !ui.is_editing(TEXT) {
        ui.edit(TEXT, &local.translate.text);
    }
    let copies = |event: &mut Event| match event {
        Event::Key { key, held } => *key == Key::Enter && held.shortcut(),
        _ => false,
    };
    if let Some(Ok(answer)) = answer(state)
        && ui.event.take_if(copies).is_some()
    {
        panel.actions.push(Action::Close);
        panel.actions.push(Action::Copy(answer.text.clone()));
    }
}

/// What is on one of the two sides.
struct Card {
    /// Where the name of the language goes.
    language: Rect,
    text: Rect,
    /// Where there is a button, and something to say about the text. Without a place
    /// of its own, that is beside the language.
    below: Option<Rect>,
}

impl Card {
    /// Takes the place of a button.
    fn button(&mut self) -> Rect {
        let row = self.below.as_mut().unwrap_or(&mut self.language);
        row.cut_right(ROW)
    }

    /// Says something about the text. Beside the language, that is only there if there
    /// is room for all of it.
    fn say(&self, ui: &mut Ui, line: &str, style: &TextStyle) -> Rect {
        if let Some(mut row) = self.below {
            row.cut_left(6.0);
            return ui.text(row, line, style);
        }
        let row = self.language.inset_xy(4.0, 0.0);
        if ui.canvas.measure(line, style, f32::MAX).w > row.w {
            return Rect::default();
        }
        ui.text(row, line, &style.align(Align::Right))
    }
}

/// Draws the background of one of the two sides.
fn card(ui: &mut Ui, area: Rect, lit: f32, stacked: bool) -> Card {
    let look = ui.look;
    let shape = Shape::Rounded(area, RADIUS.into());
    ui.canvas.fill(shape, look.card);
    if lit > 0.0 {
        ui.canvas.outline(shape, 1.0, look.accent.faded(0.5 * lit));
    }
    let mut text = area.inset_xy(2.0, 0.0);
    let above = text.cut_top(ABOVE + ROW);
    let below = text.cut_bottom(if stacked { BELOW } else { ROW + 5.0 });
    let row = |row: Rect, down: f32| Rect::new(row.x + 4.0, row.y + down, row.w - 8.0, ROW);
    let mut language = row(above, ABOVE);
    if !stacked {
        // Beside it is the button to swap.
        language.cut_right(SWAP / 2.0);
    }
    Card {
        language,
        text,
        below: (!stacked).then(|| row(below, 0.0)),
    }
}

/// The languages to choose from, and how many of them are those of the person.
fn choices(state: &State) -> (Vec<&'static str>, usize) {
    let there = &state.translation.languages;
    let can = |code: &&str| there.is_empty() || there.contains(code);
    let mut list: Vec<_> = state.languages.iter().copied().filter(can).collect();
    let own = list.len();
    let others = LANGUAGES.iter().map(|(code, _)| *code).filter(can);
    list.extend(others.filter(|code| !state.languages.contains(code)));
    (list, own)
}

/// The name of a language, with a menu for all of them. It takes its place from `row`.
/// `first` is an option for no language at all. Returns what was picked, where that is
/// nothing.
fn language(
    ui: &mut Ui,
    id: &'static str,
    row: &mut Rect,
    (shown, note): (&str, &str),
    first: Option<&str>,
    chosen: Option<&str>,
    state: &State,
) -> Option<Option<&'static str>> {
    let (look, id) = (ui.look, Id::new(id));
    let style = look.bold(12.0);
    // The space at both ends, and the arrow.
    let around = 27.0;
    let width = ui.canvas.measure(shown, &style, f32::MAX).w.ceil();
    let faint = look.dim(11.0);
    let mut noted = 0.0;
    if !note.is_empty() {
        noted = ui.canvas.measure(note, &faint, f32::MAX).w.ceil() + 5.0;
    }
    if width + noted + around > row.w {
        noted = 0.0;
    }
    let place = row.cut_left(width + noted + around);
    let response = ui.tile(id, place, 8.0);
    ui.about(id, |part| {
        part.kind = spoken::Kind::Opener;
        part.name = if first.is_some() { "From" } else { "To" }.into();
    });
    ui.point_with(&response, crate::Pointer::Hand);
    let mut inside = place.inset_xy(6.0, 0.0);
    let arrow = inside.cut_right(9.0).centered(9.0, 9.0);
    ui.canvas.icon(arrow, Icon::CaretDown, look.icons, look.dim);
    inside.cut_right(5.0);
    ui.changing_text(
        id.part("name"),
        inside.cut_left(width + 1.0),
        shown,
        &style,
        false,
    );
    if noted > 0.0 {
        inside.cut_left(4.0);
        ui.text(inside, note, &faint);
    }
    if response.clicked {
        let (codes, own) = choices(state);
        let before = usize::from(first.is_some());
        let labels: Vec<&str> = first
            .into_iter()
            .chain(codes.iter().map(|code| name(code)))
            .collect();
        let chosen = match chosen {
            Some(chosen) => {
                let at = codes.iter().position(|code| *code == chosen);
                at.map(|at| at + before)
            }
            None => first.map(|_| 0),
        };
        let menu = ui.open_menu(id, place, &labels, chosen);
        menu.line_after(before + own).align_left();
    }
    let picked = ui.picked(id)?;
    let (codes, _) = choices(state);
    match (first, picked) {
        (Some(_), 0) => Some(None),
        (Some(_), at) => codes.get(at - 1).copied().map(Some),
        (None, at) => codes.get(at).copied().map(Some),
    }
}

/// The text that is translated.
fn source(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let editing = ui.is_editing(TEXT);
    let lit = ui.ease_bool(Id::new("translate lit"), editing, area);
    let mut card = card(ui, area, lit, is_stacked(state));
    let clear = (!panel.local.translate.text.is_empty()).then(|| card.button());
    let draft = &mut panel.local.translate;
    let detected = match answer(state) {
        Some(Ok(answer)) if draft.from.is_none() && !draft.text.is_empty() => {
            Some(name(&answer.from))
        }
        _ => None,
    };
    let label = match (draft.from, detected) {
        (Some(from), _) => (name(from), ""),
        (None, Some(found)) => (found, "detected"),
        (None, None) => ("Any language", ""),
    };
    let first = Some("Detect the language");
    let row = &mut card.language;
    if let Some(from) = language(ui, "from language", row, label, first, draft.from, state) {
        draft.from = from;
        ui.redraw_everything();
    }

    let field = Field {
        hint: "Type or paste some text",
        lines: true,
        bare: true,
        size: size(&draft.text, state),
        ..Field::default()
    };
    if let Some(text) = ui.field(TEXT, card.text, &draft.text, field).text {
        draft.text = text;
        ui.redraw_everything();
    }

    if draft.text.is_empty() {
        let place = card.below.unwrap_or_else(|| {
            let mut free = card.text.inset_xy(4.0, 0.0);
            free.cut_bottom(ROW)
        });
        offer(ui, place, state, panel);
        return;
    }
    let Some(place) = clear else {
        return;
    };
    let response = ui.icon_button("clear translation", place, Icon::X, 13.0, false);
    ui.tip(&response, place, "Begin anew");
    if response.clicked {
        draft.text.clear();
        ui.edit(TEXT, "");
        ui.redraw_everything();
    }
    let length = draft.text.chars().count();
    let (count, color) = if length > LONGEST {
        let of = match card.below {
            Some(_) => format!(" of {length} characters"),
            None => String::new(),
        };
        let place = card.below.unwrap_or(card.language);
        (
            format!("The first {LONGEST}{of}"),
            ui.legible(look.warning, place, look.card),
        )
    } else {
        (format!("{length} characters"), look.faint)
    };
    let style = TextStyle {
        color,
        ..look.dim(10.5).digits()
    };
    card.say(ui, &count, &style);
}

/// Offers what was copied last, if that is something to translate.
fn offer(ui: &mut Ui, mut row: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let last = state.clips.iter().next();
    let last = last.filter(|_| state.settings.clipboard.enabled);
    let Some(ClipContent::Text { text, .. }) = last
        .filter(|entry| entry.kind == Kind::Words)
        .map(|entry| &entry.content)
    else {
        return;
    };
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.chars().take(80).collect();
    let (verb, strong, style) = ("Translate", look.bold(11.5), look.dim(11.5));
    let first = ui.canvas.measure(verb, &strong, f32::MAX).w.ceil() + 6.0;
    let width = first + ui.canvas.measure(&line, &style, f32::MAX).w.ceil() + 17.0;
    let place = row.cut_left(width.min(row.w));
    let id = Id::new("translate copied");
    ui.canvas.rounded(place, 8.0, look.fill);
    let response = ui.tile(id, place, 8.0);
    ui.point_with(&response, crate::Pointer::Hand);
    ui.tip(&response, place, "You copied this last");
    let mut inside = place.inset_xy(8.0, 0.0);
    ui.text(inside.cut_left(first), verb, &strong);
    ui.text(inside, &line, &style);
    if response.clicked {
        panel.local.translate.set(text.clone());
        ui.edit(TEXT, text);
        ui.redraw_everything();
    }
}

/// What became of the text.
fn result(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let stacked = is_stacked(state);
    let mut card = card(ui, area, 0.0, stacked);
    let draft = &mut panel.local.translate;
    let (wanted, _) = draft.pair(state);
    let found = answer(state).filter(|_| !draft.text.trim().is_empty());
    // Text that is in the wanted language already is in the other one now.
    let into = match found {
        Some(Ok(answer)) => known(&answer.to).unwrap_or(wanted),
        _ => wanted,
    };
    let label = (name(into), "");
    let copy = matches!(found, Some(Ok(_))).then(|| card.button());
    let row = &mut card.language;
    let picked = language(ui, "to language", row, label, None, Some(into), state);
    if let Some(picked) = picked.flatten() {
        draft.to = Some(picked);
        let settings = &state.settings.translate;
        let (usual, _) = targets(&settings.to, &settings.second, &state.languages);
        if picked != usual {
            // It is the one to use next time as well.
            let key = "translate.second";
            panel.actions.push(Action::Set(key, picked.into()));
        }
        ui.redraw_everything();
    }
    let draft = &panel.local.translate;
    let waits = state.translation.is_waiting() && !draft.text.trim().is_empty();
    match found {
        Some(Ok(answer)) => {
            let field = Field {
                hint: "Translation",
                lines: true,
                bare: true,
                fixed: true,
                size: size(&draft.text, state).min(size(&answer.text, state)),
                ..Field::default()
            };
            // While the next one is on its way, this one steps back.
            let there = ui.ease(Id::new("answer"), if waits { 0.45 } else { 1.0 }, area);
            ui.faded(there, |ui| ui.field(RESULT, card.text, &answer.text, field));
            if copy.is_some_and(|place| ui.copy_button("copy translation", place, 14.0)) {
                panel.actions.push(Action::Copy(answer.text.clone()));
            }
            let style = TextStyle {
                color: look.faint,
                ..look.dim(10.5)
            };
            let (who, means) = means(state);
            let place = card.say(ui, &who, &style);
            let response = ui.interact(Id::new("who translates"), place);
            ui.tip(&response, place, means);
        }
        Some(Err(problem)) if !waits => {
            let place = if stacked { card.text } else { area };
            explain_problem(ui, place, problem, state, panel);
        }
        _ if waits => wait(ui, card.text.inset_xy(10.0, 10.0)),
        _ => {
            let line = Rect {
                h: 22.0,
                ..card.text
            }
            .inset_xy(10.0, 0.0);
            let line = Rect {
                y: line.y + 7.0,
                ..line
            };
            let style = TextStyle {
                color: look.faint,
                ..look.text(size("", state))
            };
            ui.text(line, "Translation", &style);
        }
    }
}

/// Who translates, and what that means.
fn means(state: &State) -> (String, &'static str) {
    let server = state.settings.translate.server.as_str();
    if server.is_empty() {
        return ("On this Mac".into(), "Nothing leaves your computer");
    }
    let host = server.split_once("://").map_or(server, |(_, rest)| rest);
    let host = host.split('/').next().unwrap_or(host);
    (host.into(), "Your text is sent to this server")
}

/// Says why there is no translation, and what to do about it.
fn explain_problem(ui: &mut Ui, area: Rect, problem: &Problem, state: &State, panel: &mut Panel) {
    let (text, label) = match problem {
        Problem::Nobody => (
            "Nothing here can translate".into(),
            Some("Open the settings"),
        ),
        Problem::TooOld => (
            "macOS translates from version 26 on. Until then, a server can.".into(),
            Some("Open the settings"),
        ),
        Problem::Unknown => (
            "Which language is this? Choose it above your text.".into(),
            None,
        ),
        Problem::Missing { from, to } => (
            format!("macOS has not loaded {} to {} yet.", name(from), name(to)),
            Some("Get languages"),
        ),
        Problem::Unsupported { from, to } => (
            format!(
                "There is no translation from {} to {}.",
                name(from),
                name(to)
            ),
            None,
        ),
        Problem::Other(text) => (text.clone(), None),
    };
    let look = ui.look;
    // There is less room with one text below the other.
    let (size, sides, gap) = match is_stacked(state) {
        true => (11.5, 10.0, 6.0),
        false => (12.5, 20.0, 12.0),
    };
    let style = look.dim(size).align(Align::Center).lines(3);
    let width = area.w - 2.0 * sides;
    let height = ui.canvas.measure(&text, &style, width).h;
    let button = if label.is_some() { 26.0 + gap } else { 0.0 };
    let mut place = area.centered(width, height + button);
    ui.text(place.cut_top(height), &text, &style);
    if let Some(label) = label {
        let place = place
            .cut_bottom(26.0)
            .centered(ui.button_width(label), 26.0);
        if ui.button("solve translation", place, label, Tone::Plain) {
            if matches!(problem, Problem::Missing { .. }) {
                panel.act(Action::OpenLink(GET_LANGUAGES.into()));
            } else {
                show_settings(ui, state, panel);
            }
        }
    }
}

/// Lines where the text will be, with a light that runs over them.
fn wait(ui: &mut Ui, area: Rect) {
    let look = ui.look;
    let since = ui.since(Id::new("translation waits"));
    // Most answers are there before anyone would notice.
    let there = ((since as f32 - 0.12) / 0.2).clamp(0.0, 1.0);
    for (index, share) in [0.92, 0.78, 0.46].into_iter().enumerate() {
        let top = area.y + index as f32 * 19.0;
        let line = Rect::new(area.x, top, area.w * share, 10.0);
        let phase = (since * 1.1) as f32 - index as f32 * 0.12;
        let light = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
        let color = look.text.faded((0.06 + 0.08 * light) * there);
        ui.canvas.rounded(line, 5.0, color);
    }
    let lines = Rect { h: 48.0, ..area };
    if look.pace > 0.0 {
        ui.redraw_at(ui.now() + FRAME, lines);
    }
}

fn swap_button(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = Id::new("swap languages");
    let mut response = ui.interact(id, area);
    ui.focusable(id, area, &mut response);
    ui.point_with(&response, crate::Pointer::Hand);
    ui.tip(&response, area, "Swap");
    let lit = ui.ease_bool(id, response.hovered, area);
    let small = 1.0 - 0.08 * ui.pressed(id, &response, area);
    let round = area.centered(area.w * small, area.h * small);
    let shape = Shape::Rounded(round, (round.w / 2.0).into());
    let dark = Color::BLACK.faded(0.3);
    ui.canvas.shadow(shape, 5.0, dark);
    let color = look.background.mix(look.text, 0.2 + 0.1 * lit);
    ui.canvas.fill(shape, color);
    ui.canvas.outline(shape, 0.5, look.line);
    let mark = round.centered(14.0 * small, 14.0 * small);
    let arrows = match is_stacked(state) {
        true => Icon::ArrowsDownUp,
        false => Icon::ArrowsLeftRight,
    };
    ui.canvas.icon(mark, arrows, look.icons, look.text);
    ui.focus_ring(&response, round, round.w / 2.0);
    if response.clicked {
        swap(state, &mut panel.local);
        if !panel.local.translate.text.is_empty() {
            ui.edit(TEXT, &panel.local.translate.text);
        }
        ui.redraw_everything();
    }
}

/// Goes the other way: the translation is what is translated.
fn swap(state: &State, local: &mut Local) {
    let draft = &mut local.translate;
    let (to, second) = draft.pair(state);
    match answer(state) {
        Some(Ok(answer)) if !draft.text.trim().is_empty() => {
            draft.text.clone_from(&answer.text);
            draft.to = known(&answer.from);
            // Whoever leaves the language to Oriel goes on doing so.
            draft.from = draft.from.and(known(&answer.to));
        }
        _ => {
            draft.to = Some(draft.from.unwrap_or(second));
            draft.from = draft.from.map(|_| to);
        }
    }
}

/// The size for a text: a long one is smaller, so that more of it can be seen.
fn size(text: &str, state: &State) -> f32 {
    let size = state.settings.translate.size;
    let length = text.chars().take(400).count();
    let smaller = match length {
        0..=90 => 0.0,
        91..=260 => 1.5,
        _ => 2.5,
    };
    (size - smaller).max(size.min(11.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modifiers, Screen, bench::Bench};
    use oriel_core::settings::{Page, Settings};
    use oriel_draw::Size;

    struct Desk {
        bench: Bench,
        state: State,
        panel: Panel,
        area: Rect,
    }

    impl Desk {
        fn new() -> Self {
            Self::with(Settings::default())
        }

        fn with(settings: Settings) -> Self {
            let screen = Screen {
                size: Size { w: 800.0, h: 600.0 },
                scale: 1.0,
                notch: None,
            };
            let state = State::new(settings, screen);
            let panel = Panel::new(&state);
            let page = View::Page(Page::Translate);
            let height = super::super::height(page, &state, &panel.local);
            Self {
                bench: Bench::new(504, 300),
                area: Rect::new(0.0, 0.0, super::super::width(&state), height),
                state,
                panel,
            }
        }

        /// What was asked for since the last time.
        fn asked(&mut self) -> Vec<Action> {
            std::mem::take(&mut self.panel.actions)
        }

        fn send(&mut self, event: Event) -> Vec<Action> {
            let (state, panel, area) = (&self.state, &mut self.panel, self.area);
            self.bench.send(event, |ui| page(ui, area, state, panel));
            self.asked()
        }

        fn click(&mut self, x: f32, y: f32) -> Vec<Action> {
            let (state, panel, area) = (&self.state, &mut self.panel, self.area);
            self.bench.click(x, y, |ui| page(ui, area, state, panel));
            self.asked()
        }

        /// Answers what was asked last.
        fn answer(&mut self, from: &str, to: &str, text: &str) {
            let question = self.panel.local.translate.asked.clone().unwrap();
            let (text, from, to) = (text.into(), from.into(), to.into());
            let translation = &mut self.state.translation;
            translation.asked = Some(question.clone());
            translation.hear(question, Ok(Translated { text, from, to }));
        }
    }

    fn page(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
        draw(ui, area, state, panel);
        ui.overlays(Rect::new(0.0, 0.0, 504.0, 300.0));
    }

    fn ask(text: &str, to: &str, second: &str) -> Action {
        Action::Translate(Some(Question {
            text: text.into(),
            from: None,
            to: to.into(),
            second: second.into(),
        }))
    }

    #[test]
    fn what_is_typed_is_asked_once() {
        let mut desk = Desk::new();
        let asked = desk.send(Event::Typed("Hallo".into()));
        assert_eq!(asked, [ask("Hallo", "en", "es")]);
        assert!(desk.send(Event::Left).is_empty(), "nothing is different");
        let (key, held) = (Key::Backspace, Modifiers::default());
        for _ in 0..4 {
            desk.send(Event::Key { key, held });
        }
        let asked = desk.send(Event::Key { key, held });
        assert_eq!(asked, [Action::Translate(None)]);
    }

    #[test]
    fn the_translation_can_be_translated_back() {
        let mut desk = Desk::new();
        desk.send(Event::Typed("Guten Tag".into()));
        desk.answer("de", "en", "Good day");
        let middle = ABOVE + ROW / 2.0;
        assert_eq!(desk.click(252.0, middle), [ask("Good day", "de", "en")]);
        desk.answer("en", "de", "Guten Tag");
        assert_eq!(desk.click(252.0, middle), [ask("Guten Tag", "en", "es")]);
    }

    #[test]
    fn on_a_narrow_page_one_text_is_below_the_other() {
        for height in [80.0, 100.0] {
            let mut settings = Settings::default();
            (settings.panel.width, settings.panel.height) = (280.0, height);
            let mut desk = Desk::with(settings);
            let (area, middle) = (desk.area, desk.area.center());
            desk.send(Event::Typed("Guten Tag".into()));
            desk.answer("de", "en", "Good day");
            // Their buttons are beside the languages.
            let button = area.right() - 6.0 - ROW / 2.0;
            let row = ABOVE + ROW / 2.0;
            let copied = desk.click(button, middle.y + GAP / 2.0 + row);
            assert_eq!(copied, [Action::Copy("Good day".into())]);
            let swapped = desk.click(middle.x, middle.y);
            assert_eq!(swapped, [ask("Good day", "de", "en")]);
            assert_eq!(desk.click(button, row), [Action::Translate(None)]);
        }
    }

    #[test]
    fn a_language_is_remembered_for_the_next_time() {
        let mut desk = Desk::new();
        desk.state.languages = vec!["en"];
        desk.state.translation.languages = vec!["en", "fr", "it"];
        desk.send(Event::Typed("Hello".into()));
        desk.click(275.0, 18.0);
        desk.send(Event::Typed("fr".into()));
        let (key, held) = (Key::Enter, Modifiers::default());
        desk.send(Event::Key { key, held });
        let asked = desk.send(Event::Left);
        let remembered = Action::Set("translate.second", "fr".into());
        assert_eq!(asked, [remembered, ask("Hello", "fr", "en")]);
    }

    #[test]
    fn a_language_can_be_said_and_left_to_oriel_again() {
        let mut desk = Desk::new();
        desk.state.languages = vec!["en"];
        desk.state.translation.languages = vec!["en", "fr", "it"];
        desk.send(Event::Typed("Hello".into()));
        for (typed, from) in [("en", Some("en")), ("detect", None)] {
            desk.click(30.0, 18.0);
            desk.send(Event::Typed(typed.into()));
            let (key, held) = (Key::Enter, Modifiers::default());
            desk.send(Event::Key { key, held });
            let asked = desk.send(Event::Left);
            let question = Question {
                text: "Hello".into(),
                from: from.map(Into::into),
                to: "en".into(),
                second: "es".into(),
            };
            assert_eq!(asked, [Action::Translate(Some(question))]);
            // The menu knows it, even if it is the first language of all.
            desk.click(30.0, 18.0);
            let menu = desk.bench.memory.menu.as_ref().unwrap();
            assert_eq!(menu.chosen(), Some(usize::from(from.is_some())));
            let key = Key::Escape;
            desk.send(Event::Key { key, held });
        }
    }

    #[test]
    fn typing_never_goes_into_the_translation() {
        let mut desk = Desk::new();
        desk.send(Event::Typed("Hallo".into()));
        desk.answer("de", "en", "Hello");
        desk.click(300.0, 50.0);
        assert!(desk.bench.memory.editing.is_some(), "it can be copied");
        let asked = desk.send(Event::Typed("!".into()));
        assert_eq!(asked, [ask("Hallo!", "en", "es")]);
    }

    #[test]
    fn the_keyboard_reaches_every_button() {
        let mut desk = Desk::new();
        desk.send(Event::Typed("Hallo".into()));
        desk.answer("de", "en", "Hello");
        // The language is before the text, and the button to swap is behind everything.
        let (key, shift) = (Key::Tab, true);
        for _ in 0..2 {
            let held = Modifiers {
                shift,
                ..Modifiers::default()
            };
            desk.send(Event::Key { key, held });
        }
        // The space bar is not for the text then.
        desk.send(Event::Typed(" ".into()));
        assert_eq!(desk.panel.local.translate.text, "Hello");
    }

    #[test]
    fn the_translation_is_copied_with_the_keyboard() {
        let mut desk = Desk::new();
        desk.send(Event::Typed("Hallo".into()));
        desk.answer("de", "en", "Hello");
        let mac = cfg!(target_os = "macos");
        let held = Modifiers {
            command: mac,
            control: !mac,
            ..Modifiers::default()
        };
        let key = Key::Enter;
        let asked = desk.send(Event::Key { key, held });
        assert_eq!(asked, [Action::Close, Action::Copy("Hello".into())]);
    }

    #[test]
    fn what_was_copied_is_offered() {
        let mut desk = Desk::new();
        let words = ClipContent::plain("Guten Morgen");
        desk.state.clips.push(words, None, 1);
        let asked = desk.click(30.0, HEIGHT - 17.0);
        assert_eq!(asked, [ask("Guten Morgen", "en", "es")]);
        // A link is nothing to translate.
        let mut desk = Desk::new();
        let link = ClipContent::plain("https://example.org");
        desk.state.clips.push(link, None, 1);
        assert!(desk.click(30.0, HEIGHT - 17.0).is_empty());
    }

    #[test]
    fn long_texts_are_smaller() {
        let desk = Desk::new();
        let size = |length| size(&"a".repeat(length), &desk.state);
        assert!(size(20) > size(200) && size(200) > size(2000));
        assert_eq!(size(2000), size(200_000));
    }
}
