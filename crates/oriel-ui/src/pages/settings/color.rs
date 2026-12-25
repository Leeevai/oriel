//! Settings that are colours.

use super::written;
use crate::{Action, Id, State, Ui, widgets::Start};
use oriel_core::{
    settings::{Accent, Entry, Kind, SECTIONS, Values},
    themes::THEMES,
};
use oriel_draw::{Color, Rect};
use serde_json::{Value, json};

/// The part of a colour that opens its picker.
const SWATCH: f32 = 26.0;
const GAP: f32 = 6.0;

/// How wide a code can be, with the space beside it.
fn code_width(ui: &mut Ui) -> f32 {
    let style = ui.look.text(12.5);
    let widest = ui.canvas.measure("#dddddd", &style, f32::MAX).w.ceil();
    (widest + 22.0).max(80.0)
}

/// How wide what changes a colour is.
pub(super) fn width(ui: &mut Ui) -> f32 {
    code_width(ui) + GAP + SWATCH
}

/// The code, which can be typed, and the colour, which opens a picker.
pub(super) fn control(
    ui: &mut Ui,
    id: Id,
    mut area: Rect,
    entry: &Entry,
    value: &Value,
) -> Option<Value> {
    let swatch = area.cut_right(SWATCH).centered(SWATCH, 22.0);
    area.cut_right(GAP);
    let typed = written(ui, id, area.centered(area.w, 25.0), entry, value, "");
    ui.swatch(id, swatch, shown(ui, value));
    typed
}

/// The picker below that, if it is open: in a row, so far from its top.
pub(super) fn pick(
    ui: &mut Ui,
    id: Id,
    (row, above): (Rect, f32),
    entry: &Entry,
    values: &Values,
    state: &State,
) -> Option<Value> {
    let color = shown(ui, values.get(entry.key)?);
    let starts = || starts(entry, values, state);
    let Color { r, g, b, .. } = ui.picker(id, row, above, color, starts)?;
    Some(json!(format!("#{r:02x}{g:02x}{b:02x}")))
}

fn shown(ui: &Ui, value: &Value) -> Color {
    let color = value.as_str().and_then(Color::from_hex);
    color.unwrap_or(ui.look.accent)
}

/// What else has to change if somebody chooses a colour, or it would do nothing.
pub(super) fn along(entry: &Entry, values: &Values) -> Option<Action> {
    let from = "appearance.accent_from";
    let own = json!(Accent::Custom);
    let hidden = entry.key == "appearance.accent" && values.get(from) != Some(&own);
    hidden.then_some(Action::Set(from, own))
}

/// Colours that somebody may want: the one of what is playing, those of other settings, and
/// the accents of the themes.
fn starts(entry: &Entry, values: &Values, state: &State) -> Vec<Start> {
    let playing = state.cover.as_ref().and_then(|cover| cover.accent());
    let playing = playing.map(|color| ("What is playing", color));
    let entries = SECTIONS.iter().flat_map(|section| section.entries);
    let others = entries.filter(|other| other.kind == Kind::Color && other.key != entry.key);
    let others = others.filter_map(|other| {
        let color = values.get(other.key)?.as_str().and_then(Color::from_hex)?;
        Some((other.name(), color))
    });
    let themes = THEMES
        .iter()
        .filter_map(|theme| Some((theme.name, Color::from_hex(theme.accent())?)));
    let mut starts: Vec<Start> = Vec::new();
    for (name, color) in playing.into_iter().chain(others).chain(themes) {
        if starts.iter().all(|start| start.color != color) {
            starts.push(Start { color, name });
        }
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::super::{ROW, draw};
    use super::*;
    use crate::{Screen, bench::Bench, panel::Panel, spoken::Spoken};
    use oriel_core::settings::{self, Settings};
    use oriel_draw::Size;

    fn fresh() -> State {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        State::new(Settings::default(), screen)
    }

    #[test]
    fn there_are_colours_of_everything_to_begin_with() {
        let state = fresh();
        let entry = settings::entry("stats.cpu_color").unwrap();
        let starts = starts(entry, &state.settings.values(), &state);
        let names: Vec<&str> = starts.iter().map(|start| start.name).collect();
        assert_eq!(
            names[..3],
            ["Background colour", "Second colour", "Accent colour"]
        );
        assert!(names.contains(&"GPU colour") && names.contains(&"Neon"));
        assert!(!names.contains(&"CPU colour"), "that is what is picked");
        // The first theme has the accent that is set already.
        assert!(!names.contains(&THEMES[0].name));
    }

    /// What can be seen once the picker in the second row of a page this high is open.
    fn opened(height: f32) -> Spoken {
        let state = fresh();
        let mut panel = Panel::new(&state);
        panel.local.settings_search = "accent colour".into();
        let area = Rect::new(0.0, 0.0, 500.0, height);
        let mut bench = Bench::new(500, height as usize);
        let mut page = |ui: &mut Ui| draw(ui, area, &state, &mut panel);
        bench.paint(&mut page);
        // Below the title and another row.
        bench.click(500.0 - 25.0, 26.0 + 1.5 * ROW, &mut page);
        for _ in 0..80 {
            bench.paint(&mut page);
            bench.now += 0.02;
        }
        assert!(bench.memory.wakes.is_empty(), "nothing moves");
        bench.describe(&mut page)
    }

    fn height_of(name: &str, spoken: &Spoken) -> f32 {
        let parts = spoken.parts.iter().filter(|part| part.name == name);
        parts.map(|part| part.area.h).fold(0.0, f32::max)
    }

    #[test]
    fn a_picker_that_opens_at_the_lower_edge_comes_into_sight() {
        let spoken = opened(210.0);
        for (name, height) in [
            ("Accent colour", 25.0),
            ("Hue", 22.0),
            ("Background colour", 26.0),
        ] {
            assert_eq!(height_of(name, &spoken), height, "{name} in\n{spoken}");
        }
    }

    #[test]
    fn the_code_stays_in_sight_where_there_is_little_room() {
        let spoken = opened(160.0);
        for (name, height) in [("Accent colour", 25.0), ("Saturation", 48.0), ("Hue", 22.0)] {
            assert_eq!(height_of(name, &spoken), height, "{name} in\n{spoken}");
        }
        assert!(height_of("Background colour", &spoken) < 26.0, "\n{spoken}");
    }
}
