//! What was copied, newest first, ready to be used again.

use crate::{Action, Id, Pointer, State, Ui, panel::Panel};
use oriel_core::{clipboard::ClipContent, clipboard::ClipEntry, format};
use oriel_draw::{Align, Icon, Rect};

const ROW: f32 = 34.0;
/// How many characters of a text are shown.
const PREVIEW: usize = 90;

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let entries = state.clips.entries(state.settings.clipboard.pinned_first);
    if entries.is_empty() {
        empty(ui, area);
        return;
    }
    let height = entries.len() as f32 * ROW;
    ui.scroll("clips", area, height, |ui, full| {
        for (index, entry) in entries.iter().enumerate() {
            let row = Rect::new(full.x, full.y + index as f32 * ROW, full.w, ROW);
            if ui.sees(row) {
                draw_row(ui, row, entry, state, panel);
            }
        }
    });
}

fn draw_row(ui: &mut Ui, row: Rect, entry: &ClipEntry, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = Id::new(("clip", entry.id));
    let response = ui.tile(id, row, 8.0);
    ui.point_with(&response, Pointer::Hand);
    if response.clicked {
        panel.actions.push(Action::UseClip(entry.id));
    }
    let mut inside = row.inset_xy(8.0, 0.0);
    let mark = inside.cut_left(18.0);
    inside.cut_left(10.0);
    ui.canvas.icon(
        mark.centered(16.0, 16.0),
        icon(&entry.content),
        look.icons,
        look.dim,
    );
    meta(ui, &mut inside, entry, state);
    ui.text(inside, &preview(entry), &look.text(12.5));
}

/// The app it came from and how long ago, at the right.
fn meta(ui: &mut Ui, inside: &mut Rect, entry: &ClipEntry, state: &State) {
    let look = ui.look;
    let ago = format::ago(entry.created, state.unix);
    let text = match (&entry.source_app, state.settings.clipboard.show_source) {
        (Some(app), true) => format!("{app} · {ago}"),
        _ => ago,
    };
    let style = look.dim(11.0).align(Align::Right);
    let width = ui.canvas.measure(&text, &style, 200.0).w + 4.0;
    let place = inside.cut_right(width.min(inside.w / 2.0));
    ui.text(place, &text, &style);
    if entry.pinned {
        let pin = inside.cut_right(16.0);
        ui.canvas.icon(
            pin.centered(12.0, 12.0),
            Icon::PushPin,
            look.icons,
            look.accent,
        );
    }
    inside.cut_right(6.0);
}

fn preview(entry: &ClipEntry) -> String {
    match &entry.content {
        ClipContent::Text { .. } => entry.content.preview(PREVIEW),
        _ => entry.content.preview(PREVIEW),
    }
}

fn icon(content: &ClipContent) -> Icon {
    match content {
        ClipContent::Text { .. } => Icon::TextAlignLeft,
        ClipContent::Image { .. } => Icon::Image,
        ClipContent::Files { .. } => Icon::Files,
    }
}

/// What is said when there is nothing to show.
fn empty(ui: &mut Ui, area: Rect) {
    let look = ui.look;
    let (title, hint) = (
        "Nothing copied yet",
        "What you copy shows up here, ready to be used again.",
    );
    let place = area.centered(area.w, 44.0);
    let mut rows = place.rows(2, 4.0);
    let (top, bottom) = (rows.next().unwrap(), rows.next().unwrap());
    ui.text(top, title, &look.bold(14.0).align(Align::Center));
    ui.text(bottom, hint, &look.dim(12.0).align(Align::Center));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 230.0);

    fn with_clips(texts: &[&str]) -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.unix = 1_000_000_000;
        for (index, text) in texts.iter().enumerate() {
            let content = ClipContent::Text {
                text: (*text).to_string(),
            };
            state.clips.push(
                content,
                Some("Notes".into()),
                state.unix - 60_000 * index as u64,
            );
        }
        let panel = Panel::new(&state);
        (state, panel)
    }

    fn first_row_middle() -> f32 {
        ROW / 2.0
    }

    #[test]
    fn a_click_uses_the_entry() {
        let (state, mut panel) = with_clips(&["one", "two"]);
        let mut bench = Bench::new(500, 230);
        bench.click(200.0, first_row_middle(), |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        let newest = state.clips.entries(true)[0].id;
        assert_eq!(panel.actions, [Action::UseClip(newest)]);
    }

    #[test]
    fn previews_name_what_is_inside() {
        let (state, _) = with_clips(&["  some   text  "]);
        assert_eq!(preview(state.clips.entries(true)[0]), "some text");
    }
}
