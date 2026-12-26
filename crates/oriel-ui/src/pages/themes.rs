//! Small previews of the themes, to choose one with a click.

use crate::{Action, Id, Look, State, Ui, Wishes, backdrop, cover::Covers, panel::Panel};
use oriel_core::{
    settings,
    themes::{THEMES, Theme},
};
use oriel_draw::{Align, Rect, Shape};

/// The least width of a preview with the space beside it. This and the room for its name
/// grow with the text.
const WIDTH: f32 = 58.0;
const PREVIEW: f32 = 34.0;
const NAME: f32 = 17.0;
const GAP: f32 = 8.0;
/// Space above and below all of them, and at their sides.
const EDGE: f32 = 9.0;
const SIDE: f32 = 4.0;

fn columns(width: f32, room: f32) -> usize {
    ((width / (WIDTH * room)) as usize).max(1)
}

/// The height of all previews in some width.
pub(super) fn height(width: f32, room: f32) -> f32 {
    let rows = THEMES.len().div_ceil(columns(width, room)) as f32;
    rows * (PREVIEW + NAME * room + GAP) - GAP + 2.0 * EDGE
}

/// Draws the previews, in the order that they have in some width. A click changes the
/// settings that belong to a theme.
pub(super) fn draw(ui: &mut Ui, area: Rect, wide: f32, state: &State, panel: &mut Panel) {
    let columns = columns(wide, ui.look.room);
    let high = PREVIEW + NAME * ui.look.room;
    let area = area.inset_xy(SIDE, EDGE);
    let width = area.w / columns as f32;
    for (index, theme) in THEMES.iter().enumerate() {
        let (row, column) = (index / columns, index % columns);
        let place = Rect::new(
            area.x + column as f32 * width,
            area.y + row as f32 * (high + GAP),
            width,
            high,
        );
        if !ui.sees(place) {
            continue;
        }
        let id = Id::new(("theme", theme.name));
        let response = ui.tile(id, place.inset_xy(1.0, -4.0), 9.0);
        ui.label(&response, theme.name);
        ui.on_or_off(&response, theme.is_on(&state.settings.appearance));
        if ui.is_painting() {
            preview(ui, id, place, theme, state, &panel.covers);
        }
        if response.clicked {
            let changes = theme.changes(&state.settings).into_iter();
            let actions = changes.map(|(key, value)| Action::Set(key, value));
            panel.actions.extend(actions);
        }
    }
}

/// Draws what the panel would look like, with a piece of music on it.
fn preview(ui: &mut Ui, id: Id, mut place: Rect, theme: &Theme, state: &State, covers: &Covers) {
    let mut appearance: settings::Appearance = state.settings.appearance.clone();
    theme.apply(&mut appearance);
    let artwork = state.cover.as_ref().and_then(|cover| cover.accent());
    let still = Wishes {
        stillness: true,
        ..state.wishes
    };
    let look = Look::new(&appearance, artwork, still);
    let chosen = theme.is_on(&state.settings.appearance);
    let mut area = place.cut_top(PREVIEW).inset_xy(5.0, 0.0);
    let shape = Shape::Rounded(area, 8.0.into());
    let lit = ui.ease_bool(id.part("chosen"), chosen, area.inset(-4.0));
    if lit > 0.0 {
        let ring = Shape::Rounded(area.inset(-3.0), 11.0.into());
        ui.canvas.outline(ring, 1.6, ui.look.accent.faded(lit));
    }
    let light = &mut backdrop::Kept::default();
    let plain = look.background;
    let paint = backdrop::paint(plain, area, 1.0, &look, &appearance, covers, light);
    ui.canvas.fill(shape, paint);
    let edge = look.text.faded(0.1 + 0.5 * look.edge);
    ui.canvas.outline(shape, 1.0, edge);
    area = area.inset_xy(7.0, 0.0);
    let artwork = area.cut_left(13.0).centered(13.0, 13.0);
    ui.canvas.rounded(artwork, 3.5, look.accent);
    area.cut_left(5.0);
    let mut lines = area.centered(area.w, 10.0);
    let title = lines.cut_top(3.0);
    ui.canvas.rounded(title, 1.5, look.text);
    let artist = Rect {
        w: title.w * 0.62,
        ..lines.cut_bottom(3.0)
    };
    ui.canvas.rounded(artist, 1.5, look.dim);
    let style = if chosen {
        ui.look.bold(10.0)
    } else {
        ui.look.dim(10.0)
    };
    ui.text(
        place.shifted(0.0, 1.0),
        theme.name,
        &style.align(Align::Center),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    #[test]
    fn a_click_changes_what_belongs_to_a_theme() {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let mut panel = Panel::new(&state);
        let area = Rect::new(0.0, 0.0, 6.0 * WIDTH, height(6.0 * WIDTH, 1.0));
        let mut bench = Bench::new(400, 140);
        // The fourth one is light.
        bench.click(3.5 * WIDTH, 25.0, |ui| {
            draw(ui, area, area.w, &state, &mut panel)
        });
        let actions = std::mem::take(&mut panel.actions);
        assert!(!actions.is_empty());
        for action in actions {
            let Action::Set(key, value) = action else {
                panic!("{action:?}");
            };
            assert!(state.settings.set(key, &value), "{key}");
        }
        assert!(THEMES[3].is_on(&state.settings.appearance));
    }

    #[test]
    fn all_of_them_fit() {
        assert_eq!(height(12.0 * WIDTH, 1.0), PREVIEW + NAME + 2.0 * EDGE);
        assert!(height(10.0, 1.0) > height(300.0, 1.0));
        assert!(height(12.0 * WIDTH, 1.4) > 2.0 * height(12.0 * WIDTH, 1.0));
    }
}
