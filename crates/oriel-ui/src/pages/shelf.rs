//! Files put aside for a moment, to be dragged, shared or opened.

use super::{files, nothing};
use crate::{Action, Event, Id, Key, Modifiers, Pointer, State, Ui, panel::Panel, widgets::each};
use oriel_core::{format, shelf::ShelfItem};
use oriel_draw::{Align, Icon, Picture, Rect, Shape, TextStyle};

/// Width of the place to send files from, and the most of the page that it takes.
const SEND: f32 = 104.0;
const SHARE: f32 = 0.34;
/// How wide a file is at least, and at most.
const TILE: (f32, f32) = (80.0, 112.0);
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
    // Large letters need all of it.
    let send = area.cut_left(SEND.min((SHARE * area.w).max(80.0 * ui.look.type_scale)));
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
    let fill = look.card.mix(look.accent.faded(0.26), lit);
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
    ui.canvas.rounded(area, 14.0, look.card.faded(bright));
    let why = state.unsent.as_deref();
    let why = why.filter(|_| panel.local.dropping.is_none());
    let more = 13.0 * ui.ease_bool(id.part("why"), why.is_some(), area);
    let mut rows = area.centered(area.w - 12.0, 76.0 + more);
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
    if let Some(why) = why {
        let style = TextStyle {
            color: ui.legible(look.warning, rows, look.card),
            ..look.text(10.5).align(Align::Center).lines(2)
        };
        ui.text(rows, why, &style);
        return;
    }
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
    let wide = tile_width(items.len(), row.w);
    let width = items.len() as f32 * (wide + GAP) - GAP;
    show_new(ui, row, wide, items, panel);
    press_keys(ui, row, wide, items, panel);
    let tabbed = ui.memory.tabbed();
    ui.scroll_across("shelf", row, width, |ui, whole| {
        let w = ui.ease_from(Id::new("shelf-tiles"), wide, wide, 0.22, whole);
        for (index, item) in items.iter().enumerate() {
            let left = index as f32 * (wide + GAP);
            let tile = Rect::new(whole.x + left, whole.y, wide, whole.h);
            // The keyboard can be ahead of what is in sight.
            if ui.sees(tile) || tabbed == Some(tile_id(item)) {
                // The others close the gap when one is taken off.
                let id = Id::new(("shelf-place", item.id));
                let x = whole.x + ui.ease_from(id, left, left, 0.22, whole);
                draw_tile(ui, Rect { x, w, ..tile }, item, state, panel);
            }
        }
    });
}

/// Goes to files that have come since the page was shown last. They are at the end.
fn show_new(ui: &mut Ui, row: Rect, wide: f32, items: &[ShelfItem], panel: &mut Panel) {
    let newest = items.iter().map(|item| item.id).max();
    let known = std::mem::replace(&mut panel.local.newest_file, newest);
    let is_new = |item: &ShelfItem| known.is_some_and(|known| item.id > known);
    if let Some(first) = items.iter().position(is_new) {
        let left = |index: usize| index as f32 * (wide + GAP);
        let end = left(items.len()) - GAP;
        ui.scroll_across_to("shelf", row, left(first), end);
    }
}

/// How wide each file is, for longer names while there are only a few.
fn tile_width(files: usize, room: f32) -> f32 {
    each(files, room, GAP, TILE).floor()
}

fn tile_id(item: &ShelfItem) -> Id {
    Id::new(("shelf", item.id))
}

/// Goes along the files with the keyboard, or takes one of them off.
fn press_keys(ui: &mut Ui, row: Rect, wide: f32, items: &[ShelfItem], panel: &mut Panel) {
    let Some(Event::Key { key, held }) = ui.event else {
        return;
    };
    let tabbed = ui.memory.tabbed();
    let at = items.iter().position(|item| tabbed == Some(tile_id(item)));
    let last = items.len() - 1;
    let next = match (key, at) {
        (Key::Backspace | Key::Delete, Some(at)) if held.shortcut() => {
            panel.actions.push(Action::Unshelve(items[at].id));
            // The one behind it takes its place.
            if at < last {
                at + 1
            } else {
                at.saturating_sub(1)
            }
        }
        _ if held != Modifiers::default() => return,
        (Key::Right | Key::Down, None) | (Key::Home, Some(_)) => 0,
        (Key::Right | Key::Down, Some(at)) => (at + 1).min(last),
        (Key::Left | Key::Up, Some(at)) => at.saturating_sub(1),
        (Key::End, Some(_)) => last,
        _ => return,
    };
    ui.memory.focus = Some(tile_id(&items[next]));
    ui.event = None;
    let left = next as f32 * (wide + GAP);
    ui.scroll_across_to("shelf", row, left, left + wide);
    if at.is_none() {
        // The ring leaves something else.
        ui.redraw_everything();
    }
}

fn draw_tile(ui: &mut Ui, tile: Rect, item: &ShelfItem, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let id = tile_id(item);
    let response = ui.tile(id, tile, 10.0);
    ui.point_with(&response, Pointer::Hand);
    let details = if item.is_dir {
        String::from("Folder")
    } else {
        format::file_size(item.size, state.region())
    };
    ui.tip(&response, tile, &format!("{}  ·  {details}", item.path));
    ui.label(&response, &item.name);
    // One click only takes hold of it, but Enter opens it.
    let entered = response.clicked && response.focused;
    if entered || response.pressed == Some(2) {
        panel.actions.push(Action::Open(item.path.clone()));
    }
    if response.pressed.is_some() {
        panel.local.press = response.drag;
        panel.local.dragging = false;
    }
    if let (Some(started), Some(at)) = (panel.local.press, response.drag)
        && started.distance(at) > DRAG_START
        && !panel.local.dragging
    {
        panel.local.dragging = true;
        panel.actions.push(Action::Drag(vec![item.path.clone()]));
    }
    let done = ui.actions(id, tile, &response, || {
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
    let mut inside = tile.centered(tile.w - 4.0, 90.0);
    let size = PICTURE * (1.0 - 0.06 * ui.pressed(id, &response, tile));
    let mark = inside.cut_top(56.0).centered(size, size);
    match state.pictures.get(&item.path) {
        Some(picture) => ui.picture(fitted(mark, picture), 4.0, picture),
        None => ui
            .canvas
            .icon(mark.inset(5.0), icon(item), look.icons, look.text),
    }
    inside.cut_top(3.0);
    let style = look.text(11.0).align(Align::Center);
    let [name, rest] = named(ui, &item.name, &style, inside.w);
    ui.text(inside.cut_top(14.0), &name, &style);
    if rest.is_empty() {
        ui.text(inside, &details, &look.dim(10.0).align(Align::Center));
    } else {
        ui.text(inside, &rest, &style);
        ui.about(id, |part| part.more.clone_from(&details));
    }
    if response.hovered {
        let corner = Rect::new(tile.right() - 22.0, tile.y + 2.0, 20.0, 20.0);
        let off = ui.icon_button(id.part("off"), corner, Icon::XCircle, 14.0, false);
        ui.tip(&off, corner, "Take off the shelf");
        if off.clicked {
            panel.actions.push(Action::Unshelve(item.id));
        }
    }
}

/// The name of a file on one line, which leaves the other for its size. It takes both if
/// more than a third of it would be missing.
fn named(ui: &mut Ui, name: &str, style: &TextStyle, width: f32) -> [String; 2] {
    let short = ui.shortened(name, style, width);
    let missing = name.chars().count() + 1 - short.chars().count();
    if short == name || 3 * missing <= name.chars().count() {
        return [short, String::new()];
    }
    ui.in_two(name, style, width)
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
    let title = if panel.local.dropping.is_some() {
        "Let go to keep them here"
    } else {
        "Drop files here"
    };
    let hint = "They stay until you drag them out or share them.";
    nothing(ui, area, Icon::Tray, title, hint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Key, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::{Point, Size};

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 110.0);
    /// Where the first file begins.
    const LEFT: f32 = SEND + 10.0 + 6.0;
    /// How much room there is for them.
    const ROOM: f32 = AREA.w - LEFT - 34.0;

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
    fn enter_opens_the_file_that_tab_went_to() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt"]);
        let mut bench = Bench::new(500, 110);
        // Before them come the place to send them from and the broom.
        for key in [Key::Tab, Key::Tab, Key::Tab, Key::Enter] {
            let held = crate::Modifiers::default();
            bench.send(crate::Event::Key { key, held }, |ui| {
                draw(ui, AREA, &state, &mut panel)
            });
        }
        assert_eq!(panel.actions, [Action::Open("/tmp/a.txt".into())]);
        panel.actions.clear();
        let tile = LEFT + tile_width(2, ROOM) / 2.0;
        bench.click(tile, 55.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [], "a click only takes hold of it");
    }

    #[test]
    fn arrows_go_along_the_files_and_take_one_off() {
        let names: Vec<String> = (0..12).map(|index| format!("{index}.txt")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut state, mut panel) = with_files(&names);
        let mut bench = Bench::new(500, 110);
        let mut press = |key, held, state: &State, panel: &mut Panel| {
            bench.send(Event::Key { key, held }, |ui| draw(ui, AREA, state, panel));
            for _ in 0..40 {
                bench.now += 0.02;
                bench.paint(|ui| draw(ui, AREA, state, panel));
            }
            let at = |item| bench.memory.focus == Some(tile_id(item));
            state.shelf.items().iter().position(at)
        };
        let none = Modifiers::default();
        for (key, at) in [
            (Key::Right, 0),
            (Key::Left, 0),
            (Key::Right, 1),
            (Key::Down, 2),
            (Key::Up, 1),
            (Key::End, 11),
            (Key::Right, 11),
            (Key::Left, 10),
            (Key::Home, 0),
            (Key::End, 11),
        ] {
            assert_eq!(press(key, none, &state, &mut panel), Some(at), "{key:?}");
        }
        assert_eq!(press(Key::Backspace, none, &state, &mut panel), Some(11));
        assert_eq!(panel.actions, [], "that alone does nothing");
        let mac = cfg!(target_os = "macos");
        let held = Modifiers {
            command: mac,
            control: !mac,
            ..none
        };
        let id = state.shelf.items()[11].id;
        assert_eq!(press(Key::Backspace, held, &state, &mut panel), Some(10));
        assert_eq!(panel.actions, [Action::Unshelve(id)]);
        state.shelf.remove(id);
        panel.actions.clear();
        press(Key::Home, none, &state, &mut panel);
        assert_eq!(press(Key::Delete, held, &state, &mut panel), Some(1));
        press(Key::Enter, none, &state, &mut panel);
        let open = Action::Open(state.shelf.items()[1].path.clone());
        assert_eq!(panel.actions[1..], [open], "the next one has the keyboard");
    }

    #[test]
    fn a_new_file_comes_into_sight() {
        let names: Vec<String> = (0..12).map(|index| format!("{index}.txt")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut state, mut panel) = with_files(&names);
        let mut bench = Bench::new(500, 110);
        let mut scrolled = |state: &State| {
            bench.send(Event::Left, |ui| draw(ui, AREA, state, &mut panel));
            for _ in 0..40 {
                bench.now += 0.02;
                bench.paint(|ui| draw(ui, AREA, state, &mut panel));
            }
            bench.paint(|ui| ui.seen_scrolled("shelf"))
        };
        assert_eq!(scrolled(&state), 0.0, "they were there before");
        let end = |files: usize| files as f32 * (tile_width(files, ROOM) + GAP) - GAP - ROOM;
        state.shelf.add("/tmp/new.txt", 1234, false, 0);
        assert!((scrolled(&state) - end(13)).abs() <= 1.0);
        let last = state.shelf.items()[12].id;
        state.shelf.remove(last);
        assert!((scrolled(&state) - end(12)).abs() <= 1.0);
        let first = state.shelf.items()[0].id;
        state.shelf.remove(first);
        state.shelf.add("/tmp/newer.txt", 1234, false, 0);
        assert!((scrolled(&state) - end(12)).abs() <= 1.0);
    }

    #[test]
    fn the_corner_takes_a_file_off_and_clear_takes_all() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt"]);
        let mut bench = Bench::new(500, 110);
        let id = state.shelf.items()[0].id;
        let corner = LEFT + tile_width(2, ROOM) - 12.0;
        bench.click(corner, 18.0, |ui| draw(ui, AREA, &state, &mut panel));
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
    fn pulling_any_file_away_drags_it_once() {
        let (state, mut panel) = with_files(&["a.txt", "b.txt", "c.txt"]);
        let mut bench = Bench::new(500, 110);
        let mut send =
            |event, panel: &mut Panel| bench.send(event, |ui| draw(ui, AREA, &state, panel));
        let button = crate::Button::Primary;
        for (index, item) in state.shelf.items().iter().enumerate() {
            let left = LEFT + index as f32 * (tile_width(3, ROOM) + GAP);
            let at = |x: f32| crate::Event::Moved(Point::new(left + x, 55.0));
            send(at(36.0), &mut panel);
            send(
                crate::Event::Pressed {
                    button,
                    clicks: 1,
                    held: crate::Modifiers::default(),
                },
                &mut panel,
            );
            send(at(40.0), &mut panel);
            assert!(panel.actions.is_empty(), "a small move is not a drag");
            send(at(60.0), &mut panel);
            send(at(80.0), &mut panel);
            send(crate::Event::Released(button), &mut panel);
            let actions = std::mem::take(&mut panel.actions);
            assert_eq!(actions, [Action::Drag(vec![item.path.clone()])]);
        }
    }

    #[test]
    fn a_few_files_share_the_room() {
        for (files, wide) in [(1, 112.0), (3, 112.0), (4, 83.0), (5, 95.0), (90, 95.0)] {
            assert_eq!(tile_width(files, ROOM), wide, "{files}");
        }
    }

    #[test]
    fn a_name_that_almost_fits_stays_on_one_line() {
        let mut bench = Bench::new(100, 20);
        bench.paint(|ui| {
            let style = ui.look.text(11.0);
            let [name, rest] = named(ui, "notes.md", &style, 70.0);
            assert_eq!((&*name, &*rest), ("notes.md", ""));
            let [name, rest] = named(ui, "Night Swim.jpg", &style, 70.0);
            assert!(
                name.starts_with("Night") && name.ends_with(".jpg"),
                "{name}"
            );
            assert!(name.contains('…') && rest.is_empty(), "{name} {rest}");
            let long = "Minutes of the meeting in March (final).pdf";
            let [name, rest] = named(ui, long, &style, 70.0);
            assert!(name.starts_with("Minutes") && rest.ends_with(".pdf"));
        });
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
