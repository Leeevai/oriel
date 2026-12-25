//! Files put aside for a moment, to be dragged, shared or opened.

use crate::{Action, Id, Pointer, State, Ui, panel::Panel, widgets::Tone};
use oriel_core::{format, shelf::ShelfItem};
use oriel_draw::{Align, Icon, Rect};

const TILE: f32 = 72.0;
const GAP: f32 = 6.0;
/// How far the pointer goes with the button held before a file is dragged.
const DRAG_START: f32 = 8.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    if panel.local.dropping {
        let look = ui.look;
        let shape = oriel_draw::Shape::Rounded(area.inset(1.0), 12.0.into());
        ui.canvas.outline(shape, 2.0, look.accent.faded(0.8));
        ui.canvas.fill(shape, look.accent.faded(0.08));
    }
    if !state.shelf.is_empty() {
        let side = area.cut_right(92.0);
        area.cut_right(10.0);
        buttons(ui, side, state, panel);
    }
    let items = state.shelf.items();
    if items.is_empty() {
        empty(ui, area, panel);
        return;
    }
    let fit = ((area.w + GAP) / (TILE + GAP)).floor().max(1.0) as usize;
    let shown = if items.len() > fit {
        fit - 1
    } else {
        items.len()
    };
    let mut place = area;
    for item in &items[..shown] {
        let tile = place.cut_left(TILE);
        place.cut_left(GAP);
        draw_tile(ui, tile, item, panel);
    }
    if shown < items.len() {
        let rest = place.cut_left(TILE);
        let look = ui.look;
        ui.canvas.rounded(rest, 10.0, look.fill);
        let text = format!("+{}", items.len() - shown);
        ui.text(rest, &text, &look.bold(16.0).align(Align::Center));
    }
}

fn draw_tile(ui: &mut Ui, tile: Rect, item: &ShelfItem, panel: &mut Panel) {
    let look = ui.look;
    let id = Id::new(("shelf", item.id));
    let response = ui.tile(id, tile, 10.0);
    ui.point_with(&response, Pointer::Hand);
    ui.tip(&response, tile, &item.path);
    if response.pressed == Some(2) {
        panel.actions.push(Action::Open(item.path.clone()));
    }
    if let Some(at) = response.drag {
        let started = *panel.local.press.get_or_insert(at);
        if started.distance(at) > DRAG_START && !panel.local.dragging {
            panel.local.dragging = true;
            panel.actions.push(Action::Drag(vec![item.path.clone()]));
        }
    } else if response.hovered || !response.held {
        panel.local.press = None;
        panel.local.dragging = false;
    }
    if response.hovered {
        let corner = Rect::new(tile.right() - 22.0, tile.y + 2.0, 20.0, 20.0);
        let off = ui.icon_button(id.part("off"), corner, Icon::XCircle, 14.0, false);
        ui.tip(&off, corner, "Take off the shelf");
        if off.clicked {
            panel.actions.push(Action::Unshelve(item.id));
        }
    }
    let mut inside = tile.inset_xy(4.0, 6.0);
    let mark = inside.cut_top(34.0);
    ui.canvas
        .icon(mark.centered(30.0, 30.0), icon(item), look.icons, look.text);
    inside.cut_top(4.0);
    let name = inside.cut_top(28.0);
    ui.text(
        name,
        &item.name,
        &look.text(11.0).align(Align::Center).lines(2),
    );
    let size = if item.is_dir {
        String::from("Folder")
    } else {
        format::bytes(item.size)
    };
    ui.text(inside, &size, &look.dim(10.0).align(Align::Center));
}

/// What can be done with everything on the shelf.
fn buttons(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let mut rows = area.centered(area.w, 64.0).rows(2, 8.0);
    let (share, clear) = (rows.next().unwrap(), rows.next().unwrap());
    if ui.button("share-shelf", share, share_name(), Tone::Accent) {
        panel.actions.push(Action::Share(state.shelf.paths()));
    }
    if ui.button("clear-shelf", clear, "Clear", Tone::Plain) {
        panel.actions.push(Action::ClearShelf);
    }
}

/// What sharing is called here.
fn share_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "AirDrop"
    } else {
        "Share"
    }
}

fn icon(item: &ShelfItem) -> Icon {
    if item.is_dir {
        return Icon::Folder;
    }
    let extension = item
        .name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "svg" | "bmp" | "tiff" => Icon::Image,
        "mp4" | "mov" | "mkv" | "avi" | "webm" => Icon::FilmStrip,
        "mp3" | "m4a" | "flac" | "wav" | "aac" | "ogg" => Icon::MusicNote,
        "txt" | "md" | "rtf" | "doc" | "docx" | "pdf" | "pages" => Icon::FileText,
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "go" | "java" | "swift" | "sh" => {
            Icon::Code
        }
        "zip" | "tar" | "gz" | "7z" | "dmg" | "rar" => Icon::Stack,
        _ => Icon::File,
    }
}

fn empty(ui: &mut Ui, area: Rect, panel: &Panel) {
    let look = ui.look;
    let place = area.centered(area.w, 70.0);
    let mut rows = place.rows(3, 2.0);
    let (mark, title, hint) = (
        rows.next().unwrap(),
        rows.next().unwrap(),
        rows.next().unwrap(),
    );
    ui.canvas
        .icon(mark.centered(22.0, 22.0), Icon::Tray, look.icons, look.dim);
    let title_text = if panel.local.dropping {
        "Let go to keep them here"
    } else {
        "Drop files here"
    };
    ui.text(title, title_text, &look.bold(13.5).align(Align::Center));
    ui.text(
        hint,
        "They stay until you drag them out or share them.",
        &look.dim(11.5).align(Align::Center),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::{Point, Size};

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 110.0);

    fn with_files(names: &[&str]) -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        for name in names {
            state.shelf.add(&format!("/tmp/{name}"), 1234, false, 0);
        }
        let panel = Panel::new(&state);
        (state, panel)
    }

    #[test]
    fn icons_follow_the_kind_of_file() {
        let (state, _) = with_files(&["photo.JPG", "notes.txt", "song.mp3", "thing"]);
        let icons: Vec<Icon> = state.shelf.items().iter().map(icon).collect();
        assert_eq!(
            icons,
            [Icon::Image, Icon::FileText, Icon::MusicNote, Icon::File]
        );
    }

    #[test]
    fn a_double_click_opens_the_file() {
        let (state, mut panel) = with_files(&["a.txt"]);
        let mut bench = Bench::new(500, 110);
        bench.send(crate::Event::Moved(Point::new(36.0, 55.0)), |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        bench.send(
            crate::Event::Pressed {
                button: crate::Button::Primary,
                clicks: 2,
                held: crate::Modifiers::default(),
            },
            |ui| draw(ui, AREA, &state, &mut panel),
        );
        assert_eq!(panel.actions, [Action::Open("/tmp/a.txt".into())]);
    }

    #[test]
    fn the_corner_takes_a_file_off_and_clear_takes_all() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt"]);
        let mut bench = Bench::new(500, 110);
        let id = state.shelf.items()[0].id;
        bench.click(TILE - 12.0, 12.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::Unshelve(id)]);
        panel.actions.clear();
        bench.click(500.0 - 46.0, 55.0 + 18.0, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.actions, [Action::ClearShelf]);
    }

    #[test]
    fn pulling_a_file_away_drags_it_once() {
        let (state, mut panel) = with_files(&["a.txt"]);
        let mut bench = Bench::new(500, 110);
        let mut send =
            |event, panel: &mut Panel| bench.send(event, |ui| draw(ui, AREA, &state, panel));
        send(crate::Event::Moved(Point::new(36.0, 55.0)), &mut panel);
        send(
            crate::Event::Pressed {
                button: crate::Button::Primary,
                clicks: 1,
                held: crate::Modifiers::default(),
            },
            &mut panel,
        );
        send(crate::Event::Moved(Point::new(40.0, 55.0)), &mut panel);
        assert!(panel.actions.is_empty(), "a small move is not a drag");
        send(crate::Event::Moved(Point::new(60.0, 55.0)), &mut panel);
        send(crate::Event::Moved(Point::new(80.0, 55.0)), &mut panel);
        assert_eq!(panel.actions, [Action::Drag(vec!["/tmp/a.txt".into()])]);
    }

    #[test]
    fn sharing_sends_every_path() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt"]);
        let mut bench = Bench::new(500, 110);
        bench.click(500.0 - 46.0, 55.0 - 18.0, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(
            panel.actions,
            [Action::Share(vec![
                "/tmp/a.txt".into(),
                "/tmp/b.txt".into()
            ])]
        );
    }
}
