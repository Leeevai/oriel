//! Drawing the artwork of what is playing.

use crate::{State, Ui};
use oriel_core::settings::ArtworkShape;
use oriel_draw::{Icon, Rect};

/// Draws the artwork, or a sign that there is none.
pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State) {
    let radius = match state.settings.player.artwork_shape {
        ArtworkShape::Rounded => area.w * 0.14,
        ArtworkShape::Square => 0.0,
        ArtworkShape::Circle => area.w / 2.0,
    };
    match &state.cover {
        Some(cover) => ui.canvas.picture(area, radius, &cover.picture),
        None => placeholder(ui, area, radius),
    }
}

fn placeholder(ui: &mut Ui, area: Rect, radius: f32) {
    let look = ui.look;
    ui.canvas
        .rounded(area, radius, look.background.mix(look.text, 0.12));
    let size = area.w * 0.42;
    ui.canvas.icon(
        area.centered(size, size),
        Icon::MusicNote,
        look.icons,
        look.dim,
    );
}
