//! Files put aside for a moment, to be dragged, shared or opened.

use super::files;
use crate::{Action, Id, Pointer, State, Ui, panel::Panel};
use oriel_core::{format, shelf::ShelfItem};
use oriel_draw::{Align, Icon, Picture, Rect, Shape};

/// Width of the place to send files from.
const SEND: f32 = 104.0;
const TILE: f32 = 76.0;
const GAP: f32 = 4.0;
/// Longest side of the picture of a file.
const PICTURE: f32 = 46.0;
/// How far the pointer goes with the button held before a file is dragged.
const DRAG_START: f32 = 8.0;

/// Where files that are held over the page would go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Target {
    #[default]
    Shelf,
    /// To people nearby, right away.
    Send,
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let send = area.cut_left(SEND);
    area.cut_left(10.0);
    if let Some(at) = panel.local.dropping {
        let over_send = send.inset(-5.0).contains(at);
        let target = if over_send {
            Target::Send
        } else {
            Target::Shelf
        };
        if std::mem::replace(&mut panel.local.target, target) != target {
            ui.redraw_everything();
        }
    }
    send_zone(ui, send, state, panel);
    shelf_zone(ui, area, state, panel);
}

/// Draws the ground of a zone. Returns how much it is lit up for files that are
/// held over it.
fn ground(ui: &mut Ui, area: Rect, zone: Target, panel: &Panel) -> f32 {
    let look = ui.look;
    let over = panel.local.dropping.is_some();
    let aimed = over && panel.local.target == zone;
    let id = Id::new(("zone", zone as u8));
    let near = ui.ease_bool(id, over, area);
    let lit = ui.ease_bool(id.part("aimed"), aimed, area);
    let shape = Shape::Rounded(area, 14.0.into());
    let fill = look.fill.mix(look.accent.faded(0.26), lit);
    ui.canvas.fill(shape, fill);
    if near > 0.0 {
        let line = look.accent.faded(near * (0.35 + 0.5 * lit));
        ui.canvas.outline(shape, 1.5, line);
    }
    lit
}

/// The place to drop files that go to people nearby. A click sends the shelf.
fn send_zone(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let lit = ground(ui, area, Target::Send, panel);
    let id = Id::new("send");
    let can = !state.shelf.is_empty();
    let mut response = ui.interact(id, area);
    let hovered = can && response.hovered;
    if can {
        ui.focusable(id, area, &mut response);
        ui.point_with(&response, Pointer::Hand);
        ui.focus_ring(&response, area, 14.0);
        if response.clicked {
            panel.actions.push(Action::Share(state.shelf.paths()));
        }
    }
    let bright = ui.ease_bool(id, hovered, area);
    ui.canvas.rounded(area, 14.0, look.fill.faded(bright));
    let mut rows = area.centered(area.w - 12.0, 76.0);
    let give = ui.pressed(id, &response, area);
    let size = 32.0 * (1.0 + 0.16 * lit + 0.05 * bright - 0.08 * give);
    let mark = rows.cut_top(40.0).centered(size, size);
    ui.canvas
        .icon(mark, Icon::Broadcast, look.icons, look.accent);
    rows.cut_top(3.0);
    ui.text(
        rows.cut_top(17.0),
        share_name(),
        &look.bold(12.5).align(Align::Center),
    );
    let hint = match (panel.local.dropping, state.shelf.len()) {
        (Some(_), _) => String::from("Drop to send"),
        (None, 0) => String::from("Drop files here"),
        (None, 1) => String::from("Send 1 file"),
        (None, count) => format!("Send {count} files"),
    };
    ui.text(rows, &hint, &look.dim(10.5).align(Align::Center));
}

/// The files themselves.
fn shelf_zone(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    ground(ui, area, Target::Shelf, panel);
    let items = state.shelf.items();
    if items.is_empty() {
        empty(ui, area, panel);
        return;
    }
    let side = area.cut_right(34.0);
    let place = side.centered(28.0, 28.0);
    let response = ui.icon_button("clear-shelf", place, Icon::Broom, 15.0, false);
    ui.tip(&response, place, "Take everything off the shelf");
    if response.clicked {
        panel.actions.push(Action::ClearShelf);
    }
    let mut row = area.inset_xy(0.0, 6.0);
    row.cut_left(6.0);
    let width = items.len() as f32 * (TILE + GAP) - GAP;
    ui.scroll_across("shelf", row, width, |ui, whole| {
        for (index, item) in items.iter().enumerate() {
            let left = index as f32 * (TILE + GAP);
            let tile = Rect::new(whole.x + left, whole.y, TILE, whole.h);
            if ui.sees(tile) {
                // The others close the gap when one is taken off.
                let id = Id::new(("shelf-place", item.id));
                let x = whole.x + ui.ease_from(id, left, left, 0.22, whole);
                draw_tile(ui, Rect { x, ..tile }, item, state, panel);
            }
        }
    });
}

fn draw_tile(ui: &mut Ui, tile: Rect, item: &ShelfItem, state: &State, panel: &mut Panel) {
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
    let done = ui.actions(id, &response, || {
        let path = item.path.clone();
        let paths = vec![path.clone()];
        vec![
            (Icon::ArrowSquareOut, "Open", Action::Open(path.clone())),
            (Icon::FolderOpen, files::REVEAL, Action::Reveal(path)),
            (Icon::Copy, "Copy", Action::CopyFiles(paths.clone())),
            (Icon::Broadcast, share_name(), Action::Share(paths)),
            (
                Icon::XCircle,
                "Take off the shelf",
                Action::Unshelve(item.id),
            ),
        ]
    });
    panel.actions.extend(done);
    let mut inside = tile.inset_xy(5.0, 0.0).centered(tile.w - 10.0, 90.0);
    let size = PICTURE * (1.0 - 0.06 * ui.pressed(id, &response, tile));
    let mark = inside.cut_top(56.0).centered(size, size);
    match state.pictures.get(&item.path) {
        Some(picture) => ui.canvas.picture(fitted(mark, picture), 4.0, picture),
        None => ui
            .canvas
            .icon(mark.inset(5.0), icon(item), look.icons, look.text),
    }
    inside.cut_top(3.0);
    let style = look.text(11.0).align(Align::Center);
    let name = ui.shortened(&item.name, &style, inside.w);
    ui.text(inside.cut_top(15.0), &name, &style);
    let size = if item.is_dir {
        String::from("Folder")
    } else {
        format::file_size(item.size)
    };
    ui.text(inside, &size, &look.dim(10.0).align(Align::Center));
    if response.hovered {
        let corner = Rect::new(tile.right() - 22.0, tile.y + 2.0, 20.0, 20.0);
        let off = ui.icon_button(id.part("off"), corner, Icon::XCircle, 14.0, false);
        ui.tip(&off, corner, "Take off the shelf");
        if off.clicked {
            panel.actions.push(Action::Unshelve(item.id));
        }
    }
}

/// The largest place in the middle of `area` that has the shape of a picture.
fn fitted(area: Rect, picture: &Picture) -> Rect {
    let (w, h) = (
        picture.pixels().width() as f32,
        picture.pixels().height() as f32,
    );
    let scale = (area.w / w.max(1.0)).min(area.h / h.max(1.0));
    area.centered(w * scale, h * scale)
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
        Icon::Folder
    } else {
        files::icon(&item.name)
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
    let title_text = if panel.local.dropping.is_some() {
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
    /// Where the first file begins.
    const LEFT: f32 = SEND + 10.0 + 6.0;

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
    fn a_double_click_opens_the_file() {
        let (state, mut panel) = with_files(&["a.txt"]);
        let mut bench = Bench::new(500, 110);
        bench.send(crate::Event::Moved(Point::new(LEFT + 36.0, 55.0)), |ui| {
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
        bench.click(LEFT + TILE - 12.0, 18.0, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.actions, [Action::Unshelve(id)]);
        panel.actions.clear();
        bench.click(500.0 - 17.0, 55.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::ClearShelf]);
    }

    #[test]
    fn the_second_button_offers_what_can_be_done_with_a_file() {
        let (state, mut panel) = with_files(&["a.txt"]);
        let mut bench = Bench::new(500, 300);
        let mut page = |ui: &mut Ui| {
            draw(ui, AREA, &state, &mut panel);
            ui.overlays(Rect::new(0.0, 0.0, 500.0, 300.0));
        };
        let at = |y: f32| crate::Event::Moved(Point::new(LEFT + 36.0, y));
        let press = |button| crate::Event::Pressed {
            button,
            clicks: 1,
            held: crate::Modifiers::default(),
        };
        bench.send(at(55.0), &mut page);
        bench.send(press(crate::Button::Secondary), &mut page);
        bench.paint(&mut page);
        // The second of the rows that are 25 high, below the pointer.
        bench.click(LEFT + 60.0, 55.0 + 9.0 + 37.0, &mut page);
        bench.send(crate::Event::Left, &mut page);
        assert_eq!(panel.actions, [Action::Reveal("/tmp/a.txt".into())]);
    }

    #[test]
    fn pulling_a_file_away_drags_it_once() {
        let (state, mut panel) = with_files(&["a.txt"]);
        let mut bench = Bench::new(500, 110);
        let mut send =
            |event, panel: &mut Panel| bench.send(event, |ui| draw(ui, AREA, &state, panel));
        let at = |x: f32| crate::Event::Moved(Point::new(LEFT + x, 55.0));
        send(at(36.0), &mut panel);
        send(
            crate::Event::Pressed {
                button: crate::Button::Primary,
                clicks: 1,
                held: crate::Modifiers::default(),
            },
            &mut panel,
        );
        send(at(40.0), &mut panel);
        assert!(panel.actions.is_empty(), "a small move is not a drag");
        send(at(60.0), &mut panel);
        send(at(80.0), &mut panel);
        assert_eq!(panel.actions, [Action::Drag(vec!["/tmp/a.txt".into()])]);
    }

    #[test]
    fn pictures_keep_their_shape() {
        let picture = Picture::new(oriel_draw::Pixmap::new(200, 100));
        let place = fitted(Rect::new(10.0, 10.0, 40.0, 40.0), &picture);
        assert_eq!(place, Rect::new(10.0, 20.0, 40.0, 20.0));
    }

    #[test]
    fn files_go_where_they_are_held() {
        let (state, mut panel) = with_files(&[]);
        let mut bench = Bench::new(500, 110);
        for (x, target) in [
            (300.0, Target::Shelf),
            (50.0, Target::Send),
            (SEND + 9.0, Target::Shelf),
        ] {
            panel.local.dropping = Some(Point::new(x, 55.0));
            bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
            assert_eq!(panel.local.target, target, "at {x}");
        }
        bench.click(SEND / 2.0, 55.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert!(panel.actions.is_empty(), "there is nothing to send");
    }

    #[test]
    fn sharing_sends_every_path() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt"]);
        let mut bench = Bench::new(500, 110);
        bench.click(SEND / 2.0, 55.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(
            panel.actions,
            [Action::Share(vec![
                "/tmp/a.txt".into(),
                "/tmp/b.txt".into()
            ])]
        );
    }
}
