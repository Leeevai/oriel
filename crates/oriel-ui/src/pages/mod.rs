//! The pages of the open panel.

mod clipboard;
mod files;
pub(crate) mod home;
mod readings;
mod settings;
pub(crate) mod shelf;
mod stats;

use crate::{State, Ui, View, panel::Panel};
use oriel_core::settings::Page;
use oriel_draw::Rect;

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
    /// The row of the clipboard that the arrow keys went to.
    pub clip_row: Option<usize>,
    /// Whether the next clipboard page puts the cursor into its search field.
    pub starts_search: bool,
    /// Where files are held over the panel, if they are.
    pub dropping: Option<oriel_draw::Point>,
    /// What letting go of them would do.
    pub target: shelf::Target,
    /// Where the button went down on a shelf item.
    pub press: Option<oriel_draw::Point>,
    /// Whether a drag to another application has started.
    pub dragging: bool,
    /// Which section of the settings is shown.
    pub section: usize,
}

/// Height of a page.
pub(crate) fn height(view: View, state: &State) -> f32 {
    let height = match view {
        View::Page(Page::Home) => home::HEIGHT,
        View::Page(Page::Shelf) => 130.0,
        View::Page(Page::Clipboard) => 230.0,
        View::Page(Page::Stats) => 210.0,
        View::Settings => 290.0,
    };
    (height * state.settings.panel.height / 100.0).round()
}

pub(crate) fn draw(ui: &mut Ui, area: Rect, view: View, state: &State, panel: &mut Panel) {
    match view {
        View::Page(Page::Home) => home::draw(ui, area, state, panel),
        View::Page(Page::Clipboard) => clipboard::draw(ui, area, state, panel),
        View::Page(Page::Shelf) => shelf::draw(ui, area, state, panel),
        View::Page(Page::Stats) => stats::draw(ui, area, state),
        View::Settings => settings::draw(ui, area, state, panel),
    }
}
