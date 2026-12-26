//! What was copied, newest first, ready to be used again.

mod preview;
mod sheet;

pub(crate) use preview::Preview;

use super::{Local, files, nothing};
use crate::{
    Action, Button, Event, Id, Key, Modifiers, Pointer, State, Ui, View,
    panel::Panel,
    spoken,
    ui::EVERYWHERE,
    widgets::{Field, Tone},
};
use oriel_core::{
    clipboard::{ClipContent, ClipEntry},
    format,
    kind::{Group, Kind, link_parts},
    paths::file_name,
    settings::Page,
};
use oriel_draw::{Align, Color, Icon, Point, Rect, Shape};
use std::rc::Rc;

const SEARCH: &str = "clip-search";
const ROW: f32 = 34.0;
/// How many characters of a text are shown.
const PREVIEW: usize = 90;
const THUMB: f32 = 26.0;
/// How long the button to clear everything waits for a second click, in seconds.
const SURE: f64 = 3.0;
/// Width of an icon that filters.
const FILTER: f32 = 28.0;
/// Width of what sets the button to clear everything apart from those.
const APART: f32 = 13.0;
/// The least room for the search. With less, the icons are in a menu.
const LEAST_FIELD: f32 = 130.0;
/// A row with less room does not say where something was copied.
const NARROW: f32 = 300.0;

/// How high the page is, and how much higher it gets for a preview.
const HEIGHT: f32 = 230.0;
const MORE: f32 = 100.0;
/// Height of the search field, with the space below it.
const TOP: f32 = 36.0;

/// The row that the keys act on. It is the one that is lit.
#[derive(Default)]
pub(crate) struct Choice {
    row: Option<usize>,
    /// Whether the pointer went there last, and not the keyboard.
    by_pointer: bool,
    pointer: Option<Point>,
    /// Where the light was drawn last, in rows from the top.
    light: f32,
}

impl Choice {
    pub fn forget(&mut self) {
        (self.row, self.by_pointer) = (None, false);
    }

    fn go_to(&mut self, row: usize) {
        (self.row, self.by_pointer) = (Some(row), false);
    }

    /// Whether the keyboard went to a row.
    pub fn is_from_keys(&self) -> bool {
        self.row.is_some() && !self.by_pointer
    }

    /// Whether a row that is lit is so because of the pointer.
    fn leads(&self, lit: bool) -> bool {
        lit && self.by_pointer
    }

    /// The row that is lit. While somebody writes in the search field, that is the first
    /// one, which Enter takes.
    fn lit(&self, ui: &Ui) -> Option<usize> {
        self.row.or(ui.is_editing(SEARCH).then_some(0))
    }

    /// Follows the pointer once it moves over the rows. One that only lies there is no
    /// reason to leave what the keyboard went to.
    fn follow(&mut self, ui: &Ui, area: Rect, hole: Option<Rect>, full: Rect) {
        let at = ui.memory.pointer;
        let on = at.filter(|at| area.contains(*at) && !hole.is_some_and(|hole| hole.contains(*at)));
        let moves = match ui.event {
            // The first time, it only says where it was when the page came.
            Some(Event::Moved(at)) => self.pointer.replace(at).is_some_and(|before| before != at),
            // With the other button, the row stays lit below its menu. A click with the first
            // one is for the row as it is, without buttons that nobody has seen yet.
            Some(
                Event::Scrolled { .. }
                | Event::Pressed {
                    button: Button::Secondary,
                    ..
                },
            ) => true,
            _ => false,
        };
        self.by_pointer |= moves && on.is_some();
        if self.by_pointer && !ui.covered {
            let row = on.map(|at| ((at.y - full.y) / ROW) as usize);
            self.row = row.filter(|row| (*row as f32 + 0.5) * ROW < full.h);
        }
    }
}

/// Height of the page, where `factor` is what the settings make of it.
pub(super) fn height(local: &Local, factor: f32) -> f32 {
    let wanted = TOP + local.preview.height();
    wanted.clamp(HEIGHT * factor, (HEIGHT + MORE) * factor)
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let query = panel.local.clip_search.trim().to_string();
    let found = find(state, panel, &query);
    let top = area.cut_top(TOP);
    take_back(ui, state, panel);
    preview::press_keys(ui, state, panel, &found);
    let editing = if keeps_cursor(ui, top.union(area), state, &found) {
        ui.memory.editing.take()
    } else {
        None
    };
    search(ui, Rect { h: 28.0, ..top }, state, panel);
    if editing.is_some() {
        (ui.memory.editing, ui.tended) = (editing, true);
    }
    // The search may be another one now.
    let query = panel.local.clip_search.trim().to_string();
    let found = find(state, panel, &query);
    let entries: Vec<&ClipEntry> = found
        .iter()
        .filter_map(|&index| state.clips.at(index))
        .collect();
    if entries.is_empty() {
        panel.local.preview.close();
        empty(ui, area, state, &query);
    } else {
        stay_with_preview(&entries, panel);
        press_keys(ui, area, &entries, panel);
        list_or_preview(ui, area, &entries, state, panel);
    }
    preview::glimpse(ui, area, state, panel);
    regrets(ui, area, state, panel);
}

/// Whether a button is pressed that only changes the list. Somebody may go on to write
/// then, and the cursor is what keeps the keyboard here. Whoever copies something needs it
/// elsewhere.
fn keeps_cursor(ui: &Ui, area: Rect, state: &State, found: &[usize]) -> bool {
    let presses = matches!(
        ui.event,
        Some(Event::Pressed {
            button: Button::Primary,
            ..
        })
    );
    let on_page = ui.memory.pointer.is_some_and(|at| area.contains(at));
    let Some((id, _)) = ui.memory.hot.filter(|_| presses && on_page) else {
        return false;
    };
    let copies = id == Id::new(preview::COPY)
        || found
            .iter()
            .filter_map(|&index| state.clips.at(index))
            .any(|entry| row_id(entry) == id);
    ui.is_editing(SEARCH) && id != Id::new(SEARCH) && !copies
}

/// Something new above an entry, or a pin on it, is no reason to show another one.
fn stay_with_preview(entries: &[&ClipEntry], panel: &mut Panel) {
    let Local {
        clip_choice: choice,
        preview,
        ..
    } = &mut panel.local;
    let is_shown = |entry: &&ClipEntry| entry.id == preview.entry();
    let at = choice.row.and_then(|row| entries.get(row));
    if preview.is_open()
        && !at.is_some_and(is_shown)
        && let Some(row) = entries.iter().position(is_shown)
    {
        choice.go_to(row);
    }
}

/// Shows the list, or all of the entry that is chosen. While one of them makes room for the
/// other, both can be seen, but only one can be used.
fn list_or_preview(
    ui: &mut Ui,
    area: Rect,
    entries: &[&ClipEntry],
    state: &State,
    panel: &mut Panel,
) {
    let open = panel.local.preview.is_open();
    let shown = ui.ease_bool(Id::new("clip-preview"), open, area);
    let paints = ui.is_painting();
    if paints {
        panel.local.preview.seen = shown > 0.0;
    }
    // An event is only for the one that stays.
    let lists = if paints { shown < 1.0 } else { !open };
    let previews = if paints { shown > 0.0 } else { open };
    if lists {
        ui.faded(1.0 - shown, |ui| list(ui, area, entries, state, panel));
    }
    if previews {
        let row = panel.local.clip_choice.row.unwrap_or(0);
        let entry = if open {
            entries.get(row).copied()
        } else {
            state.clips.get(panel.local.preview.entry())
        };
        if let Some(entry) = entry {
            let place = area.shifted(0.0, (1.0 - shown) * 8.0);
            ui.faded(shown, |ui| preview::draw(ui, place, entry, state, panel));
        }
    }
}

fn list(ui: &mut Ui, area: Rect, entries: &[&ClipEntry], state: &State, panel: &mut Panel) {
    let hole = (!state.forgotten.is_empty()).then(|| regrets_place(ui, area, panel));
    let height = entries.len() as f32 * ROW;
    ui.scroll("clips", area, height, |ui, full| {
        let choice = &mut panel.local.clip_choice;
        let before = choice.row;
        choice.follow(ui, area, hole, Rect { h: height, ..full });
        if let (Some(before), Some(row)) = (before, choice.row)
            && ui.memory.tabbed() == entries.get(before).map(|entry| row_id(entry))
        {
            ui.go_along(row_id(entries[row]));
        }
        let lit = choice.lit(ui);
        light(ui, full, lit, choice);
        for (index, entry) in entries.iter().enumerate() {
            let top = index as f32 * ROW;
            let row = Rect::new(full.x, full.y + top, full.w, ROW);
            if ui.sees(row) {
                // It glides there from where it was before, which may be below the last row.
                let id = Id::new(("clip-place", entry.id));
                let y = full.y + ui.ease_from(id, top, top, 0.22, area);
                let (row, lit) = (Rect { y, ..row }, lit == Some(index));
                let asked = draw_row(ui, row, entry, lit, state, panel);
                if asked.tabbed {
                    // The other keys are for the row that Tab went to.
                    panel.local.clip_choice.go_to(index);
                }
                if asked.preview {
                    let Local {
                        clip_choice,
                        preview,
                        ..
                    } = &mut panel.local;
                    clip_choice.go_to(index);
                    preview.open(ui, entry);
                }
            }
        }
    });
}

/// Chooses a row with the keyboard, and does something with it.
fn press_keys(ui: &mut Ui, area: Rect, entries: &[&ClipEntry], panel: &mut Panel) {
    let Local {
        clip_choice: choice,
        clip_search: search,
        preview,
        ..
    } = &mut panel.local;
    let last = entries.len() - 1;
    choice.row = choice.row.map(|row| row.min(last));
    let Some(Event::Key { key, held }) = ui.event else {
        return;
    };
    if ui.asks_for_menu() {
        return;
    }
    let opened = preview.is_open();
    if opened {
        preview::scroll(ui, area, preview);
        if ui.event.is_none() {
            return;
        }
    }
    let page = (area.h / ROW) as usize;
    let lit = choice.lit(ui);
    let next = match (key, choice.row) {
        (Key::Up, None | Some(0)) if opened => 0,
        (Key::Down, _) => lit.map_or(0, |row| (row + 1).min(last)),
        (Key::Up, None | Some(0)) => {
            // Back to the search field.
            choice.forget();
            ui.go_back(SEARCH, search);
            ui.event = None;
            ui.redraw(area);
            return;
        }
        (Key::Up, Some(row)) => row - 1,
        (Key::PageDown, row) => (row.unwrap_or(0) + page).min(last),
        (Key::PageUp, row) => row.unwrap_or(0).saturating_sub(page),
        (Key::Enter, Some(row)) => {
            // Tab may have gone to a button in it.
            let tabbed = ui.memory.tabbed();
            if tabbed.is_none_or(|id| id == row_id(entries[row])) {
                panel.actions.push(choose(entries[row], held));
                ui.event = None;
            }
            return;
        }
        (Key::Backspace | Key::Delete, _) if held.shortcut() => {
            let Some(row) = lit else { return };
            panel.actions.push(Action::ForgetClip(entries[row].id));
            // The one behind it takes its place.
            let near = entries.get(row + 1).or(entries[..row].last());
            if let Some(near) = near {
                ui.go_along(row_id(near));
            }
            ui.event = None;
            return;
        }
        (Key::Character('p'), _) if held.shortcut() => {
            let Some(row) = lit else { return };
            let entry = entries[row];
            panel.actions.push(Action::PinClip(entry.id, !entry.pinned));
            ui.event = None;
            return;
        }
        _ => return,
    };
    choice.go_to(next);
    ui.go_along(row_id(entries[next]));
    let top = next as f32 * ROW;
    ui.scroll_to("clips", area, top, top + ROW);
    ui.event = None;
}

/// What Enter does with an entry.
fn choose(entry: &ClipEntry, held: Modifiers) -> Action {
    if held.shift {
        Action::UsePlainClip(entry.id)
    } else {
        Action::UseClip(entry.id)
    }
}

/// Draws the light behind the row that is chosen, which slides there.
fn light(ui: &mut Ui, full: Rect, row: Option<usize>, choice: &mut Choice) {
    let place = |at: f32| Rect::new(full.x, full.y + at * ROW, full.w, ROW);
    let to = row.map_or(choice.light, |row| row as f32);
    let way = place(to).union(place(choice.light));
    let id = Id::new("clip-light");
    let lit = ui.ease_bool(id, row.is_some(), way);
    if lit == 0.0 && row.is_none() {
        return;
    }
    let at = ui.ease_from(id.part("place"), to, to, 0.12, way);
    if ui.is_painting() {
        choice.light = at;
    }
    let color = ui.look.fill_strong.faded(lit);
    ui.exactly(|ui| ui.canvas.rounded(place(at), 8.0, color));
}

/// What was found the last time, and for what.
#[derive(Default)]
pub(crate) struct Found {
    /// The number of the history, and how it was looked through.
    key: Option<(u64, String, Option<Group>, bool)>,
    rows: Rc<[usize]>,
    /// The kinds of things there are.
    groups: Vec<Group>,
}

/// Looks through the history, unless nothing has changed since the last time.
fn find(state: &State, panel: &mut Panel, query: &str) -> Rc<[usize]> {
    let pinned_first = state.settings.clipboard.pinned_first;
    let group = panel.local.clip_group;
    let key = (
        state.clips.revision(),
        query.to_string(),
        group,
        pinned_first,
    );
    let found = &mut panel.local.found;
    if found.key.as_ref() != Some(&key) {
        let before = found.key.as_ref().filter(|before| {
            let same = (before.0, before.2, before.3) == (key.0, key.2, key.3);
            same && !before.1.is_empty() && query.starts_with(&before.1)
        });
        if before.is_some() {
            let mut rows = found.rows.to_vec();
            state.clips.narrow(&mut rows, query);
            found.rows = rows.into();
            found.key = Some(key);
            return found.rows.clone();
        }
        found.rows = state.clips.find(query, group, pinned_first).into();
        found.key = Some(key);
        found.groups = state.clips.groups();
        // The last thing of a kind may be gone.
        if group.is_some_and(|group| !found.groups.contains(&group)) {
            panel.local.clip_group = None;
            return find(state, panel, query);
        }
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
    if !clear(ui, &mut area, state, panel) {
        filters(ui, &mut area, panel);
    }
    let field = Field {
        hint: "Search",
        icon: Some(Icon::MagnifyingGlass),
        ..Field::default()
    };
    start_search(ui, panel);
    let (choice, blank) = (&panel.local.clip_choice, panel.local.clip_search.is_empty());
    let for_row = |event: &mut Event| is_for_row(event, choice, blank);
    let kept = ui.event.take_if(for_row);
    let held = match ui.event {
        Some(Event::Key { held, .. }) => held,
        _ => Modifiers::default(),
    };
    let edited = ui.field(SEARCH, area, &panel.local.clip_search, field);
    ui.event = kept.or(ui.event.take());
    if let Some(text) = edited.text {
        panel.local.clip_search = text;
        panel.local.clip_choice.forget();
        // Whoever types wants to see what is found.
        panel.local.preview.close();
        ui.redraw_everything();
    }
    if edited.entered {
        let query = panel.local.clip_search.trim().to_string();
        let first = find(state, panel, &query).first().copied();
        if let Some(first) = first.and_then(|index| state.clips.at(index)) {
            panel.actions.push(choose(first, held));
        }
    }
}

/// Whether a key is for the row that is lit, and not for the search field.
fn is_for_row(event: &Event, choice: &Choice, blank: bool) -> bool {
    let Event::Key { key, held } = event else {
        return false;
    };
    match key {
        Key::Enter => choice.row.is_some(),
        // A pointer that happens to be over a row does not keep the search from ending.
        Key::Backspace | Key::Delete if held.shortcut() => {
            blank || (choice.row.is_some() && !choice.by_pointer)
        }
        _ => false,
    }
}

/// Clears the history after a second click. Returns whether it waits for that.
fn clear(ui: &mut Ui, area: &mut Rect, state: &State, panel: &mut Panel) -> bool {
    let count = state.clips.iter().filter(|entry| !entry.pinned).count();
    if count == 0 {
        return false;
    }
    let waits = ui.now() < panel.local.clears_until;
    if waits {
        let label = format!("Clear {count}");
        let place = area.cut_right(ui.button_width(&label));
        area.cut_right(8.0);
        ui.redraw_at(panel.local.clears_until, EVERYWHERE);
        if ui.button("clear-clips", place, &label, Tone::Danger) {
            panel.local.clears_until = 0.0;
            panel.actions.push(Action::ClearClips);
        }
    } else {
        let place = area.cut_right(FILTER);
        let response = ui.icon_button("clear", place, Icon::Broom, 15.0, false);
        ui.tip(&response, place, "Clear all that is not pinned");
        if panel.local.found.groups.len() > 1 {
            // It is not one of the icons that only change what is shown.
            let line = area.cut_right(APART).centered(1.0, 14.0);
            ui.canvas.rect(line, ui.look.line);
        } else {
            area.cut_right(6.0);
        }
        if response.clicked {
            panel.local.clears_until = ui.now() + SURE;
            ui.redraw_everything();
        }
    }
    waits
}

/// Icons to see just one kind of thing. They take their room from the right of `area`.
fn filters(ui: &mut Ui, area: &mut Rect, panel: &mut Panel) {
    let groups = panel.local.found.groups.clone();
    if groups.len() < 2 {
        return;
    }
    let width = groups.len() as f32 * FILTER;
    let picked = if area.w - width < LEAST_FIELD {
        filter_menu(ui, area.cut_right(FILTER), &groups, panel)
    } else {
        filter_icons(ui, area.cut_right(width), &groups, panel)
    };
    area.cut_right(6.0);
    if let Some(group) = picked {
        panel.local.clip_group = group;
        panel.local.clip_choice.forget();
        panel.local.preview.close();
        ui.redraw_everything();
    }
}

/// Returns what is to be shown from now on, if somebody clicks.
fn filter_icons(ui: &mut Ui, row: Rect, groups: &[Group], panel: &Panel) -> Option<Option<Group>> {
    let chosen = panel.local.clip_group;
    let at = groups.iter().position(|group| Some(*group) == chosen);
    let id = Id::new("clip-filter");
    let lit = ui.ease_bool(id, at.is_some(), row);
    if let Some(at) = at {
        let at = ui.ease_from(id.part("place"), at as f32, at as f32, 0.2, row);
        let light = Rect::new(row.x + at * FILTER, row.y, FILTER, row.h);
        let color = ui.look.accent.faded(0.3 * lit);
        ui.exactly(|ui| ui.canvas.rounded(light.centered(26.0, 26.0), 9.0, color));
    }
    let mut rest = row;
    let mut picked = None;
    for &group in groups {
        let place = rest.cut_left(FILTER);
        let on = Some(group) == chosen;
        let response = ui.icon_button(id.part(group), place, group_icon(group), 14.0, on);
        ui.tip(&response, place, group.label());
        ui.on_or_off(&response, on);
        if response.clicked {
            picked = Some((!on).then_some(group));
        }
    }
    picked
}

/// The same as a menu, for when there is no room for icons.
fn filter_menu(ui: &mut Ui, place: Rect, groups: &[Group], panel: &Panel) -> Option<Option<Group>> {
    let chosen = panel.local.clip_group;
    let icon = chosen.map_or(Icon::SlidersHorizontal, group_icon);
    let id = Id::new("clip-filter-menu");
    let response = ui.icon_button(id, place, icon, 14.0, chosen.is_some());
    ui.tip(&response, place, "Show only one kind");
    if response.clicked {
        let labels = groups.iter().map(|group| group.label());
        let labels: Vec<&str> = std::iter::once("Everything").chain(labels).collect();
        let at = groups.iter().position(|group| Some(*group) == chosen);
        ui.open_menu(id, place, &labels, Some(at.map_or(0, |at| at + 1)))
            .line_after(1);
    }
    let picked = ui.picked(id)?;
    Some(picked.checked_sub(1).and_then(|at| groups.get(at).copied()))
}

fn group_icon(group: Group) -> Icon {
    match group {
        Group::Text => Icon::TextAlignLeft,
        Group::Links => Icon::LinkSimple,
        Group::Code => Icon::Code,
        Group::Colors => Icon::Palette,
        Group::Pictures => Icon::Image,
        Group::Files => Icon::Files,
    }
}

/// Puts the cursor into the search field when the panel has the keyboard or somebody
/// types, and lets Escape end the search.
fn start_search(ui: &mut Ui, panel: &mut Panel) {
    let local = &mut panel.local;
    let starts = std::mem::take(&mut local.starts_search) && panel.listens;
    if starts || ui.searches() {
        ui.edit(SEARCH, &local.clip_search);
    }
    let escape = matches!(
        ui.event,
        Some(Event::Key {
            key: Key::Escape,
            ..
        })
    );
    if escape && ui.is_editing(SEARCH) {
        if !local.clip_search.is_empty() {
            local.clip_search.clear();
            ui.event = None;
            ui.redraw_everything();
        } else if panel.listens {
            // Nothing is left to leave but the panel.
            ui.memory.editing = None;
        }
    }
}

fn row_id(entry: &ClipEntry) -> Id {
    Id::new(("clip", entry.id))
}

/// What the list has to do for a row.
#[derive(Default)]
struct Asked {
    /// Whether the Tab key went to it.
    tabbed: bool,
    /// Whether somebody wants to see all of it.
    preview: bool,
}

/// Draws an entry.
fn draw_row(
    ui: &mut Ui,
    row: Rect,
    entry: &ClipEntry,
    lit: bool,
    state: &State,
    panel: &mut Panel,
) -> Asked {
    let id = row_id(entry);
    let mut response = ui.interact(id, row);
    ui.focusable(id, row, &mut response);
    ui.focus_ring(&response, row, 8.0);
    ui.row(&response, lit);
    if lit {
        ui.leads(&response);
    }
    ui.point_with(&response, Pointer::Hand);
    let mut asked = Asked {
        tabbed: response.focused,
        ..Asked::default()
    };
    response.focused |= lit && ui.memory.tabbed().is_none();
    if response.clicked {
        panel.actions.push(Action::UseClip(entry.id));
    }
    let list = || {
        let mut list: Vec<_> = things_to_do(entry, state)
            .into_iter()
            .map(|(icon, name, action)| (icon, name, Some(action)))
            .collect();
        // It shows more here, and does nothing elsewhere.
        list.insert(1, (Icon::Eye, "Preview", None));
        list
    };
    match ui.actions(id, row, &response, list) {
        Some(Some(action)) => panel.actions.push(action),
        Some(None) => asked.preview = true,
        None => {}
    }
    let mut inside = row.inset_xy(8.0, 0.0);
    mark(ui, inside.cut_left(THUMB), entry, panel);
    inside.cut_left(10.0);
    if response.hovered && lit {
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
        ui.tip(&forget_response, forget, "Delete");
        if forget_response.clicked {
            panel.actions.push(Action::ForgetClip(entry.id));
        }
    } else {
        ui.later(|ui| meta(ui, &mut inside, entry, state));
    }
    content(ui, inside, entry);
    if response.hovered && panel.local.clip_choice.leads(lit) && !says_all(ui, inside, entry) {
        panel.local.preview.rest(ui, entry, row);
    }
    asked
}

/// Whether there is nothing more to know than what is in a row.
fn says_all(ui: &mut Ui, area: Rect, entry: &ClipEntry) -> bool {
    let line = match &entry.content {
        _ if matches!(entry.kind, Kind::Color(_)) => return true,
        ClipContent::Image { .. } => return false,
        // With so much, there is no need to go through all of it.
        ClipContent::Text { text, .. } if text.len() > 4 * PREVIEW => return false,
        ClipContent::Text { text, .. } if text.trim().contains('\n') => return false,
        ClipContent::Text { text, .. } => text.trim().to_owned(),
        ClipContent::Files { paths } if paths.len() > 2 => return false,
        ClipContent::Files { .. } => preview(entry),
    };
    let style = ui.look.text(12.5);
    ui.canvas.measure(&line, &style, f32::MAX).w <= area.w
}

/// What the second button offers for an entry.
fn things_to_do(entry: &ClipEntry, state: &State) -> Vec<(Icon, &'static str, Action)> {
    let mut list = vec![(Icon::Copy, "Copy", Action::UseClip(entry.id))];
    if let ClipContent::Text {
        styles: Some(_), ..
    } = entry.content
        && !state.settings.clipboard.plain_text
    {
        let plain = Action::UsePlainClip(entry.id);
        list.push((Icon::TextT, "Copy without formatting", plain));
    }
    match (&entry.content, entry.kind) {
        (ClipContent::Text { text, .. }, Kind::Link) => {
            let link = Action::OpenLink(with_scheme(text.trim()));
            list.push((Icon::ArrowSquareOut, "Open the link", link));
        }
        (ClipContent::Text { text, .. }, Kind::Email) => {
            let address = text.trim().trim_start_matches("mailto:");
            let link = Action::OpenLink(format!("mailto:{address}"));
            list.push((Icon::EnvelopeSimple, "Write an email", link));
        }
        (ClipContent::Text { text, .. }, Kind::Words)
            if View::all(state).contains(&View::Page(Page::Translate)) =>
        {
            let translate = Action::ShowTranslation(text.clone());
            list.push((Icon::Translate, "Translate", translate));
        }
        (ClipContent::Image { path, .. }, _) => {
            let open = Action::Open(path.clone());
            list.push((Icon::ArrowSquareOut, "Open", open));
        }
        (ClipContent::Files { paths }, _) => {
            if let [path] = paths.as_slice() {
                let open = Action::Open(path.clone());
                list.push((Icon::ArrowSquareOut, "Open", open));
                let reveal = Action::Reveal(path.clone());
                list.push((Icon::FolderOpen, files::REVEAL, reveal));
            }
            let shelve = Action::Shelve(paths.clone());
            list.push((Icon::Tray, "Put on the shelf", shelve));
        }
        _ => {}
    }
    let pin = Action::PinClip(entry.id, !entry.pinned);
    list.push(if entry.pinned {
        (Icon::PushPinSlash, "Unpin", pin)
    } else {
        (Icon::PushPin, "Pin", pin)
    });
    list.push((Icon::Trash, "Delete", Action::ForgetClip(entry.id)));
    list
}

/// A link that a browser takes. People also copy links like `www.example.org`.
fn with_scheme(link: &str) -> String {
    if link.contains("://") {
        link.into()
    } else {
        format!("https://{link}")
    }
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
    if let ClipContent::Image { thumbnail, .. } = &entry.content {
        let read = panel.thumbs.get(thumbnail);
        let there = ui.ease_bool(Id::new(("clip-thumb", thumbnail)), read.is_some(), place);
        // There is no icon while it is read, since it would only flash.
        let picture = read.flatten();
        if read.is_none() || (picture.is_some() && there < 1.0) {
            ui.canvas.fill(shape, look.fill);
        }
        if let Some(picture) = picture {
            ui.faded(there, |ui| ui.picture(place, 7.0, picture));
        }
        if read.is_none() || picture.is_some() {
            return;
        }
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
    let ClipContent::Text { text, .. } = &entry.content else {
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
    let mut after = area;
    after.cut_left(width);
    let rest: String = rest.chars().take(PREVIEW).collect();
    let words = || format!("{host}{rest}");
    ui.says(area, words, |ui| {
        ui.text(area, host, &style);
        if after.w > 12.0 {
            ui.text(after, &rest, &look.dim(12.5));
        }
    });
}

/// The app it came from and how long ago, at the right.
fn meta(ui: &mut Ui, inside: &mut Rect, entry: &ClipEntry, state: &State) {
    let look = ui.look;
    let ago = format::ago(entry.created, state.unix);
    let named = state.settings.clipboard.show_source && inside.w > NARROW;
    let text = match &entry.source_app {
        Some(app) if named => format!("{app} · {ago}"),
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
            let name = |at: usize| file_name(&paths[at]);
            match paths.len() {
                0 => String::from("No files"),
                1 => name(0),
                2 => format!("{} and {}", name(0), name(1)),
                n => format!("{} and {} more", name(0), n - 1),
            }
        }
    }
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

/// Brings back what was deleted last when somebody asks for that with the keyboard.
fn take_back(ui: &mut Ui, state: &State, panel: &mut Panel) {
    let undoes = matches!(
        ui.event,
        Some(Event::Key { key: Key::Character('z'), held }) if held.shortcut() && !held.shift
    );
    // What was typed can be taken back too, and that is closer.
    let local = &panel.local;
    let free = local.clip_search.is_empty() || local.clip_choice.row.is_some();
    if undoes && free && !state.forgotten.is_empty() {
        panel.actions.push(Action::RestoreClips);
        ui.event = None;
    }
}

const UNDO: &str = "Undo";

/// What is said about what was deleted, and where.
fn regrets_place(ui: &mut Ui, area: Rect, panel: &Panel) -> Rect {
    let label = deleted(panel.local.regretted);
    let style = ui.look.text(12.0);
    let label = ui.canvas.measure(&label, &style, area.w).w.ceil();
    let width = 14.0 + label + 12.0 + ui.button_width(UNDO) + 5.0;
    Rect::new(area.x, area.bottom() - 40.0, area.w, 34.0).centered(width, 34.0)
}

fn deleted(count: usize) -> String {
    match count {
        0 | 1 => "Deleted".into(),
        _ => format!("{count} deleted"),
    }
}

/// Offers to bring back what was deleted just now.
fn regrets(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    if let Some(last) = state.forgotten.last() {
        panel.local.regretted = last.entries.len();
    }
    let place = regrets_place(ui, area, panel);
    let shadow = place.inset(-14.0);
    let id = Id::new("clip-regrets");
    let there = f32::from(!state.forgotten.is_empty());
    let shown = ui.ease_from(id, 0.0, there, 0.18, shadow);
    if shown == 0.0 {
        return;
    }
    let mut place = place;
    place.y += (1.0 - shown) * 8.0;
    // What is below it does not notice the pointer.
    ui.interact(id, place);
    let look = ui.look;
    ui.faded(shown, |ui| {
        let shape = Shape::Rounded(place, 12.0.into());
        ui.canvas.shadow(shape, 7.0, Color::BLACK.faded(0.4));
        ui.canvas.fill(shape, look.background.mix(look.text, 0.13));
        ui.canvas.outline(shape, 0.5, look.line);
        let mut inside = place.inset(5.0);
        let button = inside.cut_right(ui.button_width(UNDO));
        if ui.button(id.part("undo"), button, UNDO, Tone::Plain) {
            panel.actions.push(Action::RestoreClips);
        }
        inside.cut_left(9.0);
        let words = deleted(panel.local.regretted);
        ui.silent(|ui| ui.text(inside, &words, &look.text(12.0)));
        if !state.forgotten.is_empty() {
            ui.describe_alone(&words, inside, spoken::Kind::News);
        }
    });
}

/// What is said when there is nothing to show.
fn empty(ui: &mut Ui, area: Rect, state: &State, query: &str) {
    let (icon, title, hint) = if !query.is_empty() {
        (
            Icon::MagnifyingGlass,
            "Nothing like that",
            "Try other words, or look at everything.",
        )
    } else if state.settings.clipboard.enabled {
        (
            Icon::ClipboardText,
            "Nothing copied yet",
            "What you copy shows up here, ready to be used again.",
        )
    } else {
        (
            Icon::ClipboardText,
            "The clipboard history is off",
            "Turn it on in the settings.",
        )
    };
    nothing(ui, area, icon, title, hint);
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
            state.clips.push(
                ClipContent::plain(*text),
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
        let files = ClipEntry {
            content: ClipContent::Files {
                paths: vec![r"C:\Pictures\one.jpg".into(), "/b/lake/".into()],
            },
            ..files
        };
        assert_eq!(preview(&files), "one.jpg and lake");
    }

    #[test]
    fn words_can_be_translated() {
        let (state, _) = with_clips(&["Guten Morgen"]);
        let list = things_to_do(state.clips.entries(true)[0], &state);
        let translate = Action::ShowTranslation("Guten Morgen".into());
        assert_eq!(list[1].2, translate);
    }

    #[test]
    fn what_can_be_done_depends_on_what_was_copied() {
        assert_eq!(with_scheme("ftp://a.org"), "ftp://a.org");
        assert_eq!(with_scheme("a.org:80/b"), "https://a.org:80/b");
        let copied = ["some words", "www.example.org/a", "mailto:sam@example.org"];
        let (mut state, _) = with_clips(&copied);
        state.settings.translate.enabled = false;
        let labels = |entry: &ClipEntry| -> Vec<_> {
            let list = things_to_do(entry, &state).into_iter();
            list.map(|(_, label, _)| label).collect()
        };
        // The last thing that was copied comes first.
        let entries = state.clips.entries(true);
        assert_eq!(labels(entries[2]), ["Copy", "Pin", "Delete"]);
        for (entry, link) in [
            (entries[1], "https://www.example.org/a"),
            (entries[0], "mailto:sam@example.org"),
        ] {
            let list = things_to_do(entry, &state);
            assert_eq!(list[1].2, Action::OpenLink(link.into()));
        }
        let files = ClipEntry {
            content: ClipContent::Files {
                paths: vec!["/a/one.txt".into(), "/b/two.txt".into()],
            },
            pinned: true,
            ..entries[1].clone()
        };
        let expected = ["Copy", "Put on the shelf", "Unpin", "Delete"];
        assert_eq!(labels(&files), expected);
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
    fn an_icon_shows_only_one_kind_of_thing() {
        let (state, mut panel) = with_clips(&["words", "https://example.org", "more words"]);
        let mut bench = Bench::new(500, 230);
        // The clear button is at the right, and the two icons are beside its line.
        let links = 500.0 - FILTER - APART - FILTER / 2.0;
        bench.click(links, 14.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.local.clip_group, Some(Group::Links));
        assert_eq!(*find(&state, &mut panel, ""), [1]);
        bench.click(links, 14.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.local.clip_group, None, "the same icon ends it");
        assert_eq!(find(&state, &mut panel, "").len(), 3);
    }

    #[test]
    fn a_filter_ends_with_the_last_thing_it_shows() {
        let (mut state, mut panel) = with_clips(&["words", "https://example.org"]);
        panel.local.clip_group = Some(Group::Links);
        let link = state.clips.at(find(&state, &mut panel, "")[0]).unwrap().id;
        state.clips.remove(link);
        assert_eq!(find(&state, &mut panel, "").len(), 1);
        assert_eq!(panel.local.clip_group, None);
    }

    fn press(key: Key) -> Event {
        let held = crate::Modifiers::default();
        Event::Key { key, held }
    }

    #[test]
    fn the_arrow_keys_choose_a_row_and_enter_uses_it() {
        let (state, mut panel) = with_clips(&["three", "two", "one"]);
        let mut bench = Bench::new(500, 230);
        let mut send = |panel: &mut Panel, event| {
            bench.send(event, |ui| draw(ui, AREA, &state, panel));
        };
        panel.listens = true;
        panel.local.starts_search = true;
        // Enter would take the first one already.
        send(&mut panel, press(Key::Down));
        assert_eq!(panel.local.clip_choice.row, Some(1));
        for key in [Key::Down, Key::Down, Key::Up] {
            send(&mut panel, press(key));
        }
        let row = panel.local.clip_choice.row;
        assert_eq!(row, Some(1), "it stops at the last one");
        send(&mut panel, press(Key::Enter));
        let second = state.clips.entries(true)[1].id;
        assert_eq!(panel.actions, [Action::UseClip(second)]);
        send(&mut panel, Event::Typed("t".into()));
        assert_eq!(panel.local.clip_search, "t", "typing goes to the field");
        assert_eq!(panel.local.clip_choice.row, None);
    }

    /// The rows that are lit, from what was painted.
    fn lit_rows(bench: &mut Bench, state: &State, panel: &mut Panel) -> Vec<usize> {
        bench.paint(|ui| draw(ui, AREA, state, panel));
        bench.now += 1.0;
        bench.paint(|ui| draw(ui, AREA, state, panel));
        let rows = 0..state.clips.len();
        let beside = |row: usize| (first_row_middle() + row as f32 * ROW) as usize;
        rows.filter(|row| bench.target.row(beside(*row))[4] != 0)
            .collect()
    }

    #[test]
    fn only_the_row_that_the_keys_act_on_is_lit() {
        let (state, mut panel) = with_clips(&["four", "three", "two", "one"]);
        let mut bench = Bench::new(500, 230);
        let over = |row: usize, x: f32| {
            let y = first_row_middle() + row as f32 * ROW;
            Event::Moved(Point::new(x, y))
        };
        bench.send(over(3, 200.0), |ui| draw(ui, AREA, &state, &mut panel));
        assert!(lit_rows(&mut bench, &state, &mut panel).is_empty());
        (panel.listens, panel.local.starts_search) = (true, true);
        for (event, row) in [
            // The pointer was there before the page was.
            (over(3, 200.0), 0),
            (press(Key::Down), 1),
            (over(3, 201.0), 3),
            (over(2, 201.0), 2),
            (press(Key::Up), 1),
            // It lies there still.
            (Event::Typed("o".into()), 0),
            (over(1, 201.0), 1),
            (Event::Left, 0),
        ] {
            let said = format!("{event:?}");
            bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
            let lit = lit_rows(&mut bench, &state, &mut panel);
            assert_eq!(lit, [row], "{said}");
        }
    }

    #[test]
    fn what_was_deleted_can_be_brought_back() {
        let (mut state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        let gone = state.clips.remove(1).unwrap();
        let until = bench.now + 8.0;
        let entries = vec![gone];
        state.forgotten.push(crate::Forgotten { entries, until });
        let mut place = Rect::default();
        for _ in 0..2 {
            bench.now += 1.0;
            place = bench.paint(|ui| {
                draw(ui, AREA, &state, &mut panel);
                regrets_place(ui, AREA, &panel)
            });
        }
        let button = Point::new(place.right() - 20.0, place.center().y);
        bench.click(button.x, button.y, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::RestoreClips]);
        panel.actions.clear();
        (panel.listens, panel.local.starts_search) = (true, true);
        let held = Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        };
        let undo = Event::Key {
            key: Key::Character('z'),
            held,
        };
        bench.send(undo.clone(), |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::RestoreClips]);
        // What was typed is closer.
        for event in [Event::Typed("on".into()), undo] {
            bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
        }
        assert_eq!(panel.actions.len(), 1);
        assert_eq!(panel.local.clip_search, "");
    }

    #[test]
    fn the_cursor_stays_unless_something_is_copied() {
        let (mut state, mut panel) = with_clips(&["one", "https://example.org", "two"]);
        let gone = state.clips.remove(1).unwrap();
        let (until, entries) = (f64::INFINITY, vec![gone]);
        state.forgotten.push(crate::Forgotten { entries, until });
        let mut bench = Bench::new(500, 230);
        let mut undo = Rect::default();
        for _ in 0..2 {
            bench.now += 1.0;
            undo = bench.paint(|ui| {
                draw(ui, AREA, &state, &mut panel);
                regrets_place(ui, AREA, &panel)
            });
        }
        let undo = Point::new(undo.right() - 20.0, undo.center().y);
        let row = first_row_middle();
        // Nobody asked for the keyboard but the field itself.
        for (at, stays, what) in [
            (undo, true, "undo"),
            (Point::new(500.0 - 48.0, row), true, "pin"),
            (Point::new(500.0 - 22.0, row), true, "delete"),
            (Point::new(500.0 - 14.0, 14.0), true, "clear"),
            (Point::new(200.0, row), false, "a row"),
            (Point::new(200.0, row + 2.5 * ROW), false, "nothing"),
        ] {
            let mut page = |ui: &mut Ui| draw(ui, AREA, &state, &mut panel);
            bench.click(100.0, 14.0, &mut page);
            for x in [at.x, at.x + 1.0] {
                bench.send(Event::Moved(Point::new(x, at.y)), &mut page);
            }
            assert!(bench.memory.editing.is_some());
            bench.click(at.x, at.y, &mut page);
            assert_eq!(bench.memory.editing.is_some(), stays, "{what}");
        }
        assert!(panel.actions.contains(&Action::RestoreClips));
        assert_eq!(panel.actions.len(), 4);
        // The keys act on the first row right after that.
        let mut page = |ui: &mut Ui| draw(ui, AREA, &state, &mut panel);
        bench.click(100.0, 14.0, &mut page);
        bench.click(undo.x, undo.y, &mut page);
        let held = Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        };
        let key = Key::Backspace;
        bench.send(Event::Key { key, held }, &mut page);
        bench.send(Event::Typed("tw".into()), &mut page);
        let first = state.clips.entries(true)[0].id;
        assert_eq!(panel.actions.last(), Some(&Action::ForgetClip(first)));
        assert_eq!(panel.local.clip_search, "tw");
    }

    #[test]
    fn the_space_bar_shows_all_of_an_entry() {
        let long = "a line\n".repeat(60);
        let (state, mut panel) = with_clips(&["short", &long]);
        let mut bench = Bench::new(500, 330);
        (panel.listens, panel.local.starts_search) = (true, true);
        let mut send = |panel: &mut Panel, event: Event| {
            let area = Rect { h: 330.0, ..AREA };
            let used = bench.send(event, |ui| {
                draw(ui, area, &state, panel);
                ui.event.is_none()
            });
            for _ in 0..2 {
                bench.now += 1.0;
                bench.paint(|ui| draw(ui, area, &state, panel));
            }
            used
        };
        let space = || Event::Typed(" ".into());
        // The newest is the one that was put there last.
        assert!(send(&mut panel, space()));
        assert!(panel.local.preview.is_open());
        assert_eq!(height(&panel.local, 1.0), HEIGHT + MORE);
        assert!(send(&mut panel, press(Key::Up)));
        assert!(panel.local.preview.is_open(), "nothing is above it");
        assert!(send(&mut panel, press(Key::Down)));
        assert_eq!(panel.local.preview.entry(), 1);
        assert_eq!(
            height(&panel.local, 1.0),
            HEIGHT,
            "that is enough for this one"
        );
        assert!(send(&mut panel, press(Key::Enter)));
        assert_eq!(panel.actions, [Action::UseClip(1)]);
        assert!(send(&mut panel, press(Key::Escape)));
        assert!(!panel.local.preview.is_there());
        // While something is looked for, it is a letter like any other.
        assert!(send(&mut panel, space()));
        assert!(send(&mut panel, Event::Typed("a".into())));
        assert!(!panel.local.preview.is_there());
        assert!(send(&mut panel, space()));
        assert_eq!(panel.local.clip_search, "a ");
        assert!(!panel.local.preview.is_there());
    }

    #[test]
    fn a_preview_stays_when_something_else_is_copied() {
        let (mut state, mut panel) = with_clips(&["one", "two", "three"]);
        let mut bench = Bench::new(500, 230);
        let shown = |panel: &Panel| panel.local.preview.entry();
        for event in [press(Key::Down), press(Key::Down), Event::Typed(" ".into())] {
            bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
        }
        let second = state.clips.entries(true)[1].id;
        assert_eq!(shown(&panel), second);
        let now = state.unix + 1;
        state.clips.push(ClipContent::plain("four"), None, now);
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(shown(&panel), second);
        // Without it, there is the one behind it.
        let third = state.clips.entries(true)[3].id;
        state.clips.remove(second);
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(shown(&panel), third);
    }

    #[test]
    fn a_pointer_that_rests_sees_more_of_what_does_not_fit() {
        let (state, mut panel) = with_clips(&["short", "one\ntwo\nthree"]);
        let mut bench = Bench::new(500, 230);
        let mut rest = |panel: &mut Panel, row: usize| {
            for x in [200.0, 201.0] {
                let at = Point::new(x, first_row_middle() + row as f32 * ROW);
                bench.send(Event::Moved(at), |ui| draw(ui, AREA, &state, panel));
            }
            let mut seen = Vec::new();
            for _ in 0..3 {
                bench.paint(|ui| draw(ui, AREA, &state, panel));
                seen.push(panel.local.preview.is_there());
                bench.now += 1.0;
            }
            seen
        };
        assert_eq!(rest(&mut panel, 0), [false, true, true]);
        assert_eq!(
            rest(&mut panel, 1),
            [true, false, false],
            "it says everything"
        );
    }

    #[test]
    fn a_narrow_page_has_its_filters_in_a_menu() {
        let (state, mut panel) = with_clips(&["words", "https://example.org"]);
        let area = Rect::new(0.0, 0.0, 200.0, 230.0);
        let mut bench = Bench::new(200, 230);
        let mut page = |ui: &mut Ui| {
            draw(ui, area, &state, &mut panel);
            ui.overlays(area);
        };
        bench.click(200.0 - FILTER - APART - FILTER / 2.0, 14.0, &mut page);
        // Everything is chosen, and words come before links.
        for key in [Key::Down, Key::Down, Key::Enter] {
            bench.send(press(key), &mut page);
        }
        bench.settle(&mut page);
        assert_eq!(panel.local.clip_group, Some(Group::Links));
    }

    #[test]
    fn tab_and_the_arrow_keys_share_a_row() {
        let (state, mut panel) = with_clips(&["three", "two", "one"]);
        let entries = state.clips.entries(true);
        let mut bench = Bench::new(500, 230);
        let mut send = |panel: &mut Panel, event| {
            bench.send(event, |ui| draw(ui, AREA, &state, panel));
            bench.settle(|ui| draw(ui, AREA, &state, panel));
            bench.memory.tabbed()
        };
        (panel.listens, panel.local.starts_search) = (true, true);
        for (key, row, has_ring) in [
            (Key::Down, 1, false),
            (Key::Down, 2, false),
            // From the field, it goes to the first one.
            (Key::Tab, 0, true),
            (Key::Tab, 1, true),
            (Key::Down, 2, true),
            (Key::Up, 1, true),
        ] {
            let ring = send(&mut panel, press(key));
            assert_eq!(panel.local.clip_choice.row, Some(row));
            assert_eq!(ring, has_ring.then(|| row_id(entries[row])));
        }
        send(&mut panel, press(Key::Enter));
        assert_eq!(panel.actions, [Action::UseClip(entries[1].id)]);
        // Above the first one is the field again.
        for key in [Key::Up, Key::Up] {
            send(&mut panel, press(key));
        }
        assert_eq!(panel.local.clip_choice.row, None);
        assert_eq!(send(&mut panel, Event::Typed(" t".into())), None);
        assert_eq!(panel.local.clip_search, " t");
    }

    #[test]
    fn keys_open_what_can_be_done_with_the_chosen_row() {
        let (state, mut panel) = with_clips(&["two", "one"]);
        let mut bench = Bench::new(500, 230);
        (panel.listens, panel.local.starts_search) = (true, true);
        for event in [
            press(Key::Down),
            press(Key::Menu),
            Event::Typed("pi".into()),
            press(Key::Enter),
            Event::Left,
        ] {
            bench.send(event, |ui| {
                draw(ui, AREA, &state, &mut panel);
                ui.overlays(AREA);
            });
        }
        let second = state.clips.entries(true)[1].id;
        assert_eq!(panel.actions, [Action::PinClip(second, true)]);
        assert_eq!(panel.local.clip_search, "");
    }

    #[test]
    fn a_shortcut_forgets_the_chosen_row_instead_of_the_search() {
        let (state, mut panel) = with_clips(&["three", "two", "one"]);
        let mut bench = Bench::new(500, 230);
        let mut send = |panel: &mut Panel, event| {
            bench.send(event, |ui| draw(ui, AREA, &state, panel));
        };
        panel.listens = true;
        panel.local.starts_search = true;
        let held = crate::Modifiers {
            command: true,
            control: true,
            ..crate::Modifiers::default()
        };
        let forget = Event::Key {
            key: Key::Backspace,
            held,
        };
        send(&mut panel, Event::Typed("t".into()));
        send(&mut panel, press(Key::Down));
        send(&mut panel, forget.clone());
        let second = state.clips.at(find(&state, &mut panel, "t")[1]).unwrap().id;
        assert_eq!(panel.actions, [Action::ForgetClip(second)]);
        assert_eq!(panel.local.clip_search, "t", "the search is still there");
        for _ in 0..2 {
            send(&mut panel, press(Key::Up));
        }
        send(&mut panel, forget);
        assert_eq!(
            panel.local.clip_search, "",
            "without a row it is for the field"
        );
    }

    #[test]
    fn text_can_be_copied_without_its_formatting() {
        let (mut state, mut panel) = with_clips(&["one"]);
        let entry = |state: &State| state.clips.iter().next().unwrap().clone();
        let offers = |state: &State| {
            let list = things_to_do(&entry(state), state);
            list.contains(&(
                Icon::TextT,
                "Copy without formatting",
                Action::UsePlainClip(1),
            ))
        };
        assert!(!offers(&state), "it has none");
        let styled = ClipContent::Text {
            text: "one".into(),
            styles: Some("/tmp/one.styles".into()),
        };
        state.clips.push(styled, None, 2);
        assert!(offers(&state));
        let mut bench = Bench::new(500, 230);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        for (key, held) in [(Key::Down, Modifiers::default()), (Key::Enter, shift)] {
            bench.send(Event::Key { key, held }, |ui| {
                draw(ui, AREA, &state, &mut panel)
            });
        }
        assert_eq!(panel.actions, [Action::UsePlainClip(1)]);
        // The same goes for what was looked for.
        panel.actions.clear();
        (panel.listens, panel.local.starts_search) = (true, true);
        for event in [
            Event::Typed("on".into()),
            Event::Key {
                key: Key::Enter,
                held: shift,
            },
        ] {
            bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
        }
        assert_eq!(panel.actions, [Action::UsePlainClip(1)]);
        state.settings.clipboard.plain_text = true;
        assert!(!offers(&state), "it always is");
    }

    #[test]
    fn escape_ends_the_search_and_then_leaves() {
        let (state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        panel.listens = true;
        panel.local.starts_search = true;
        bench.send(Event::Typed("o".into()), |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.local.clip_search, "o");
        bench.send(press(Key::Escape), |ui| {
            draw(ui, AREA, &state, &mut panel);
            assert!(ui.event.is_none());
        });
        assert_eq!(panel.local.clip_search, "");
        bench.send(press(Key::Escape), |ui| {
            draw(ui, AREA, &state, &mut panel);
            assert!(ui.event.is_some(), "the panel closes with it");
        });
    }

    #[test]
    fn the_buttons_pin_and_forget() {
        let (state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        let id = state.clips.entries(true)[0].id;
        let y = first_row_middle();
        let pin = 500.0 - 8.0 - 8.0 - 56.0 + 13.0;
        // Nobody has seen the buttons before the pointer moves.
        bench.click(pin, y, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::UseClip(id)]);
        panel.actions.clear();
        // Hovering brings the buttons; the pin is the left one of the two.
        bench.click(pin + 1.0, y, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::PinClip(id, true)]);
        panel.actions.clear();
        bench.click(500.0 - 8.0 - 8.0 - 13.0, y, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.actions, [Action::ForgetClip(id)]);
    }

    #[test]
    fn clearing_takes_two_clicks() {
        let (mut state, mut panel) = with_clips(&["one"]);
        let mut bench = Bench::new(500, 230);
        let click = |bench: &mut Bench, state: &State, panel: &mut Panel| {
            bench.click(500.0 - 14.0, 14.0, |ui| draw(ui, AREA, state, panel));
        };
        click(&mut bench, &state, &mut panel);
        assert!(panel.actions.is_empty());
        bench.now += SURE + 1.0;
        click(&mut bench, &state, &mut panel);
        assert!(panel.actions.is_empty(), "the first click was long ago");
        click(&mut bench, &state, &mut panel);
        assert_eq!(panel.actions, [Action::ClearClips]);
        let id = state.clips.at(0).unwrap().id;
        state.clips.set_pinned(id, true);
        panel.actions.clear();
        click(&mut bench, &state, &mut panel);
        click(&mut bench, &state, &mut panel);
        assert!(panel.actions.is_empty(), "nothing would go");
    }
}
