//! What is playing, with a few numbers beside it.

use crate::{Action, Id, Pointer, State, Ui, cover, panel::Panel};
use oriel_draw::Rect;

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
}

fn player_name(state: &State) -> &str {
    let name = state.media.app_name.as_str();
    if name.is_empty() { "the player" } else { name }
}
