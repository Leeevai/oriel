//! The pages of the open panel.

mod about;
mod calendar;
mod clipboard;
mod counters;
mod entry;
mod files;
pub(crate) mod home;
pub(crate) mod idle;
pub(crate) mod launcher;
mod mirror;
mod notes;
pub(crate) mod readings;
pub(crate) mod settings;
pub(crate) mod shelf;
mod stats;
mod themes;
pub(crate) mod timers;
mod translate;
mod welcome;

use crate::{State, Ui, View, header::Glides, look, look::Look, panel::Panel};
use oriel_core::settings::Page;
use oriel_draw::{Align, Icon, Rect, TextStyle};

/// What pages remember while the panel is there.
#[derive(Default)]
pub(crate) struct Local {
    /// Where in the track the pointer is, while it moves the position.
    pub seeking: Option<f32>,
    /// What is looked for in the clipboard.
    pub clip_search: String,
    /// What was found in the clipboard.
    pub found: clipboard::Found,
    /// The only kind of copied thing that is shown, if there is just one.
    pub clip_group: Option<oriel_core::kind::Group>,
    /// Until when a second click clears the clipboard.
    pub clears_until: f64,
    /// The row of the clipboard that the keys act on.
    pub clip_choice: clipboard::Choice,
    /// All of the entry that is chosen, if somebody wants to see that.
    pub preview: clipboard::Preview,
    /// How many entries of the clipboard were deleted last.
    pub regretted: usize,
    /// Whether the next clipboard page puts the cursor into its search field.
    pub starts_search: bool,
    /// Where files are held over the panel, if they are.
    pub dropping: Option<oriel_draw::Point>,
    /// What letting go of them would do.
    pub target: shelf::Target,
    /// The file that came to the shelf last, once the page has shown it.
    pub newest_file: Option<u64>,
    /// Where the button went down on a shelf item.
    pub press: Option<oriel_draw::Point>,
    /// Whether a drag to another application has started.
    pub dragging: bool,
    /// Which section of the settings is shown.
    pub section: usize,
    /// What is looked for in the settings.
    pub settings_search: String,
    /// The section or the setting that somebody was just led to from elsewhere.
    pub sought: Option<&'static str>,
    /// The setting that the pointer is at.
    pub pointed: Option<&'static str>,
    /// The setting that the keyboard acts on.
    pub keyed: Option<&'static str>,
    /// Which kind of timers is shown.
    pub timers: timers::Mode,
    /// The countdown that is being typed.
    pub timer_text: String,
    /// The countdowns that are shown.
    pub countdowns: timers::Shown,
    /// What is looked for in the launcher.
    pub launcher_text: String,
    /// What was found in the launcher.
    pub launcher_found: launcher::Found,
    /// Where the arrow keys went to in the launcher.
    pub launcher_at: Option<usize>,
    /// The counter that is being typed.
    pub counter: counters::Draft,
    /// The month and the day that are shown.
    pub calendar: calendar::Shown,
    /// The note that is shown, as it is typed.
    pub note: notes::Draft,
    /// Whether the list of notes is shown where there is no room for a note beside it.
    pub lists_notes: bool,
    /// The text that is translated.
    pub translate: translate::Draft,
    /// What the mirror needs and shows.
    pub glass: mirror::Glass,
    /// Where the icons of the pages were a moment ago.
    pub glides: Glides,
    /// Where the time and the battery were beside them, from the right end.
    pub ends: [Option<oriel_draw::Rect>; 2],
}

impl Local {
    /// Forgets what was looked for. The next time, it is something else.
    pub fn forget(&mut self) {
        self.clip_search.clear();
        self.clip_choice = clipboard::Choice::default();
        self.preview = clipboard::Preview::default();
        self.clip_group = None;
        self.launcher_text.clear();
        self.launcher_at = None;
        self.settings_search.clear();
        self.lists_notes = false;
        self.sought = None;
    }
}

/// What a page says when there is nothing to show.
pub(crate) fn nothing(ui: &mut Ui, area: Rect, icon: Icon, title: &str, hint: &str) {
    let look = ui.look;
    let [mark, first, second] = nothing_parts(ui, area, title, hint);
    let mut rows = area.centered(area.w, mark + first + second);
    if mark > 0.0 {
        let mark = rows.cut_top(mark).cut_top(24.0).centered(22.0, 22.0);
        ui.canvas.icon(mark, icon, look.icons, look.dim);
    }
    middle(ui, rows.cut_top(first), title, &title_style(look));
    if second > 0.0 {
        middle(ui, rows, hint, &hint_style(look));
    }
}

/// Where [`nothing`] goes with something else under it that is `below` high, and where that
/// goes. Both are in the middle together.
pub(crate) fn nothing_above(
    ui: &mut Ui,
    area: Rect,
    below: f32,
    title: &str,
    hint: &str,
) -> (Rect, Rect) {
    let room = Rect {
        h: area.h - below,
        ..area
    };
    let height = nothing_parts(ui, room, title, hint).iter().sum();
    let mut rows = area.centered(area.w, height + below);
    (rows.cut_top(height), rows)
}

/// How high the icon, the title and the hint of [`nothing`] are. Where there is no room for
/// all of them, the icon is left out first, and then the hint.
fn nothing_parts(ui: &mut Ui, area: Rect, title: &str, hint: &str) -> [f32; 3] {
    let look = ui.look;
    let mut height = |text: &str, style: TextStyle| ui.canvas.measure(text, &style, area.w).h;
    let first = height(title, title_style(look)).max(19.0);
    let second = height(hint, hint_style(look)).max(18.0);
    let all = [[29.0, first, second], [0.0, first, second]];
    let fits = |parts: &[f32; 3]| parts.iter().sum::<f32>() <= area.h + 0.5;
    all.into_iter().find(fits).unwrap_or([0.0, first, 0.0])
}

fn title_style(look: &Look) -> TextStyle {
    look.bold(13.5).align(Align::Center).lines(2)
}

fn hint_style(look: &Look) -> TextStyle {
    look.dim(11.5).align(Align::Center).lines(3)
}

/// Writes a text of one or more lines into the middle of a row.
fn middle(ui: &mut Ui, row: Rect, text: &str, style: &TextStyle) {
    let height = ui.canvas.measure(text, style, row.w).h;
    ui.text(row.centered(row.w, height), text, style);
}

/// How wide a page is once the panel is open, as if the text had its usual size.
pub(crate) fn width(state: &State) -> f32 {
    let appearance = &state.settings.appearance;
    let width = state.settings.panel.width - 2.0 * appearance.padding;
    width * 100.0 / appearance.font_size
}

/// Height of a page.
pub(crate) fn height(view: View, state: &State, local: &Local) -> f32 {
    let room = look::room(&state.settings.appearance);
    let factor = room * state.settings.panel.height / 100.0;
    let height = match view {
        View::Page(Page::Home) => home::HEIGHT,
        View::Page(Page::Shelf) => 130.0,
        View::Page(Page::Clipboard) => return clipboard::height(local, factor).round(),
        View::Page(Page::Launcher) => launcher::height(local),
        View::Page(Page::Calendar) => calendar::height(state),
        View::Page(Page::Notes) => notes::HEIGHT,
        View::Page(Page::Stats) => 210.0,
        View::Page(Page::Timers) => timers::HEIGHT,
        View::Page(Page::Counters) => counters::HEIGHT,
        View::Page(Page::Translate) => translate::height(state),
        View::Page(Page::Mirror) => mirror::HEIGHT,
        View::Settings => 290.0,
        View::Welcome => return welcome::height(room),
    };
    (height * factor).round()
}

pub(crate) fn draw(ui: &mut Ui, area: Rect, view: View, state: &State, panel: &mut Panel) {
    match view {
        View::Page(Page::Home) => home::draw(ui, area, state, panel),
        View::Page(Page::Clipboard) => clipboard::draw(ui, area, state, panel),
        View::Page(Page::Shelf) => shelf::draw(ui, area, state, panel),
        View::Page(Page::Launcher) => launcher::draw(ui, area, state, panel),
        View::Page(Page::Calendar) => calendar::draw(ui, area, state, panel),
        View::Page(Page::Notes) => notes::draw(ui, area, state, panel),
        View::Page(Page::Stats) => stats::draw(ui, area, state),
        View::Page(Page::Timers) => timers::draw(ui, area, state, panel),
        View::Page(Page::Counters) => counters::draw(ui, area, state, panel),
        View::Page(Page::Translate) => translate::draw(ui, area, state, panel),
        View::Page(Page::Mirror) => mirror::draw(ui, area, state, panel),
        View::Settings => settings::draw(ui, area, state, panel),
        View::Welcome => welcome::draw(ui, area, state, panel),
    }
}
