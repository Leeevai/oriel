//! Small previews of the themes, to choose one with a click.

use crate::{Action, Id, Look, State, Ui, backdrop, panel::Panel};
use oriel_core::{
    settings::{self, SECTIONS},
    themes::{THEMES, Theme},
};
use oriel_draw::{Align, Rect, Shape};

/// The least width of a preview with the space beside it.
const WIDTH: f32 = 58.0;
const PREVIEW: f32 = 34.0;
const NAME: f32 = 17.0;
const GAP: f32 = 8.0;
/// Space above and below all of them, and at their sides.
const EDGE: f32 = 9.0;
const SIDE: f32 = 4.0;

fn columns(width: f32) -> usize {
    ((width / WIDTH) as usize).max(1)
}

/// The height of all previews in some width.
pub(super) fn height(width: f32) -> f32 {
    let rows = THEMES.len().div_ceil(columns(width)) as f32;
    rows * (PREVIEW + NAME + GAP) - GAP + 2.0 * EDGE
}

/// Draws the previews. A click changes the settings that belong to a theme.
pub(super) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let columns = columns(area.w);
    let area = area.inset_xy(SIDE, EDGE);
    let width = area.w / columns as f32;
    for (index, theme) in THEMES.iter().enumerate() {
        let (row, column) = (index / columns, index % columns);
        let place = Rect::new(
            area.x + column as f32 * width,
            area.y + row as f32 * (PREVIEW + NAME + GAP),
            width,
            PREVIEW + NAME,
        );
        if !ui.sees(place) {
            continue;
        }
        let id = Id::new(("theme", theme.name));
        let response = ui.tile(id, place.inset_xy(1.0, -4.0), 9.0);
        if ui.is_painting() {
            preview(ui, id, place, theme, state);
        }
        if response.clicked {
            panel.actions.extend(changes(theme, state));
        }
    }
}

/// What a theme changes.
fn changes(theme: &Theme, state: &State) -> Vec<Action> {
    let mut with = state.settings.clone();
    theme.apply(&mut with.appearance);
    let (before, after) = (state.settings.values(), with.values());
    let entries = SECTIONS.iter().flat_map(|section| section.entries);
    let changed = entries.filter(|entry| before.get(entry.key) != after.get(entry.key));
    changed
        .filter_map(|entry| Some(Action::Set(entry.key, after.get(entry.key)?.clone())))
        .collect()
}

/// Draws what the panel would look like, with a piece of music on it.
fn preview(ui: &mut Ui, id: Id, mut place: Rect, theme: &Theme, state: &State) {
    let mut appearance: settings::Appearance = state.settings.appearance.clone();
    theme.apply(&mut appearance);
    let artwork = state.cover.as_ref().and_then(|cover| cover.accent());
    let look = Look::new(&appearance, artwork, true);
    let chosen = theme.is_on(&state.settings.appearance);
    let mut area = place.cut_top(PREVIEW).inset_xy(5.0, 0.0);
    let shape = Shape::Rounded(area, 8.0.into());
    let lit = ui.ease_bool(id.part("chosen"), chosen, area.inset(-4.0));
    if lit > 0.0 {
        let ring = Shape::Rounded(area.inset(-3.0), 11.0.into());
        ui.canvas.outline(ring, 1.6, ui.look.accent.faded(lit));
    }
    let paint = backdrop::paint(look.background, area, 1.0, &look, &appearance, state);
    ui.canvas.fill(shape, paint);
    let edge = look.text.faded(0.1 + 0.5 * appearance.border / 100.0);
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
        let area = Rect::new(0.0, 0.0, 6.0 * WIDTH, height(6.0 * WIDTH));
        let mut bench = Bench::new(400, 140);
        // The fourth one is light.
        bench.click(3.5 * WIDTH, 25.0, |ui| draw(ui, area, &state, &mut panel));
        let actions = std::mem::take(&mut panel.actions);
        assert!(!actions.is_empty());
        for action in actions {
            let Action::Set(key, value) = action else {
                panic!("{action:?}");
            };
            assert!(state.settings.set(key, &value), "{key}");
        }
        assert!(THEMES[3].is_on(&state.settings.appearance));
        assert!(changes(&THEMES[3], &state).is_empty());
    }

    #[test]
    fn all_of_them_fit() {
        assert_eq!(height(12.0 * WIDTH), PREVIEW + NAME + 2.0 * EDGE);
        assert!(height(10.0) > height(300.0));
    }
}
