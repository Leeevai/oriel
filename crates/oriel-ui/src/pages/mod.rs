//! The pages of the open panel.

mod home;

use crate::{State, Ui, View, panel::Panel};
use oriel_core::settings::Page;
use oriel_draw::Rect;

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
        View::Page(Page::Shelf | Page::Clipboard | Page::Stats) | View::Settings => {}
    }
}
