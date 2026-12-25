//! What is playing, with a few numbers beside it.

use crate::{Action, Id, Pointer, State, Ui, cover, panel::Panel};
use oriel_draw::{Align, Rect};

pub(crate) const HEIGHT: f32 = 112.0;

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let mut rest = area;
    if state.settings.player.enabled {
        let place = rest.cut_left(HEIGHT.min(area.h)).centered(HEIGHT, HEIGHT);
        let id = Id::new("artwork");
        let response = ui.interact(id, place);
        // It gives way a little under the finger.
        let pressed = ui.ease_bool(id, response.held && response.hovered, place);
        let shown = place.inset(pressed * 2.0);
        cover::draw(ui, shown, state);
        if state.media.has_content() {
            ui.point_with(&response, Pointer::Hand);
            ui.tip(&response, place, &format!("Show {}", player_name(state)));
            if response.clicked {
                panel.actions.push(Action::ShowPlayer);
            }
        }
        rest.cut_left(18.0);
    }
    if state.settings.player.enabled && rest.w > 60.0 {
        player(ui, rest.centered(rest.w, HEIGHT), state, panel);
    }
}

fn player_name(state: &State) -> &str {
    let name = state.media.app_name.as_str();
    if name.is_empty() { "the player" } else { name }
}

/// The title, and everything to control the player with.
fn player(ui: &mut Ui, mut area: Rect, state: &State, _panel: &mut Panel) {
    let look = ui.look;
    let media = &state.media;
    let (title, artist) = if media.has_content() {
        (media.title.as_str(), media.artist.as_str())
    } else {
        ("Nothing is playing", "Play something in any app")
    };
    let title_style = look.bold(15.0).align(Align::Center);
    let artist_style = look.dim(12.5).align(Align::Center);
    let row = area.cut_top(24.0);
    ui.text(row, title, &title_style);
    ui.text(area.cut_top(18.0), artist, &artist_style);
}
