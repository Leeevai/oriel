//! What was copied, newest first, ready to be used again.

use super::files;
use crate::{
    Action, Id, Pointer, State, Ui,
    panel::Panel,
    widgets::{Field, Tone},
};
use oriel_core::{
    clipboard::{ClipContent, ClipEntry},
    format,
    kind::{Kind, link_parts},
};
use oriel_draw::{Align, Color, Icon, Rect, Shape};
use std::rc::Rc;

const ROW: f32 = 34.0;
/// How many characters of a text are shown.
const PREVIEW: usize = 90;
const THUMB: f32 = 26.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let top = area.cut_top(28.0);
    area.cut_top(8.0);
    search(ui, top, state, panel);
    let query = panel.local.clip_search.trim().to_string();
    let found = find(state, panel, &query);
    let entries: Vec<&ClipEntry> = found
        .iter()
        .filter_map(|&index| state.clips.at(index))
        .collect();
    if entries.is_empty() {
        empty(ui, area, state, &query);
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

/// What was found the last time, and for what.
#[derive(Default)]
pub(crate) struct Found {
    /// The number of the history, and how it was looked through.
    key: Option<(u64, String, bool)>,
    rows: Rc<[usize]>,
}

/// Looks through the history, unless nothing has changed since the last time.
fn find(state: &State, panel: &mut Panel, query: &str) -> Rc<[usize]> {
    let pinned_first = state.settings.clipboard.pinned_first;
    let key = (state.clips.revision(), query.to_string(), pinned_first);
    let found = &mut panel.local.found;
    if found.key.as_ref() != Some(&key) {
        found.rows = state.clips.find(query, None, pinned_first).into();
        found.key = Some(key);
        // Pictures of entries that are gone are not needed any more.
        let shown = state.clips.iter().filter_map(|entry| match &entry.content {
            ClipContent::Image { thumbnail, .. } => Some(thumbnail.clone()),
            _ => None,
        });
        panel.thumbs.keep_only(shown);
    }
    found.rows.clone()
}

/// The field to look for something with. Enter uses the first match.
fn search(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    if !state.clips.is_empty() {
        let width = ui.button_width("Clear") + 4.0;
        let clear = area.cut_right(width);
        area.cut_right(8.0);
        if ui.button("clear-clips", clear, "Clear", Tone::Danger) {
            panel.actions.push(Action::ClearClips);
        }
    }
    let field = Field {
        hint: "Search",
        icon: Some(Icon::MagnifyingGlass),
        ..Field::default()
    };
    let edited = ui.field("clip-search", area, &panel.local.clip_search, field);
    if let Some(text) = edited.text {
        panel.local.clip_search = text;
        ui.redraw(area);
    }
    if edited.entered {
        let query = panel.local.clip_search.trim().to_string();
        let first = find(state, panel, &query).first().copied();
        if let Some(first) = first.and_then(|index| state.clips.at(index)) {
            panel.actions.push(Action::UseClip(first.id));
        }
    }
}

fn draw_row(ui: &mut Ui, row: Rect, entry: &ClipEntry, state: &State, panel: &mut Panel) {
    let id = Id::new(("clip", entry.id));
    let response = ui.tile(id, row, 8.0);
    ui.point_with(&response, Pointer::Hand);
    if response.clicked {
        panel.actions.push(Action::UseClip(entry.id));
    }
    let mut inside = row.inset_xy(8.0, 0.0);
    mark(ui, inside.cut_left(THUMB), entry, panel);
    inside.cut_left(10.0);
    if response.hovered {
        let buttons = inside.cut_right(56.0);
        let (pin, forget) = (buttons.cut_left_of(26.0), buttons.cut_right_of(26.0));
        let pinned = entry.pinned;
        let pin_icon = if pinned {
            Icon::PushPinSlash
        } else {
            Icon::PushPin
        };
        let pin_response = ui.icon_button(id.part("pin"), pin, pin_icon, 14.0, pinned);
        ui.tip(&pin_response, pin, if pinned { "Unpin" } else { "Pin" });
        if pin_response.clicked {
            panel.actions.push(Action::PinClip(entry.id, !pinned));
        }
        let forget_response = ui.icon_button(id.part("forget"), forget, Icon::Trash, 14.0, false);
        ui.tip(&forget_response, forget, "Forget");
        if forget_response.clicked {
            panel.actions.push(Action::ForgetClip(entry.id));
        }
    } else {
        meta(ui, &mut inside, entry, state);
    }
    content(ui, inside, entry);
}

/// What the entry is, as a picture, a colour or an icon.
fn mark(ui: &mut Ui, area: Rect, entry: &ClipEntry, panel: &mut Panel) {
    let look = ui.look;
    let place = area.centered(THUMB, THUMB);
    let shape = Shape::Rounded(place, 7.0.into());
    if let Kind::Color([r, g, b, a]) = entry.kind {
        let color = Color::rgb(r, g, b).faded(f32::from(a) / 255.0);
        ui.canvas.fill(shape, color);
        ui.canvas.outline(shape, 1.0, look.fill_strong);
        return;
    }
    if let ClipContent::Image { thumbnail, .. } = &entry.content
        && let Some(picture) = panel.thumbs.get(thumbnail)
    {
        ui.canvas.picture(place, 7.0, picture);
        return;
    }
    ui.canvas.fill(shape, look.fill);
    ui.canvas.icon(
        place.centered(14.0, 14.0),
        icon(entry),
        look.icons,
        look.dim,
    );
}

/// What was copied, in one line.
fn content(ui: &mut Ui, area: Rect, entry: &ClipEntry) {
    let look = ui.look;
    let style = look.text(12.5);
    let ClipContent::Text { text } = &entry.content else {
        ui.text(area, &preview(entry), &style);
        return;
    };
    if entry.kind != Kind::Link {
        ui.text(area, &preview(entry), &style);
        return;
    }
    // The host says most about a link.
    let (host, rest) = link_parts(text);
    let width = ui.canvas.measure(host, &style, area.w).w;
    ui.text(area, host, &style);
    let mut after = area;
    after.cut_left(width);
    let rest: String = rest.chars().take(PREVIEW).collect();
    ui.text(after, &rest, &look.dim(12.5));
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
        ClipContent::Image { width, height, .. } => format!("Picture, {width} × {height}"),
        ClipContent::Files { paths } => {
            let names: Vec<&str> = paths.iter().map(|path| file_name(path)).collect();
            match names.len() {
                0 => String::from("No files"),
                1 => names[0].to_string(),
                2 => format!("{} and {}", names[0], names[1]),
                n => format!("{} and {} more", names[0], n - 1),
            }
        }
    }
}

fn file_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

fn icon(entry: &ClipEntry) -> Icon {
    match entry.kind {
        Kind::Words => Icon::TextAlignLeft,
        Kind::Link => Icon::LinkSimple,
        Kind::Email => Icon::EnvelopeSimple,
        Kind::Phone => Icon::Phone,
        Kind::Color(_) => Icon::Palette,
        Kind::Number => Icon::Hash,
        Kind::Code => Icon::Code,
        Kind::Path => Icon::Folder,
        Kind::Picture => Icon::Image,
        Kind::Files => match &entry.content {
            ClipContent::Files { paths } if paths.len() == 1 => files::icon(&paths[0]),
            _ => Icon::Files,
        },
    }
}

/// What is said when there is nothing to show.
fn empty(ui: &mut Ui, area: Rect, state: &State, query: &str) {
    let look = ui.look;
    let (title, hint) = if !query.is_empty() {
        ("Nothing like that", "Try other words.")
    } else if state.settings.clipboard.enabled {
        (
            "Nothing copied yet",
            "What you copy shows up here, ready to be used again.",
        )
    } else {
        (
            "The clipboard history is off",
            "Turn it on in the settings.",
        )
    };
    let place = area.centered(area.w, 44.0);
    let mut rows = place.rows(2, 4.0);
    let (top, bottom) = (rows.next().unwrap(), rows.next().unwrap());
    ui.text(top, title, &look.bold(14.0).align(Align::Center));
    ui.text(bottom, hint, &look.dim(12.0).align(Align::Center));
}

trait Cut {
    fn cut_left_of(&self, w: f32) -> Rect;
    fn cut_right_of(&self, w: f32) -> Rect;
}

impl Cut for Rect {
    fn cut_left_of(&self, w: f32) -> Rect {
        Rect::new(self.x, self.y, w, self.h)
    }

    fn cut_right_of(&self, w: f32) -> Rect {
        Rect::new(self.right() - w, self.y, w, self.h)
    }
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
        28.0 + 8.0 + ROW / 2.0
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
        let files = ClipEntry {
            content: ClipContent::Files {
                paths: vec![
                    "/a/one.txt".into(),
                    "/b/two.txt".into(),
                    "/c/three.txt".into(),
                ],
            },
            ..state.clips.entries(true)[0].clone()
        };
        assert_eq!(preview(&files), "one.txt and 2 more");
    }

    #[test]
    fn a_copied_colour_can_be_seen() {
        let (state, mut panel) = with_clips(&["#ff0000"]);
        let mut bench = Bench::new(500, 230);
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        let row = bench.target.row(first_row_middle() as usize);
        assert_eq!(row[(8.0 + THUMB / 2.0) as usize], 0xFFFF_0000);
    }

    #[test]
    fn typing_in_the_search_field_narrows_the_list() {
        let (state, mut panel) = with_clips(&["apple pie", "banana split"]);
        let mut bench = Bench::new(500, 230);
        bench.click(100.0, 14.0, |ui| draw(ui, AREA, &state, &mut panel));
        bench.send(crate::Event::Typed("ban".into()), |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.local.clip_search, "ban");
        let found = state.clips.find("ban", None, true);
        assert_eq!(found.len(), 1);
        let found = state.clips.at(found[0]).unwrap();
        // Enter uses the one match.
        bench.send(
            crate::Event::Key {
                key: crate::Key::Enter,
                held: crate::Modifiers::default(),
            },
            |ui| draw(ui, AREA, &state, &mut panel),
        );
        assert_eq!(panel.actions, [Action::UseClip(found.id)]);
    }

    #[test]
    fn the_buttons_pin_and_forget() {
        let (state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        let id = state.clips.entries(true)[0].id;
        let y = first_row_middle();
        // Hovering brings the buttons; the pin is the left one of the two.
        bench.click(500.0 - 8.0 - 8.0 - 56.0 + 13.0, y, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.actions, [Action::PinClip(id, true)]);
        panel.actions.clear();
        bench.click(500.0 - 8.0 - 8.0 - 13.0, y, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.actions, [Action::ForgetClip(id)]);
    }

    #[test]
    fn clearing_asks_for_it() {
        let (state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        bench.click(500.0 - 20.0, 14.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::ClearClips]);
    }
}
