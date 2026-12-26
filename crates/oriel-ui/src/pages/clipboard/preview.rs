//! All of what was copied, to be read before it is pasted.

use super::{
    icon, row_id,
    sheet::{Sheet, Writing},
};
use crate::{Action, Event, Id, Key, State, Ui, pages::files, panel::Panel};
use oriel_core::{
    clipboard::{ClipContent, ClipEntry},
    format,
    kind::Kind,
    paths::file_name,
    region::Region,
};
use oriel_draw::{Color, Icon, Rect, Shape, Size};

/// The button that copies it.
pub(super) const COPY: &str = "clip-preview-copy";
/// Height of the row that says what it is.
const HEAD: f32 = 30.0;
/// Space around the rest.
const EDGE: f32 = 12.0;
/// Height of a file.
const FILE: f32 = 24.0;
/// Height of a colour.
const SWATCH: f32 = 84.0;
/// How long the pointer rests on a row until more of it is shown, in seconds.
const REST: f64 = 0.8;
/// The most that is shown then, and the least that is worth it.
const GLIMPSE: f32 = 150.0;
const LEAST_GLIMPSE: f32 = 50.0;
/// How high a picture is that is read. There is no room for more.
const MOST: f32 = 560.0;
/// From how many bytes on nobody wants to know the number of characters.
const LONG: usize = 100_000;

/// What is shown of the entry that is chosen.
#[derive(Default)]
pub(crate) struct Preview {
    open: bool,
    /// Whether some of it was painted last. It goes little by little.
    pub(super) seen: bool,
    /// The entry that it shows, or did last.
    entry: u64,
    sheet: Sheet,
    /// How high it would like to be.
    height: f32,
    /// The entry that the pointer rests on, and its row, in this pass.
    rests: Option<(u64, Rect)>,
    /// The entry of which more is shown because of that, and where.
    glimpse: Option<(u64, Rect)>,
    /// What is said about a text, for which one that is, and where.
    about: Option<(u64, Region, [String; 2])>,
}

impl Preview {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The entry that it shows, or did last.
    pub fn entry(&self) -> u64 {
        self.entry
    }

    /// Whether something of it can still be seen.
    pub fn is_there(&self) -> bool {
        self.open || self.seen || self.glimpse.is_some()
    }

    /// How high it would like to be, while it is open.
    pub fn height(&self) -> f32 {
        if self.open { self.height } else { 0.0 }
    }

    pub fn open(&mut self, ui: &mut Ui, entry: &ClipEntry) {
        (self.open, self.entry) = (true, entry.id);
        ui.redraw_everything();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Notices that the pointer is on a row, which may not say everything.
    pub fn rest(&mut self, ui: &mut Ui, entry: &ClipEntry, row: Rect) {
        let on_it = ui.memory.hot.is_some_and(|(hot, _)| hot == row_id(entry));
        let due = ui.memory.hot_since + REST;
        if !on_it || ui.covered || !due.is_finite() {
            return;
        }
        if ui.now() < due {
            ui.redraw_at(due, row);
        } else {
            self.rests = Some((entry.id, row));
        }
    }
}

/// Opens it with the space bar, and closes it with that or Escape. While somebody looks for
/// something, the space bar types.
pub(super) fn press_keys(ui: &mut Ui, state: &State, panel: &mut Panel, found: &[usize]) {
    let local = &mut panel.local;
    let (preview, choice) = (&mut local.preview, &mut local.clip_choice);
    let space = matches!(&ui.event, Some(Event::Typed(text)) if text == " ");
    let escape = matches!(
        ui.event,
        Some(Event::Key {
            key: Key::Escape,
            ..
        })
    );
    if preview.open && escape {
        preview.close();
    } else if space {
        let row = choice.lit(ui).unwrap_or(0).min(found.len().max(1) - 1);
        let entry = found.get(row).and_then(|&index| state.clips.at(index));
        let Some(entry) = entry else { return };
        // Tab may have gone to a button.
        let elsewhere = ui.memory.tabbed().is_some_and(|id| id != row_id(entry));
        let writes = !local.clip_search.is_empty() && !choice.is_from_keys();
        if elsewhere || (writes && !preview.open) {
            return;
        }
        choice.go_to(row);
        if preview.open {
            preview.close();
        } else {
            preview.open(ui, entry);
        }
    } else {
        return;
    }
    ui.event = None;
    ui.redraw_everything();
}

/// What the preview does with a key that would go to another row otherwise.
pub(super) fn scroll(ui: &mut Ui, area: Rect, preview: &Preview) {
    let share = match ui.event {
        Some(Event::Key {
            key: Key::PageUp, ..
        }) => -0.9,
        Some(Event::Key {
            key: Key::PageDown, ..
        }) => 0.9,
        _ => return,
    };
    preview.sheet.turn(ui, body(area), share);
    ui.event = None;
}

/// Where the content is.
fn body(area: Rect) -> Rect {
    let mut body = area.inset_xy(EDGE, 0.0);
    body.cut_top(HEAD);
    body.cut_bottom(EDGE);
    body
}

/// Shows all of an entry.
pub(super) fn draw(ui: &mut Ui, area: Rect, entry: &ClipEntry, state: &State, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, 12.0, look.card);
    panel.local.preview.entry = entry.id;
    let mut head = Rect { h: HEAD, ..area }.inset_xy(EDGE, 0.0);
    // The buttons are a little closer to the edge than the words.
    head.w += 6.0;
    let place = head.cut_right(26.0);
    let close = ui.icon_button("clip-preview-close", place, Icon::X, 13.0, false);
    ui.tip(&close, place, "Close");
    if close.clicked {
        panel.local.preview.close();
        ui.redraw_everything();
    }
    let place = head.cut_right(26.0);
    let copy = ui.icon_button(COPY, place, Icon::Copy, 14.0, false);
    ui.tip(&copy, place, "Copy");
    if copy.clicked {
        panel.actions.push(Action::UseClip(entry.id));
    }
    head.cut_right(6.0);
    let mark = head.cut_left(14.0).centered(14.0, 14.0);
    ui.canvas.icon(mark, icon(entry), look.icons, look.dim);
    head.cut_left(8.0);
    about(ui, head, entry, state, &mut panel.local.preview);
    let body = body(area);
    let height = content(ui, body, entry, state, panel, true);
    panel.local.preview.height = HEAD + height + EDGE;
}

/// Says how much it is, where it comes from and when it was copied, as far as there is
/// room for that.
fn about(ui: &mut Ui, area: Rect, entry: &ClipEntry, state: &State, preview: &mut Preview) {
    let ago = format::ago(entry.created, state.unix);
    let [all, short] = size(entry, state, preview);
    let app = entry.source_app.as_deref();
    let app = app.filter(|_| state.settings.clipboard.show_source);
    let mut said = Vec::new();
    said.extend(app.map(|app| format!("{all} · {app} · {ago}")));
    said.extend(app.map(|app| format!("{short} · {app} · {ago}")));
    said.extend([format!("{all} · {ago}"), format!("{short} · {ago}"), short]);
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let style = ui.look.dim(11.5);
    let said = ui.fitting(&said, &style, area.w);
    ui.text(area, said, &style);
}

/// How much was copied, in full and in short.
fn size(entry: &ClipEntry, state: &State, preview: &mut Preview) -> [String; 2] {
    let region = state.region();
    let twice = |text: String| [text.clone(), text];
    match &entry.content {
        // It says how it is written below.
        _ if matches!(entry.kind, Kind::Color(_)) => twice("Colour".into()),
        ClipContent::Text { text, .. } => {
            let is_for = |id, there| id == entry.id && there == region;
            if !matches!(preview.about, Some((id, there, _)) if is_for(id, there)) {
                preview.about = Some((entry.id, region, size_of_text(text, region)));
            }
            let about = preview.about.as_ref();
            about.map(|(.., said)| said.clone()).unwrap_or_default()
        }
        ClipContent::Image {
            width,
            height,
            size,
            ..
        } => {
            let pixels = format!("{width} × {height}");
            [
                format!("{pixels}, {}", format::file_size(*size, region)),
                pixels,
            ]
        }
        ClipContent::Files { paths } => {
            let count = count(paths.len(), "file", region);
            let sizes = peek(entry, state).map(|peek| &peek.sizes);
            let known = sizes.map_or(0, |sizes| sizes.iter().flatten().sum::<u64>());
            if known == 0 {
                return twice(count);
            }
            [
                format!("{count}, {}", format::file_size(known, region)),
                count,
            ]
        }
    }
}

fn size_of_text(text: &str, region: Region) -> [String; 2] {
    let lines = count(text.trim_end().lines().count(), "line", region);
    let rest = if text.len() > LONG {
        format::file_size(text.len() as u64, region)
    } else {
        count(text.chars().count(), "character", region)
    };
    if lines == "1 line" {
        [rest.clone(), rest]
    } else {
        [format!("{lines}, {rest}"), lines]
    }
}

fn count(number: usize, name: &str, region: Region) -> String {
    let many = if number == 1 { "" } else { "s" };
    format!("{} {name}{many}", region.number(&number.to_string()))
}

/// What was read for the preview of this entry, or is being read.
fn peek<'a>(entry: &ClipEntry, state: &'a State) -> Option<&'a crate::Peek> {
    state.peek.as_ref().filter(|peek| peek.entry == entry.id)
}

/// Has something read that the entry itself does not have. That is only worth it for what
/// is really shown.
fn read(ui: &Ui, entry: &ClipEntry, state: &State, panel: &mut Panel, side: f32) {
    if ui.is_painting() && peek(entry, state).is_none() {
        let side = (side * ui.canvas.scale()).ceil() as usize;
        panel.actions.push(Action::Peek(entry.id, side));
    }
}

/// Shows what was copied. Returns how high all of it is.
fn content(
    ui: &mut Ui,
    area: Rect,
    entry: &ClipEntry,
    state: &State,
    panel: &mut Panel,
    scrolls: bool,
) -> f32 {
    match (&entry.content, entry.kind) {
        (_, Kind::Color(color)) => {
            swatch(ui, area, color);
            SWATCH
        }
        (ClipContent::Text { text, .. }, _) => {
            let style = ui.look.text(12.5).lines(0);
            let writing = Writing {
                text: trimmed(text),
                digest: entry.digest,
                style: &style,
                width: area.w,
            };
            let sheet = &mut panel.local.preview.sheet;
            if scrolls {
                sheet.show(ui, area, writing);
            } else {
                sheet.glance(ui, area, writing);
            }
            sheet.height()
        }
        (
            ClipContent::Image {
                width,
                height,
                thumbnail,
                ..
            },
            _,
        ) => {
            let size = Size::new(*width as f32, *height as f32);
            let largest = fit(size, Size::new(area.w, MOST));
            read(ui, entry, state, panel, largest.w.max(largest.h));
            let place = fit(size, area.size());
            let place = area.centered(place.w, place.h);
            picture(ui, place, thumbnail, entry, state, panel);
            largest.h
        }
        (ClipContent::Files { paths }, _) => {
            read(ui, entry, state, panel, 0.0);
            let height = paths.len() as f32 * FILE;
            let sizes = peek(entry, state).map_or(&[][..], |peek| &peek.sizes);
            if scrolls {
                ui.scroll("clip-files", area, height, |ui, full| {
                    list(ui, full, paths, sizes, state.region());
                });
            } else {
                ui.clipped(area, |ui| list(ui, area, paths, sizes, state.region()));
            }
            height
        }
    }
}

/// A text without blank lines around it. What the first line begins with stays.
fn trimmed(text: &str) -> &str {
    let text = text.trim_end();
    let blank = text.len() - text.trim_start().len();
    let line = text[..blank].rfind('\n').map_or(0, |at| at + 1);
    &text[line..]
}

/// The size of a picture in some room. It never has fewer pixels than it is wide.
fn fit(size: Size, room: Size) -> Size {
    let share = (room.w / size.w).min(room.h / size.h).min(1.0);
    Size::new(size.w * share, size.h * share)
}

/// Shows the small copy until the picture has been read.
fn picture(
    ui: &mut Ui,
    place: Rect,
    thumbnail: &str,
    entry: &ClipEntry,
    state: &State,
    panel: &mut Panel,
) {
    let large = peek(entry, state).and_then(|peek| peek.picture.as_ref());
    let id = Id::new(("clip-picture", entry.id));
    let there = ui.ease_bool(id, large.is_some(), place);
    if there < 1.0
        && let Some(small) = panel.thumbs.get(thumbnail).flatten()
    {
        ui.picture(place, 6.0, small);
    }
    if let Some(large) = large.filter(|_| there > 0.0) {
        ui.faded(there, |ui| ui.picture(place, 6.0, large));
    }
}

/// Shows a colour, and how it is written.
fn swatch(ui: &mut Ui, area: Rect, [r, g, b, a]: [u8; 4]) {
    let look = ui.look;
    let mut area = Rect {
        h: SWATCH.min(area.h),
        ..area
    };
    let color = Color::rgba(r, g, b, a);
    let [hue, saturation, lightness] = color.to_hsl();
    let [saturation, lightness] = [saturation, lightness].map(|share| (share * 100.0).round());
    let mut hex = format!("#{r:02x}{g:02x}{b:02x}");
    let (mut end, mut kind) = (String::new(), "");
    if a != 255 {
        hex += &format!("{a:02x}");
        (end, kind) = (format!(", {:.2}", f32::from(a) / 255.0), "a");
    }
    let lines = [
        hex,
        format!("rgb{kind}({r}, {g}, {b}{end})"),
        format!(
            "hsl{kind}({:.0}, {saturation}%, {lightness}%{end})",
            hue.round() % 360.0
        ),
    ];
    let style = look.text(12.5);
    let widths = lines
        .iter()
        .map(|line| ui.canvas.measure(line, &style, area.w).w.ceil());
    let width = widths.fold(0.0, f32::max);
    let place = area.cut_left((area.w - width - 16.0).clamp(24.0, 150.0));
    let shape = Shape::Rounded(place, 9.0.into());
    ui.canvas.fill(shape, color);
    ui.canvas.outline(shape, 1.0, look.fill_strong);
    area.cut_left((area.w - width).clamp(8.0, 16.0));
    for (row, line) in area.rows(lines.len(), 0.0).zip(&lines) {
        ui.text(row, line, &style);
    }
}

/// Lists files, with the folder they are in and their size.
fn list(ui: &mut Ui, full: Rect, paths: &[String], sizes: &[Option<u64>], region: Region) {
    for (at, path) in paths.iter().enumerate() {
        let row = Rect::new(full.x, full.y + at as f32 * FILE, full.w, FILE);
        if ui.sees(row) {
            let size = sizes.get(at).copied().flatten();
            let size = size.map(|size| format::file_size(size, region));
            ui.together(row, |ui| file(ui, row, path, size));
        }
    }
}

fn file(ui: &mut Ui, mut row: Rect, path: &str, size: Option<String>) {
    let look = ui.look;
    let mark = row.cut_left(16.0).centered(15.0, 15.0);
    ui.canvas
        .icon(mark, files::icon(path), look.icons, look.dim);
    row.cut_left(8.0);
    if let Some(size) = size {
        let style = look.dim(11.0);
        let width = ui.canvas.measure(&size, &style, row.w).w.ceil();
        let place = row.cut_right(width);
        ui.later(|ui| ui.text(place, &size, &style));
        row.cut_right(10.0);
    }
    let (name, style) = (file_name(path), look.text(12.5));
    let width = ui.canvas.measure(&name, &style, row.w).w.ceil();
    ui.text(row, &name, &style);
    row.cut_left(width + 8.0);
    let folder = path.trim_end_matches(['/', '\\']);
    let folder = folder.strip_suffix(name.as_str()).unwrap_or_default();
    if row.w > 60.0 && !folder.is_empty() {
        ui.text(row, folder, &look.dim(11.0));
    }
}

/// Shows more of the entry that the pointer rests on, beside its row. It goes as soon as
/// the pointer does.
pub(super) fn glimpse(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let rests = panel.local.preview.rests.take();
    let entry = |id| state.clips.get(id);
    if let Some((id, row)) = rests
        && let Some(entry) = entry(id)
    {
        let (above, below) = (row.y - area.y, area.bottom() - row.bottom());
        let room = above.max(below).min(GLIMPSE) - 4.0;
        if room >= LEAST_GLIMPSE {
            let inside = Rect::new(area.x, area.y, area.w - 2.0 * EDGE, room - 2.0 * EDGE);
            let wanted = height_of(ui, inside, entry, panel) + 2.0 * EDGE;
            let height = wanted.min(room);
            // Below is where it does not cover what was read before.
            let y = if below >= height + 4.0 {
                row.bottom() + 2.0
            } else {
                row.y - 2.0 - height
            };
            panel.local.preview.glimpse = Some((id, Rect::new(area.x, y, area.w, height)));
        }
    }
    let Some((id, place)) = panel.local.preview.glimpse else {
        return;
    };
    let there = if rests.is_some() { 1.0 } else { 0.0 };
    let seen = place.inset(-16.0);
    let shown = ui.ease_from(Id::new("clip-glimpse"), 0.0, there, 0.12, seen);
    let entry = entry(id).filter(|_| shown > 0.0 || rests.is_some());
    let Some(entry) = entry else {
        panel.local.preview.glimpse = None;
        ui.redraw(seen);
        return;
    };
    if !ui.is_painting() {
        return;
    }
    let look = ui.look;
    ui.faded(shown, |ui| {
        let shape = Shape::Rounded(place, 11.0.into());
        ui.canvas.shadow(shape, 8.0, Color::BLACK.faded(0.45));
        ui.canvas.fill(shape, look.background.mix(look.text, 0.13));
        ui.canvas.outline(shape, 0.5, look.line);
        content(ui, place.inset(EDGE), entry, state, panel, false);
    });
}

/// How high the content is, at most as far as there is room for it.
fn height_of(ui: &mut Ui, room: Rect, entry: &ClipEntry, panel: &mut Panel) -> f32 {
    match (&entry.content, entry.kind) {
        (_, Kind::Color(_)) => SWATCH,
        (ClipContent::Text { text, .. }, _) => {
            let style = ui.look.text(12.5).lines(0);
            let writing = Writing {
                text: trimmed(text),
                digest: entry.digest,
                style: &style,
                width: room.w,
            };
            panel.local.preview.sheet.reach(ui, writing, room.h)
        }
        (ClipContent::Image { width, height, .. }, _) => {
            fit(Size::new(*width as f32, *height as f32), room.size()).h
        }
        (ClipContent::Files { paths }, _) => paths.len() as f32 * FILE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_says_how_much_it_is() {
        let said = |text: &str| size_of_text(text, Region::USUAL).join(" / ");
        assert_eq!(said("é"), "1 character / 1 character");
        assert_eq!(said("two words\n"), "10 characters / 10 characters");
        assert_eq!(said("one\n\nthree"), "3 lines, 10 characters / 3 lines");
        let long = "a line of text\n".repeat(200_000);
        assert!(said(&long).starts_with("200,000 lines, "));
        assert!(said(&long).contains(" MB"));
    }

    #[test]
    fn blank_lines_around_a_text_are_left_out() {
        assert_eq!(trimmed("\n \n    if so {\n    }\n\n"), "    if so {\n    }");
        assert_eq!(trimmed("  one"), "  one");
        assert_eq!(trimmed(" \n "), "");
    }

    #[test]
    fn pictures_fit_and_do_not_grow() {
        let room = Size::new(100.0, 50.0);
        assert_eq!(fit(Size::new(400.0, 100.0), room), Size::new(100.0, 25.0));
        assert_eq!(fit(Size::new(100.0, 400.0), room), Size::new(12.5, 50.0));
        assert_eq!(fit(Size::new(20.0, 10.0), room), Size::new(20.0, 10.0));
    }
}
