//! Everything that can be changed, section by section.

use crate::{Action, Id, Pointer, State, Ui, panel::Panel, widgets::Field};
use oriel_core::settings::{Entry, Kind, SECTIONS, Section};
use oriel_draw::{Align, Color, Icon, Rect};
use serde_json::{Value, json};

const SECTION_ROW: f32 = 28.0;
const SIDE: f32 = 128.0;
const ENTRY_ROW: f32 = 32.0;
const TALL_ROW: f32 = 48.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let side = area.cut_left(SIDE);
    area.cut_left(14.0);
    sections(ui, side, panel);
    let section = &SECTIONS[panel.local.section.min(SECTIONS.len() - 1)];
    let look = ui.look;
    ui.text(area.cut_top(16.0), section.about, &look.dim(11.0));
    area.cut_top(6.0);
    entries(ui, area, section, state, panel);
}

/// The list of sections at the left.
fn sections(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let look = ui.look;
    let height = SECTIONS.len() as f32 * SECTION_ROW;
    ui.scroll("sections", area, height, |ui, full| {
        for (index, section) in SECTIONS.iter().enumerate() {
            let row = Rect::new(
                full.x,
                full.y + index as f32 * SECTION_ROW,
                full.w,
                SECTION_ROW,
            );
            if !ui.sees(row) {
                continue;
            }
            let chosen = index == panel.local.section;
            let id = Id::new(("section", section.id));
            if chosen {
                ui.canvas.rounded(row, 8.0, look.fill);
            }
            let response = ui.tile(id, row, 8.0);
            ui.point_with(&response, Pointer::Hand);
            if response.clicked && !chosen {
                panel.local.section = index;
                ui.redraw(full);
            }
            let mut inside = row.inset_xy(8.0, 0.0);
            let mark = inside.cut_left(18.0);
            inside.cut_left(8.0);
            let color = if chosen { look.accent } else { look.dim };
            ui.canvas
                .icon(mark.centered(15.0, 15.0), icon(section), look.icons, color);
            let style = if chosen {
                look.bold(12.5)
            } else {
                look.text(12.5)
            };
            ui.text(inside, section.title, &style);
        }
    });
}

fn icon(section: &Section) -> Icon {
    match section.icon {
        "gear-six" => Icon::GearSix,
        "paint-brush" => Icon::PaintBrush,
        "app-window" => Icon::AppWindow,
        "music-notes" => Icon::MusicNotes,
        "clipboard-text" => Icon::ClipboardText,
        "chart-line" => Icon::ChartLine,
        "tray" => Icon::Tray,
        "keyboard" => Icon::Keyboard,
        _ => Icon::SlidersHorizontal,
    }
}

/// The settings of one section, each with the control that changes it.
fn entries(ui: &mut Ui, area: Rect, section: &Section, state: &State, panel: &mut Panel) {
    let height: f32 = section.entries.iter().map(row_height).sum();
    ui.scroll(("entries", section.id), area, height, |ui, full| {
        let mut y = full.y;
        for entry in section.entries {
            let row = Rect::new(full.x, y, full.w, row_height(entry));
            y += row.h;
            if ui.sees(row) {
                draw_entry(ui, row, entry, state, panel);
            }
        }
    });
}

fn row_height(entry: &Entry) -> f32 {
    match entry.kind {
        Kind::Number { .. } | Kind::Order(_) => TALL_ROW,
        _ => ENTRY_ROW,
    }
}

fn draw_entry(ui: &mut Ui, row: Rect, entry: &Entry, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = Id::new(("setting", entry.key));
    let mut inside = row.inset_xy(0.0, 2.0);
    let value = state.settings.get(entry.key).unwrap_or(Value::Null);
    let label = match entry.kind {
        Kind::Number { .. } | Kind::Order(_) => inside.cut_top(18.0),
        _ => inside.cut_left(inside.w * 0.5),
    };
    let named = ui.interact(id.part("label"), label);
    ui.tip(&named, label, entry.help);
    ui.text(label, entry.label, &look.text(12.5));
    let changed = match entry.kind {
        Kind::Toggle => {
            let on = value.as_bool().unwrap_or(false);
            let place = Rect::new(inside.right() - 40.0, inside.y, 40.0, inside.h);
            ui.switch(id, place, on).map(Value::Bool)
        }
        Kind::Number {
            min,
            max,
            step,
            unit,
        } => {
            let number = value.as_f64().unwrap_or(min);
            let shown = if step >= 1.0 {
                format!("{number:.0}{unit}")
            } else {
                format!("{number}{unit}")
            };
            let style = look.dim(11.0).digits().align(Align::Right);
            let width = ui.canvas.measure(&shown, &style, 100.0).w + 2.0;
            ui.text(
                Rect::new(label.right() - width, label.y, width, label.h),
                &shown,
                &style,
            );
            let picked = ui.slider(
                id,
                inside,
                number as f32,
                min as f32..=max as f32,
                step as f32,
            );
            picked.map(|number| {
                if step >= 1.0 {
                    json!(f64::from(number).round() as i64)
                } else {
                    json!(f64::from(number))
                }
            })
        }
        Kind::Choice(options) => {
            let labels: Vec<&str> = options.iter().map(|(_, label)| *label).collect();
            let chosen = options
                .iter()
                .position(|(stored, _)| Some(*stored) == value.as_str())
                .unwrap_or(0);
            let place = Rect::new(inside.right() - 150.0, inside.y, 150.0, inside.h);
            ui.menu(id, place, &labels, chosen)
                .map(|index| Value::String(options[index].0.to_string()))
        }
        Kind::Order(options) => order(ui, id, inside, options, &value),
        Kind::Color => color(ui, id, inside, &value),
        Kind::Text | Kind::List | Kind::Font | Kind::Screen | Kind::Shortcut => {
            let text = match &value {
                Value::Array(items) => items
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                Value::String(text) => text.clone(),
                _ => String::new(),
            };
            let hint = match entry.kind {
                Kind::List => "Names, with commas between",
                Kind::Font => "Inter",
                Kind::Screen => "Main screen",
                Kind::Shortcut => "None",
                _ => "",
            };
            let field = Field {
                hint,
                ..Field::default()
            };
            let edited = ui.field(id, inside, &text, field);
            edited.text.map(|text| match entry.kind {
                Kind::List => json!(
                    text.split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .collect::<Vec<_>>()
                ),
                _ => Value::String(text.trim().to_string()),
            })
        }
    };
    if let Some(value) = changed {
        panel.actions.push(Action::Set(entry.key, value));
    }
}

/// A swatch and the hex code, which can be typed.
fn color(ui: &mut Ui, id: Id, mut area: Rect, value: &Value) -> Option<Value> {
    let hex = value.as_str().unwrap_or("#000000");
    let swatch = area.cut_right(26.0);
    area.cut_right(6.0);
    let look = ui.look;
    let shown = Color::from_hex(hex).unwrap_or(look.accent);
    ui.canvas.rounded(swatch.centered(22.0, 22.0), 6.0, shown);
    ui.canvas.outline(
        oriel_draw::Shape::Rounded(swatch.centered(22.0, 22.0), 6.0.into()),
        1.0,
        look.line,
    );
    let field = area.cut_right(92.0);
    let edited = ui.field(id, field, hex, Field::default());
    let text = edited.text?;
    let text = text.trim();
    Color::from_hex(text).map(|_| Value::String(text.to_lowercase()))
}

/// Options that can be turned on and put in an order: a row of chips.
/// Clicking one turns it off, or on again at the end.
fn order(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    options: &[(&str, &str)],
    value: &Value,
) -> Option<Value> {
    let look = ui.look;
    let chosen: Vec<&str> = value
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut x = area.x;
    let mut result = None;
    for (stored, label) in options {
        let on = chosen.contains(stored);
        let width = ui.canvas.measure(label, &look.text(11.5), 200.0).w + 20.0;
        let chip = Rect::new(x, area.y, width, area.h.min(24.0));
        x += width + 6.0;
        if x > area.right() + 1.0 {
            break;
        }
        let response = ui.tile(id.part(stored), chip, 12.0);
        ui.point_with(&response, Pointer::Hand);
        let (fill, text) = if on {
            (look.accent.faded(0.25), look.text)
        } else {
            (look.fill, look.dim)
        };
        ui.canvas.rounded(chip, 12.0, fill);
        let style = oriel_draw::TextStyle {
            color: text,
            ..look.text(11.5).align(Align::Center)
        };
        ui.text(chip, label, &style);
        if response.clicked {
            let mut next: Vec<&str> = chosen
                .iter()
                .copied()
                .filter(|name| name != stored)
                .collect();
            if !on {
                next.push(stored);
            }
            result = Some(json!(next));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 260.0);

    fn fresh() -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let state = State::new(Settings::default(), screen);
        let panel = Panel::new(&state);
        (state, panel)
    }

    #[test]
    fn every_section_has_an_icon_of_its_own() {
        let icons: Vec<Icon> = SECTIONS.iter().map(icon).collect();
        for (index, one) in icons.iter().enumerate() {
            assert!(!icons[..index].contains(one), "{}", SECTIONS[index].title);
            assert_ne!(*one, Icon::SlidersHorizontal, "{}", SECTIONS[index].title);
        }
    }

    #[test]
    fn clicking_a_section_shows_it() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 260);
        bench.click(60.0, SECTION_ROW * 2.5, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.local.section, 2);
    }

    #[test]
    fn a_switch_sets_the_setting() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 260);
        // The first section's first entry is a toggle, at the right of its row.
        assert!(matches!(SECTIONS[0].entries[0].kind, Kind::Toggle));
        let x = 500.0 - 20.0;
        let y = 16.0 + 6.0 + ENTRY_ROW / 2.0;
        bench.click(x, y, |ui| draw(ui, AREA, &state, &mut panel));
        let key = SECTIONS[0].entries[0].key;
        let was = state.settings.get(key).unwrap().as_bool().unwrap();
        assert_eq!(panel.actions, [Action::Set(key, Value::Bool(!was))]);
    }

    #[test]
    fn chips_take_an_option_out_and_put_it_back_at_the_end() {
        let options = [("a", "A"), ("b", "B"), ("c", "C")];
        let value = json!(["a", "b", "c"]);
        let mut bench = Bench::new(500, 40);
        let area = Rect::new(0.0, 0.0, 500.0, 24.0);
        let id = Id::new("order");
        let first = bench.click(14.0, 12.0, |ui| order(ui, id, area, &options, &value));
        assert_eq!(first, Some(json!(["b", "c"])));
        let back = bench.click(14.0, 12.0, |ui| {
            order(ui, id, area, &options, &json!(["b", "c"]))
        });
        assert_eq!(back, Some(json!(["b", "c", "a"])));
    }
}
