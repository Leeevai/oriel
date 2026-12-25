//! Everything that can be changed, section by section.

use crate::{Id, Pointer, State, Ui, panel::Panel};
use oriel_core::settings::{SECTIONS, Section};
use oriel_draw::{Icon, Rect};

const SECTION_ROW: f32 = 28.0;
const SIDE: f32 = 128.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let side = area.cut_left(SIDE);
    area.cut_left(14.0);
    sections(ui, side, panel);
    let section = &SECTIONS[panel.local.section.min(SECTIONS.len() - 1)];
    let look = ui.look;
    ui.text(area.cut_top(16.0), section.about, &look.dim(11.0));
    area.cut_top(6.0);
    let _ = (section, state, area);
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
}
