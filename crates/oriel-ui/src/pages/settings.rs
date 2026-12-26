//! Everything that can be changed, section by section.

mod color;
mod effect;

use super::{Local, about, themes};
use crate::{
    Action, Event, Id, Key, Pointer, Response, Stage, State, Ui,
    motion::FRAME,
    panel::{Panel, shows},
    spoken,
    widgets::{Field, Meaning},
};
use oriel_core::settings::{
    self, Entry, Kind, SECTIONS, Section, Settings, Values, WORKED_ON, WORKED_ON_NAME,
};
use oriel_draw::{Align, Icon, Point, Rect, Size, TextStyle};
use serde_json::{Value, json};

pub(crate) use effect::why_idle;

const SIDE: f32 = 134.0;
/// The sections have no names on pages that are narrower than this.
const NARROW: f32 = 420.0;
const SECTION_ROW: f32 = 28.0;
const ROW: f32 = 35.0;
/// Height of a line of chips.
const CHIPS: f32 = 29.0;
/// Height of the name of a section among what was found.
const TITLE: f32 = 26.0;
/// Distance between two cards.
const GAP: f32 = 10.0;
/// Room for each line about the setting under the pointer.
const HELP: f32 = 14.0;
/// Distance from the edge of the card to what is on it.
const MARGIN: f32 = 12.0;
/// The most room for something that changes a setting.
const CONTROL: f32 = 160.0;
/// The most and the least room for a slider, and that for the number beside it.
const SLIDER: (f32, f32) = (118.0, 80.0);
const NUMBER: f32 = 48.0;
/// Room for the longest names. What it leaves is for the sliders, so that all of them are as
/// long.
const NAME: f32 = 126.0;
/// Room for the arrow that sets a setting back.
const BACK: f32 = 26.0;
/// The least distance between the name of a setting and what is beside it.
const APART: f32 = 10.0;
/// How much of a setting is missing that does nothing right now.
const IDLE: f32 = 0.55;
const SEARCH: &str = "settings-search";
/// The keys that lead to the search.
const FIND: &str = if cfg!(target_os = "macos") {
    "⌘F"
} else {
    "Ctrl+F"
};
/// What is said about a text that is no colour.
const NO_COLOR: &str =
    "This is no colour yet. Write one like #ff9f0a, fa0, rgb(255, 159, 10) or orange.";
/// How many seconds a setting stays lit that somebody was led to, and how many it takes
/// for the light to go out.
const LIT: f64 = 1.0;
const FADES: f64 = 0.7;

/// Settings that are shown together, with a title if they need one.
#[derive(Default)]
struct Group {
    title: Option<&'static str>,
    /// Whether the themes come first.
    themes: bool,
    /// Whether the closed shape can be looked at from there.
    eye: bool,
    /// Whether it begins with what this program is.
    about: bool,
    entries: Vec<&'static Entry>,
}

/// Where the parts of the page are.
struct Frame {
    /// Whether the sections have names.
    named: bool,
    /// How many lines there can be about a setting.
    lines: usize,
    search: Rect,
    sections: Rect,
    list: Rect,
    /// How wide the list is once the panel does not move.
    wide: f32,
    /// The height of what this program is, if that has its place below the list.
    about: Option<f32>,
    help: Rect,
}

impl Frame {
    /// The page does not get another order while the panel grows or shrinks, so that
    /// follows from the size it will have.
    fn new(area: Rect, room: f32, panel: &Panel, state: &State) -> Self {
        let named = panel.page_width(state) >= NARROW;
        let mut list = area;
        let mut sections = list.cut_left(if named { SIDE * room } else { 32.0 });
        list.cut_left(12.0);
        let column = if named { &mut sections } else { &mut list };
        let search = column.cut_top(27.0);
        column.cut_top(7.0);
        let lines = if named { 2 } else { 4 };
        let help = list.cut_bottom(HELP * lines as f32 * room);
        list.cut_bottom(8.0);
        // It stays in sight, unless that would leave no room for the general settings.
        let about = is_general(&panel.local).then(|| about::height(state) + GAP);
        let about = about.filter(|height| list.h - height >= 3.0 * ROW);
        list.cut_bottom(about.unwrap_or_default());
        Self {
            named,
            lines,
            search,
            sections,
            wide: list.w + panel.page_width(state) - area.w,
            list,
            about,
            help,
        }
    }
}

/// What the list shows.
struct List {
    /// Its scroll position and the way it comes in belong to this.
    id: Id,
    /// Whether it is about something that was looked for.
    found: bool,
    /// How wide it is once the panel does not move. What is in it keeps its order until
    /// then.
    wide: f32,
    groups: Vec<Group>,
}

impl List {
    fn new(state: &State, local: &Local, frame: &Frame) -> Self {
        let section = section(local);
        let looks = !local.settings_search.is_empty();
        let found = if looks {
            settings::search(&local.settings_search)
        } else {
            let entries = section.entries.iter().filter(|entry| entry.works_here());
            vec![(section, entries.collect())]
        };
        let mut groups = Vec::new();
        for (section, entries) in found {
            let mut group = Group {
                title: (looks || !frame.named).then_some(section.title),
                themes: section.id == "appearance" && !looks,
                about: is_general(local) && frame.about.is_none(),
                ..Group::default()
            };
            for entry in entries {
                if let Some(heading) = entry.heading().filter(|_| !looks) {
                    let next = Group {
                        title: Some(heading),
                        ..Group::default()
                    };
                    groups.push(std::mem::replace(&mut group, next));
                }
                group.eye |= !looks && shows(entry.key, state) == Some(Stage::Closed);
                group.entries.push(entry);
            }
            groups.push(group);
        }
        if looks && about::is_meant(&local.settings_search) {
            groups.push(Group {
                title: Some("Oriel"),
                about: true,
                ..Group::default()
            });
        }
        Self {
            id: Id::new(("entries", looks, local.section, frame.about.is_some())),
            found: looks,
            wide: frame.wide,
            groups,
        }
    }

    /// Everything in it with its place, as far as that is from the top, and the height
    /// of it all.
    fn parts(
        &self,
        ui: &mut Ui,
        values: &Values,
        state: &State,
        width: f32,
    ) -> (Vec<(Rect, Part)>, f32) {
        let mut parts = Vec::new();
        let mut y = 0.0;
        let mut add = |part: Part, height: f32, gap: f32| {
            parts.push((Rect::new(0.0, y, width, height), part));
            y += height + gap;
        };
        for group in &self.groups {
            if let Some(title) = group.title {
                let eye = group.eye;
                add(Part::Title { title, eye }, TITLE, 0.0);
            }
            if group.themes {
                add(Part::Themes, themes::height(self.wide, ui.look.room), GAP);
            }
            if group.about {
                add(Part::About, about::height(state), GAP);
            }
            // The heights depend on what fits beside the names, and on how many lines the
            // chips need.
            let heights = group.entries.iter();
            let heights = heights.map(|entry| row_height(ui, entry, values, state, self.wide));
            let heights: Vec<f32> = heights.collect();
            if !heights.is_empty() {
                let all: f32 = heights.iter().sum();
                add(Part::Card, all, -all);
                let last = heights.len() - 1;
                for (index, (entry, height)) in group.entries.iter().zip(heights).enumerate() {
                    let gap = if index == last { GAP } else { 0.0 };
                    let first = index == 0;
                    add(Part::Entry { entry, first }, height, gap);
                }
            }
        }
        (parts, (y - GAP).max(0.0))
    }
}

/// Something in the list.
enum Part {
    Title {
        title: &'static str,
        eye: bool,
    },
    Themes,
    /// What is behind the settings that belong together.
    Card,
    Entry {
        entry: &'static Entry,
        /// Whether it is at the top of its card.
        first: bool,
    },
    About,
}

/// The section that was chosen.
fn section(local: &Local) -> &'static Section {
    &SECTIONS[local.section.min(SECTIONS.len() - 1)]
}

/// Whether the general settings are shown.
fn is_general(local: &Local) -> bool {
    section(local).id == "general" && local.settings_search.is_empty()
}

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    ui.leave_picker();
    let frame = Frame::new(area, ui.look.room, panel, state);
    search(ui, frame.search, panel);
    sections(ui, frame.sections, frame.named, panel);
    let (area, mut help) = (frame.list, frame.help);
    let list = List::new(state, &panel.local, &frame);
    let mut seen = Seen::default();
    if list.groups.is_empty() {
        let hint = "Try another word, such as colour.";
        super::nothing(ui, area, Icon::MagnifyingGlass, "No such setting", hint);
    } else {
        // Another section comes in gently.
        let shown = ui.ease_from(list.id, 0.0, 1.0, 0.18, area.union(help));
        ui.faded(shown, |ui| {
            seen = entries(ui, area, &list, state, panel);
            // What is below stays close to a short list.
            let mut end = area.y + seen.height.min(area.h);
            if let Some(height) = frame.about {
                let place = Rect::new(area.x, end + GAP, area.w, height - GAP);
                about::draw(ui, place, state, panel);
                end += height;
            }
            help.y = help.y.min(end + 8.0);
        });
    }
    if ui.is_painting() && sought(ui, panel).is_some_and(|(_, age)| age >= LIT + FADES) {
        panel.local.sought = None;
    }
    let local = &mut panel.local;
    if std::mem::replace(&mut local.pointed, seen.pointed) != seen.pointed {
        // What is under the pointer is only certain while painting, and then this
        // may be outside of what is painted now.
        ui.redraw_at(ui.now(), help);
    }
    if !ui.is_painting() && std::mem::replace(&mut local.keyed, seen.keyed) != seen.keyed {
        ui.redraw(help);
    }
    let explained = local.pointed.or(local.keyed);
    let versions = about::explanation(state);
    let about = match explained.and_then(settings::entry) {
        Some(entry) if ui.is_unclear(setting(entry)) => NO_COLOR,
        Some(entry) => why_idle(entry.key, state).unwrap_or(entry.help),
        None if list.found => "",
        None if is_general(local) => versions.as_deref().unwrap_or(section(local).about),
        None => section(local).about,
    };
    let inside = help.inset_xy(MARGIN, 0.0);
    let shown = ui.ease_from(Id::new(("help", about)), 0.0, 1.0, 0.14, help);
    let style = ui.look.dim(10.5).lines(frame.lines);
    ui.faded(shown, |ui| ui.text(inside, about, &style));
}

/// Where a setting or a title is on a page of some size. If it was at the height `y`
/// before, the list is scrolled so that it is there again.
pub(crate) fn place_of(
    ui: &mut Ui,
    area: Rect,
    key: &str,
    y: Option<f32>,
    state: &State,
    panel: &Panel,
) -> Option<Rect> {
    let frame = Frame::new(area, ui.look.room, panel, state);
    let (list, area) = (List::new(state, &panel.local, &frame), frame.list);
    let (parts, height) = list.parts(ui, &state.settings.values(), state, area.w);
    let is_it = |part: &Part| match part {
        Part::Entry { entry, .. } => entry.key == key,
        Part::Title { title, .. } => *title == key,
        _ => false,
    };
    let (place, _) = parts.into_iter().find(|(_, part)| is_it(part))?;
    if let Some(y) = y {
        ui.scroll_back(list.id, area, height, place, y);
    }
    Some(place.shifted(area.x, area.y - ui.seen_scrolled(list.id)))
}

/// Draws one setting that is not on its page, or a title.
pub(crate) fn draw_alone(
    ui: &mut Ui,
    place: Rect,
    key: &'static str,
    state: &State,
    panel: &mut Panel,
) {
    if let Some(entry) = settings::entry(key) {
        let values = state.settings.values();
        draw_entry(ui, place, place.w, entry, &values, state, panel);
    } else {
        title(ui, place, key, true, state, panel);
    }
}

/// The title of a card, with a button to look at the closed shape if that is what the
/// card is about.
fn title(
    ui: &mut Ui,
    place: Rect,
    title: &'static str,
    eye: bool,
    state: &State,
    panel: &mut Panel,
) {
    let mut line = place.inset_xy(MARGIN, 0.0);
    line.cut_bottom(5.0);
    if eye {
        let button = line.cut_right(20.0).centered(20.0, 20.0);
        let id = Id::new(("look", title));
        let response = ui.icon_button(id, button, Icon::Eye, 13.0, panel.is_trying());
        ui.tip(&response, button, "Look at the closed shape");
        if response.clicked {
            panel.look_around(ui, state, title, place);
        }
    }
    ui.heading(line, title, &ui.look.bold(11.0));
}

/// The field to find a setting with.
fn search(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let local = &mut panel.local;
    match &ui.event {
        Some(Event::Key { key, held }) if *key == Key::Character('f') && held.shortcut() => {
            ui.edit_all(SEARCH, &local.settings_search);
            ui.event = None;
            ui.redraw(area);
        }
        Some(Event::Key {
            key: Key::Escape, ..
        }) if ui.is_editing(SEARCH) && !local.settings_search.is_empty() => {
            local.settings_search.clear();
            ui.event = None;
            ui.redraw_everything();
        }
        _ => {}
    }
    if ui.searches() {
        ui.edit_all(SEARCH, &local.settings_search);
    }
    let field = Field {
        hint: "Search",
        keys: FIND,
        icon: Some(Icon::MagnifyingGlass),
        ..Field::default()
    };
    let edited = ui.field(SEARCH, area, &local.settings_search, field);
    if let Some(text) = edited.text {
        local.settings_search = text;
        ui.redraw_everything();
    }
}

/// Leads to a section by its id, or to one setting by its key.
pub(crate) fn show(local: &mut Local, place: &'static str) {
    let id = place.split('.').next();
    if let Some(index) = SECTIONS.iter().position(|section| Some(section.id) == id) {
        local.section = index;
        local.settings_search.clear();
        local.sought = Some(place);
    }
}

/// The icon and the names of a place that [`show`] leads to, and of what it belongs to.
pub(crate) fn name(place: &str) -> (Icon, &'static str, &'static str) {
    let id = place.split('.').next();
    let section = SECTIONS.iter().find(|section| Some(section.id) == id);
    match (section, settings::entry(place)) {
        (Some(section), Some(entry)) => (icon(section), entry.name(), section.title),
        (Some(section), None) => (icon(section), section.title, "Settings"),
        _ => (Icon::GearSix, "Settings", "Oriel"),
    }
}

/// The place that somebody was led to, and for how many seconds they have seen it.
fn sought(ui: &mut Ui, panel: &Panel) -> Option<(&'static str, f64)> {
    let place = panel.local.sought?;
    Some((place, ui.since(Id::new(("sought", place)))))
}

/// The same in the moment when they come there.
fn arrival(ui: &mut Ui, panel: &Panel) -> Option<&'static str> {
    let (place, age) = sought(ui, panel)?;
    (age == 0.0).then_some(place)
}

/// The list of sections at the left, only their icons unless it is `named`.
fn sections(ui: &mut Ui, area: Rect, named: bool, panel: &mut Panel) {
    let look = ui.look;
    let height = SECTIONS.len() as f32 * SECTION_ROW;
    if arrival(ui, panel).is_some() {
        let top = panel.local.section as f32 * SECTION_ROW;
        ui.start_scrolled("sections", area, top + SECTION_ROW / 2.0);
    }
    ui.scroll("sections", area, height, |ui, full| {
        // The light behind the chosen section slides to the next one.
        let at = panel.local.section as f32;
        let at = ui.ease_from(Id::new("section-light"), at, at, 0.2, full);
        let light = Rect::new(full.x, full.y + at * SECTION_ROW, full.w, SECTION_ROW);
        let on = panel.local.settings_search.is_empty();
        let on = ui.ease_bool(Id::new("section-on"), on, full);
        ui.exactly(|ui| ui.canvas.rounded(light, 8.0, look.fill_strong.faded(on)));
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
            let chosen = index == panel.local.section && panel.local.settings_search.is_empty();
            let id = Id::new(("section", section.id));
            let response = ui.tile(id, row, 8.0);
            ui.row(&response, chosen);
            if response.clicked && !chosen {
                panel.local.section = index;
                panel.local.settings_search.clear();
                ui.redraw_everything();
            }
            let mut inside = row.inset_xy(8.0, 0.0);
            let mark = if named { inside.cut_left(18.0) } else { row };
            inside.cut_left(8.0);
            let lit = ui.ease_bool(id.part("icon"), chosen, row);
            let color = look.dim.mix(look.accent, lit);
            ui.canvas
                .icon(mark.centered(15.0, 15.0), icon(section), look.icons, color);
            if !named {
                ui.tip(&response, row, section.title);
                continue;
            }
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
    Icon::from_name(section.icon).unwrap_or(Icon::SlidersHorizontal)
}

/// What is known once the settings are drawn.
#[derive(Default)]
struct Seen {
    /// The one that the pointer is at.
    pointed: Option<&'static str>,
    /// The one that the keyboard acts on, except while painting.
    keyed: Option<&'static str>,
    /// How high they are together.
    height: f32,
}

/// Cards with settings.
fn entries(ui: &mut Ui, area: Rect, list: &List, state: &State, panel: &mut Panel) -> Seen {
    let look = ui.look;
    let values = state.settings.values();
    let (parts, height) = list.parts(ui, &values, state, area.w);
    let mut seen = Seen {
        height,
        ..Seen::default()
    };
    if let Some(sought) = arrival(ui, panel) {
        let is_sought =
            |part: &Part| matches!(part, Part::Entry { entry, .. } if entry.key == sought);
        if let Some((place, _)) = parts.iter().find(|(_, part)| is_sought(part)) {
            ui.start_scrolled(list.id, area, place.center().y);
        }
    }
    let picked = parts.iter().find_map(|(place, part)| match part {
        Part::Entry { entry, .. } => ui.around_picker(setting(entry), *place),
        _ => None,
    });
    ui.scroll_around(list.id, area, height, picked, |ui, full| {
        for (place, part) in parts {
            let place = place.shifted(full.x, full.y);
            match part {
                Part::Card => ui.canvas.rounded(place, 12.0, look.card),
                Part::Title { title: name, eye } => {
                    let alone = panel.floating(name, ui.now());
                    if alone.is_none() || !ui.is_painting() {
                        title(ui, alone.unwrap_or(place), name, eye, state, panel);
                    }
                }
                Part::Themes => {
                    ui.canvas.rounded(place, 12.0, look.card);
                    if ui.sees(place) {
                        themes::draw(ui, place, list.wide, state, panel);
                    }
                }
                Part::About => about::draw(ui, place, state, panel),
                Part::Entry { entry, first } if ui.sees(place) => {
                    if !first {
                        let line = Rect::new(place.x + MARGIN, place.y, place.w - MARGIN, 0.5);
                        ui.canvas.rect(line, look.line);
                    }
                    let mut place = place;
                    if let Some(alone) = panel.floating(entry.key, ui.now()) {
                        if ui.is_painting() {
                            // It is on its own, above all of this.
                            let mut pointer = ui.memory.pointer.into_iter();
                            let pointed = pointer.any(|at| alone.contains(at));
                            seen.pointed = pointed.then_some(entry.key).or(seen.pointed);
                            continue;
                        }
                        place = alone;
                    }
                    let (pointed, keyed) = ui.with_keys(|ui| {
                        draw_entry(ui, place, list.wide, entry, &values, state, panel)
                    });
                    seen.pointed = pointed.then_some(entry.key).or(seen.pointed);
                    seen.keyed = keyed.then_some(entry.key).or(seen.keyed);
                }
                Part::Entry { .. } => {}
            }
        }
    });
    seen
}

/// How the name of a setting and what changes it share their row.
struct Fit {
    /// How wide what changes it is.
    control: f32,
    /// The size of the name, and how high the line is that it is in.
    name: Size,
    line: f32,
    /// Whether what changes it is below the name, as there is not enough room beside it.
    below: bool,
}

impl Fit {
    fn new(ui: &mut Ui, entry: &Entry, value: &Value, state: &State, width: f32) -> Self {
        let inside = width - 2.0 * MARGIN;
        let wanted = wanted(ui, entry, value, state);
        let least = match entry.kind {
            Kind::Number { .. } => {
                let number = wanted - SLIDER.0;
                let spare = inside - BACK - APART - NAME * ui.look.type_scale - number;
                spare.clamp(SLIDER.1, SLIDER.0) + number
            }
            // A row does not change with the typeface that somebody picks.
            Kind::Font => CONTROL,
            _ => wanted,
        };
        let style = ui.look.text(12.5);
        let mut name = ui.canvas.measure(entry.name(), &style, f32::MAX);
        name.w = name.w.ceil();
        let beside = inside - least - BACK - APART;
        let below = match entry.kind {
            Kind::Order(_) => true,
            Kind::Toggle => false,
            _ => name.w > beside,
        };
        let most = if below { inside - BACK - APART } else { beside };
        if name.w > most {
            name = ui.canvas.measure(entry.name(), &style.lines(3), most);
            name.w = most;
        }
        Self {
            control: wanted.min(if below { inside } else { least }),
            name,
            line: ROW.max(name.h + 10.0),
            below,
        }
    }

    /// How high the row is with so many lines below the name.
    fn height(&self, lines: f32) -> f32 {
        let more = if lines > 0.0 {
            lines * CHIPS + 2.0
        } else {
            0.0
        };
        self.line + more
    }
}

/// How wide something that changes a setting is where there is enough room.
fn wanted(ui: &mut Ui, entry: &Entry, value: &Value, state: &State) -> f32 {
    match entry.kind {
        Kind::Toggle => 40.0,
        Kind::Number { .. } => SLIDER.0 + 6.0 + NUMBER * ui.look.room,
        Kind::Choice(options) => {
            let labels: Vec<&str> = options.iter().map(|(_, label)| *label).collect();
            choice_width(ui, &labels).1
        }
        Kind::Screen => {
            let (_, names) = screens(value, state);
            choice_width(ui, &names).1
        }
        Kind::Color => color::width(ui),
        Kind::Font => {
            let style = ui.look.text(12.0);
            let width = ui.canvas.measure(typeface_name(value), &style, f32::MAX).w;
            CONTROL.min(width.ceil() + 40.0)
        }
        Kind::Shortcut | Kind::Text(_) | Kind::List(_) => CONTROL,
        Kind::Order(_) => 0.0,
    }
}

fn row_height(ui: &mut Ui, entry: &Entry, values: &Values, state: &State, width: f32) -> f32 {
    let value = values.get(entry.key).unwrap_or(&Value::Null);
    let fit = Fit::new(ui, entry, value, state, width);
    match entry.kind {
        Kind::Order(options) => {
            let chips = chips(ui, options, value, width - 2.0 * MARGIN);
            fit.height(chips.last().map_or(1.0, |chip| chip.place.y / CHIPS + 1.0))
        }
        Kind::Color => fit.height(f32::from(fit.below)) + ui.picker_height(setting(entry)),
        _ => fit.height(f32::from(fit.below)),
    }
}

fn setting(entry: &Entry) -> Id {
    Id::new(("setting", entry.key))
}

/// One setting and what changes it, dimmed if it does nothing right now. Returns whether
/// the pointer is at it.
fn draw_entry(
    ui: &mut Ui,
    row: Rect,
    wide: f32,
    entry: &'static Entry,
    values: &Values,
    state: &State,
    panel: &mut Panel,
) -> bool {
    let idle = why_idle(entry.key, state);
    let dimmed = ui.ease_bool(Id::new(("idle", entry.key)), idle.is_some(), row);
    ui.named(entry.name(), idle.unwrap_or(entry.help), |ui| {
        ui.faded(1.0 - IDLE * dimmed, |ui| {
            draw_line(ui, row, wide, entry, values, state, panel)
        })
    })
}

fn draw_line(
    ui: &mut Ui,
    row: Rect,
    wide: f32,
    entry: &'static Entry,
    values: &Values,
    state: &State,
    panel: &mut Panel,
) -> bool {
    let look = ui.look;
    let id = setting(entry);
    let value = values.get(entry.key).unwrap_or(&Value::Null);
    let response = ui.interact(id.part("row"), row);
    let lit = ui.ease_bool(id.part("row"), response.hovered, row);
    ui.canvas
        .rounded(row.inset(3.0), 9.0, look.fill.faded(0.6 * lit));
    if let Some((_, age)) = sought(ui, panel).filter(|(place, _)| *place == entry.key) {
        let lit = (1.0 - (age - LIT) / FADES).clamp(0.0, 1.0) as f32;
        ui.canvas
            .rounded(row.inset(3.0), 9.0, look.accent.faded(0.3 * lit));
        ui.redraw_at(ui.now() + (LIT - age).max(FRAME), row);
    }
    let fit = Fit::new(ui, entry, value, state, wide);
    let mut inside = row.inset_xy(MARGIN, 0.0);
    let mut line = inside.cut_top(fit.line);
    let middle = line.y + (line.h - fit.name.h) / 2.0;
    let name = Rect::new(line.x, middle, fit.name.w, fit.name.h);
    ui.text(name, entry.name(), &look.text(12.5).lines(3));

    let back = line.cut_right(BACK);
    let changed = if let Kind::Order(options) = entry.kind {
        let default = reset(ui, id, back, entry, value);
        let inside = Rect {
            w: wide - 2.0 * MARGIN,
            ..inside
        };
        default.or_else(|| order(ui, id, inside, options, value, panel))
    } else {
        // It moves there where a row gets another width before somebody's eyes.
        let below = ui.ease_bool(id.part("below"), fit.below, row);
        let mut beside = line.union(back);
        let room = beside.w - fit.name.w - APART - BACK;
        let beside = beside.cut_right(fit.control.min(room));
        let width = match entry.kind {
            Kind::Number { .. } | Kind::Shortcut | Kind::Text(_) | Kind::List(_) => inside.w,
            _ => fit.control.min(inside.w),
        };
        let under = Rect::new(inside.x, inside.y, width, CHIPS - 4.0);
        let place = beside.mix(under, below);
        let before = Rect {
            x: beside.x - BACK,
            ..back
        };
        let mut control = control(ui, id, place, entry, value, state, &response);
        if entry.kind == Kind::Color {
            let above = fit.height(f32::from(fit.below));
            control = control.or_else(|| color::pick(ui, id, (row, above), entry, values, state));
            let along = control.iter().filter_map(|_| color::along(entry, values));
            panel.actions.extend(along);
        }
        reset(ui, id, before.mix(back, below), entry, value).or(control)
    };
    let held = matches!(entry.kind, Kind::Number { .. })
        && ui.memory.held.is_some_and(|(held, _)| held == Id::new(id));
    if !ui.is_painting() && (held || changed.is_some()) {
        panel.try_out(ui, state, entry.key, row);
    }
    if let Some(value) = changed {
        panel.actions.push(Action::Set(entry.key, value));
    }
    response.hovered
}

/// Offers the default of a setting that has another value.
fn reset(ui: &mut Ui, id: Id, area: Rect, entry: &Entry, value: &Value) -> Option<Value> {
    let default = Settings::defaults().get(entry.key)?;
    if same(default, value) {
        return None;
    }
    let place = area.centered(20.0, 20.0);
    let id = id.part("reset");
    let response = ui.icon_button(id, place, Icon::ArrowCounterClockwise, 12.0, false);
    ui.tip(&response, place, "Set it back");
    response.clicked.then(|| default.clone())
}

/// Numbers can be stored a little differently from how they were given.
fn same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => (one - other).abs() < 1e-4,
        _ => one == other,
    }
}

/// What changes a setting.
fn control(
    ui: &mut Ui,
    id: Id,
    mut area: Rect,
    entry: &Entry,
    value: &Value,
    state: &State,
    row: &Response,
) -> Option<Value> {
    let look = ui.look;
    match entry.kind {
        Kind::Toggle => {
            let on = value.as_bool().unwrap_or(false);
            let switched = ui.switch(id, area, on);
            // A click anywhere in the row counts too.
            switched.or(row.clicked.then_some(!on)).map(Value::Bool)
        }
        Kind::Number { min, max, step, .. } => {
            let number = value.as_f64().unwrap_or(min);
            let style = look.dim(11.0).digits().align(Align::Right);
            let shown = state.region().plain(&entry.show(value));
            ui.text(area.cut_right(NUMBER * look.room), &shown, &style);
            area.cut_right(6.0);
            // No limit comes after the highest one. Next to the lowest, a slip would throw
            // nearly everything away.
            let endless = entry.kind.is_limit();
            let (min, max) = if endless {
                (step, max + step)
            } else {
                (min, max)
            };
            let number = if endless && number == 0.0 {
                max
            } else {
                number
            };
            let range = min as f32..=max as f32;
            let picked = ui.slider(id, area, number as f32, range, step as f32)?;
            let picked = if endless && f64::from(picked) >= max {
                0.0
            } else {
                picked
            };
            Some(if step >= 1.0 {
                json!(f64::from(picked).round() as i64)
            } else {
                json!(f64::from(picked))
            })
        }
        Kind::Choice(options) => {
            let labels: Vec<&str> = options.iter().map(|(_, label)| *label).collect();
            let is_chosen = |(stored, _): &(&str, &str)| Some(*stored) == value.as_str();
            let chosen = options.iter().position(is_chosen).unwrap_or(0);
            let picked = choice(ui, id, area, &labels, chosen);
            picked.map(|index| json!(options[index].0))
        }
        Kind::Screen => {
            let (options, names) = screens(value, state);
            let at = options
                .iter()
                .position(|option| Some(*option) == value.as_str());
            let picked = choice(ui, id, area, &names, at.unwrap_or(0))?;
            // A screen may have gone while the menu was open.
            Some(json!(options.get(picked)?))
        }
        Kind::Shortcut => {
            let keys = value.as_str().unwrap_or_default();
            let taken = state.taken_keys.iter().any(|taken| taken == keys);
            ui.shortcut(id, area.centered(area.w, 25.0), keys, taken)
                .map(Value::String)
        }
        Kind::Color => color::control(ui, id, area, entry, value),
        Kind::Order(_) => None,
        Kind::Font => typeface(ui, id, area, value),
        Kind::Text(hint) | Kind::List(hint) => {
            written(ui, id, area.centered(area.w, 25.0), entry, value, hint)
        }
    }
}

/// The screens to choose from, as they are stored and with their names.
fn screens<'a>(value: &'a Value, state: &'a State) -> (Vec<&'a str>, Vec<&'a str>) {
    let stored = value.as_str().unwrap_or_default();
    let mut options = vec!["", WORKED_ON];
    options.extend(state.screens.iter().map(String::as_str));
    // It stays chosen while it is not connected.
    if !options.contains(&stored) {
        options.push(stored);
    }
    let mut names = options.clone();
    names[..2].copy_from_slice(&["Automatic", WORKED_ON_NAME]);
    (options, names)
}

/// Whether a few options fit side by side, and how wide they are then, or as a menu.
fn choice_width(ui: &mut Ui, labels: &[&str]) -> (bool, f32) {
    let style = ui.look.text(12.0);
    let widths = labels
        .iter()
        .map(|label| ui.canvas.measure(label, &style, f32::MAX).w.ceil());
    let widest = widths.fold(0.0, f32::max);
    let together = (widest + 14.0) * labels.len() as f32;
    if labels.len() <= 3 && together <= CONTROL {
        (true, together)
    } else {
        (false, widest + 40.0)
    }
}

/// One of a few options: side by side where that fits, and as a menu otherwise.
fn choice(ui: &mut Ui, id: Id, area: Rect, labels: &[&str], chosen: usize) -> Option<usize> {
    if choice_width(ui, labels).0 {
        ui.segments(id, area.centered(area.w, 24.0), labels, chosen)
    } else {
        ui.menu(id, area.centered(area.w, 25.0), labels, chosen)
    }
}

fn typeface_name(value: &Value) -> &str {
    let stored = value.as_str().filter(|name| !name.is_empty());
    stored.unwrap_or("Inter")
}

/// A menu with all typefaces of the computer.
fn typeface(ui: &mut Ui, id: Id, area: Rect, value: &Value) -> Option<Value> {
    // It takes a moment to find them, so this begins before anyone clicks.
    ui.canvas.fonts().load_installed();
    let shown = typeface_name(value);
    let place = area.centered(area.w, 25.0);
    let names = |ui: &mut Ui| {
        let mut names = ui.canvas.fonts().families();
        names.insert(0, "Inter".into());
        names
    };
    if ui.choice(id, place, shown).clicked {
        let names = names(ui);
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        let chosen = labels.iter().position(|name| *name == shown);
        ui.open_menu(id, place, &labels, chosen).line_after(1);
    }
    let picked = ui.picked(id)?;
    let name = names(ui).into_iter().nth(picked)?;
    Some(Value::String(if picked == 0 {
        String::new()
    } else {
        name
    }))
}

/// A field for a setting that is typed. It takes on whatever makes sense in it.
fn written(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    entry: &Entry,
    value: &Value,
    hint: &str,
) -> Option<Value> {
    let read = |text: &str| {
        let code = text.trim().trim_start_matches('#');
        Some(Meaning {
            text: as_typed(&entry.parse(text)?),
            // A colour of three digits has six in most cases, once it is complete.
            early: entry.kind == Kind::Color && code.len() < 4,
        })
    };
    let field = Field {
        hint,
        ..Field::default()
    };
    let text = ui.draft(id, area, &as_typed(value), field, read)?;
    entry.parse(&text)
}

/// The value of a setting as people type it.
fn as_typed(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let names: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
            names.join(", ")
        }
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

/// One of the options that can be turned on and put in an order.
struct Chip {
    stored: &'static str,
    label: &'static str,
    on: bool,
    /// Where it is, counted from the first one.
    place: Rect,
}

/// The options that are on, in their order, and then the others.
fn chips(
    ui: &mut Ui,
    options: &'static [(&'static str, &'static str)],
    value: &Value,
    width: f32,
) -> Vec<Chip> {
    let chosen: Vec<&str> = value
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let of = |name: &str| options.iter().find(|(stored, _)| *stored == name);
    let on = chosen.iter().filter_map(|name| of(name));
    let off = options
        .iter()
        .filter(|(stored, _)| !chosen.contains(stored));
    let mut at = Point::default();
    let mut chips = Vec::new();
    for (index, (stored, label)) in on.chain(off).enumerate() {
        let style = ui.look.text(11.5);
        let length = ui.canvas.measure(label, &style, 200.0).w.ceil() + 20.0;
        if at.x > 0.0 && at.x + length > width {
            at = Point::new(0.0, at.y + CHIPS);
        }
        chips.push(Chip {
            stored,
            label,
            on: index < chosen.len(),
            place: Rect::new(at.x, at.y, length, CHIPS - 5.0),
        });
        at.x += length + 5.0;
    }
    chips
}

/// Options that can be turned on and put in an order: a click turns one on or
/// off, and those that are on can be pulled to another place.
fn order(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    options: &'static [(&'static str, &'static str)],
    value: &Value,
    panel: &mut Panel,
) -> Option<Value> {
    let look = ui.look;
    let all = chips(ui, options, value, area.w);
    let chosen: Vec<&str> = all
        .iter()
        .filter(|chip| chip.on)
        .map(|chip| chip.stored)
        .collect();
    let mut result = None;
    // In another order, they took up to twice as many lines.
    let way = Rect {
        h: 2.0 * area.h,
        ..area
    };
    let entered = ui.enter(id.part("chips"), spoken::Kind::Group, "", area);
    for (index, chip) in all.iter().enumerate() {
        let id = id.part(chip.stored);
        // The others make room without jumping.
        let x = ui.ease_from(id.part("x"), chip.place.x, chip.place.x, 0.18, way);
        let y = ui.ease_from(id.part("y"), chip.place.y, chip.place.y, 0.18, way);
        let place = Rect::new(area.x + x, area.y + y, chip.place.w, chip.place.h);
        let mut response = ui.interact(id, place);
        ui.focusable(id, place, &mut response);
        ui.about(id, |part| {
            (part.kind, part.on) = (spoken::Kind::Box, Some(chip.on));
        });
        ui.point_with(&response, Pointer::Hand);
        let on = ui.ease_bool(id.part("on"), chip.on, place);
        let lit = ui.ease_bool(id.part("lit"), response.hovered, place);
        let off = look.fill.mix(look.fill_strong, lit);
        let color = off.mix(look.accent.faded(0.3 + 0.14 * lit), on);
        let text = TextStyle {
            color: look.dim.mix(look.text, on.max(lit)),
            ..look.text(11.5).align(Align::Center)
        };
        ui.exactly(|ui| ui.canvas.rounded(place, place.h / 2.0, color));
        ui.text(place, chip.label, &text);
        ui.focus_ring(&response, place, place.h / 2.0);

        if let Some(at) = response.drag.filter(|_| chip.on) {
            let at = Point::new(at.x - area.x, at.y - area.y);
            if let Some(to) = nearest(&all, chosen.len(), index, at) {
                let mut next = chosen.clone();
                let name = next.remove(index);
                next.insert(to, name);
                panel.local.dragging = true;
                result = Some(json!(next));
            }
        }
        if response.clicked && !std::mem::take(&mut panel.local.dragging) {
            let mut next = chosen.clone();
            if chip.on {
                next.remove(index);
            } else {
                next.push(chip.stored);
            }
            result = Some(json!(next));
        }
    }
    ui.leave(entered);
    result
}

/// Where a chip that is pulled to `at` belongs, if not where it is.
fn nearest(chips: &[Chip], on: usize, index: usize, at: Point) -> Option<usize> {
    let distance = |chip: &Chip| {
        let middle = chip.place.center();
        // Another line is further away than another place in the same one.
        (at.x - middle.x).abs() + 4.0 * (at.y - middle.y).abs()
    };
    let to = (0..on).min_by(|a, b| distance(&chips[*a]).total_cmp(&distance(&chips[*b])))?;
    // It has to be over the other one, or two wide ones would change places forever.
    let over = chips[to].place;
    let inside = at.x > over.x + over.w * 0.25 && at.x < over.right() - over.w * 0.25;
    (to != index && inside).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Modifiers, Screen, bench::Bench};
    use oriel_core::settings::{Accent, Settings};

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 290.0);
    /// The middle of the first row, at its right end.
    const FIRST: (f32, f32) = (500.0 - MARGIN - 18.0, ROW / 2.0);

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
        let mut bench = Bench::new(500, 290);
        panel.local.settings_search = "colour".into();
        bench.click(60.0, 34.0 + SECTION_ROW * 2.5, |ui| {
            draw(ui, AREA, &state, &mut panel)
        });
        assert_eq!(panel.local.section, 2);
        assert_eq!(panel.local.settings_search, "", "the section is shown");
    }

    #[test]
    fn whoever_is_led_to_a_setting_sees_where_it_is() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        panel.local.settings_search = "colour".into();
        // It is far below what the page begins with.
        show(&mut panel.local, "panel.announce_power");
        let accent = |bench: &Bench| {
            let lit = |pixel: &&u32| (*pixel & 0xff) > (*pixel >> 16 & 0xff) + 20;
            bench.target.pixels().iter().filter(lit).count()
        };
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(SECTIONS[panel.local.section].id, "panel");
        assert_eq!(panel.local.settings_search, "");
        bench.now += 0.5;
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        let before = accent(&bench);
        assert!(panel.local.sought.is_some());
        for _ in 0..3 {
            bench.now += 1.0;
            bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        }
        assert_eq!(panel.local.sought, None, "the light went out");
        assert!(accent(&bench) + 1000 < before);
    }

    #[test]
    fn every_place_has_a_name() {
        assert_eq!(name("").1, "Settings");
        assert_eq!(name("panel").1, "Panel");
        let (icon, title, section) = name("panel.width");
        assert_eq!((icon, title, section), (Icon::AppWindow, "Width", "Panel"));
    }

    #[test]
    fn a_screen_can_go_while_its_menu_is_open() {
        let (mut state, _) = fresh();
        state.screens = ["One", "Two", "Three"].map(String::from).to_vec();
        let entry = settings::entry("panel.screen").unwrap();
        let (id, mut bench) = (Id::new("screen"), Bench::new(500, 30));
        let mut pick = |state: &State| {
            bench.memory.picked = Some((Id::new(id), 4));
            bench.send(Event::Left, |ui| {
                let area = Rect::new(0.0, 0.0, 500.0, 30.0);
                let row = ui.interact(Id::new("row"), area);
                control(ui, id, area, entry, &json!(""), state, &row)
            })
        };
        assert_eq!(pick(&state), Some(json!("Three")));
        state.screens.pop();
        assert_eq!(pick(&state), None);
    }

    #[test]
    fn a_slip_next_to_no_limit_leaves_nearly_everything() {
        let (state, _) = fresh();
        let entry = settings::entry("clipboard.limit").unwrap();
        let click = |x: f32, limit: u32| {
            let mut bench = Bench::new(500, 30);
            let mut picked = None;
            bench.click(x, 15.0, |ui| {
                let area = Rect::new(500.0 - 172.0, 0.0, 172.0, 30.0);
                let (id, value) = (Id::new("limit"), json!(limit));
                let row = ui.interact(Id::new("row"), area);
                let set = control(ui, id, area, entry, &value, &state, &row);
                picked = set.and_then(|set| set.as_u64()).or(picked);
            });
            picked
        };
        // The slider is 118 wide, and the number takes 54 at its right.
        let (left, right) = (500.0 - 54.0 - 118.0, 500.0 - 54.0);
        assert_eq!(click(right - 1.0, 500), Some(0));
        assert!(click(right - 9.0, 0).is_some_and(|limit| limit > 9000));
        assert_eq!(click(left + 1.0, 0), Some(50));
    }

    #[test]
    fn the_first_section_says_which_version_this_is() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        let rows = SECTIONS[0].entries.iter();
        let rows = rows.filter(|entry| entry.works_here()).count() as f32;
        // It stays below the list, which can be scrolled.
        let high = about::height(&state);
        let list = (ROW * rows).min(AREA.h - 2.0 * HELP - 8.0 - high - 10.0);
        let middle = list + 10.0 + high / 2.0;
        // The button to end it is at the right end, and the one to complain beside it.
        for x in [40.0, 80.0] {
            bench.click(500.0 - x, middle, |ui| {
                draw(ui, AREA, &state, &mut panel);
            });
        }
        let place = "https://github.com/Leeevai/oriel";
        let complain = Action::OpenLink(format!("{place}/issues/new/choose"));
        assert_eq!(panel.actions, [Action::Quit, complain, Action::Close]);
    }

    #[test]
    fn a_newer_version_comes_with_a_way_to_get_it() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        panel.local.settings_search = "version".into();
        let top = |state: &State| TITLE + about::height(state);
        let area = |state: &State| {
            let entries = settings::search("version");
            let titles = entries.len() as f32 * TITLE;
            let rows = entries
                .iter()
                .map(|(_, entries)| entries.len())
                .sum::<usize>();
            titles + rows as f32 * (ROW) + entries.len() as f32 * 10.0 + top(state)
        };
        let row = |state: &State, above: f32| area(state) - 5.0 - 31.0 * (above + 0.5);
        let y = row(&state, 0.0);
        bench.click(500.0 - 140.0, y, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::LookForUpdates]);
        panel.actions.clear();

        state.versions.newer = Some("999.0.0".into());
        state.versions.command = Some("command");
        let y = [row(&state, 1.0), row(&state, 0.0)];
        for y in y {
            bench.click(500.0 - 34.0, y, |ui| draw(ui, AREA, &state, &mut panel));
        }
        let news = "https://github.com/Leeevai/oriel/releases/tag/v999.0.0";
        let copy = Action::Copy("command".into());
        assert_eq!(
            panel.actions,
            [Action::OpenLink(news.into()), Action::Close, copy]
        );
    }

    #[test]
    fn whoever_wants_to_quit_finds_out_how() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        panel.local.settings_search = "Quit".into();
        let middle = TITLE + about::height(&state) / 2.0;
        bench.click(500.0 - 40.0, middle, |ui| {
            draw(ui, AREA, &state, &mut panel);
        });
        assert_eq!(panel.actions, [Action::Quit]);
        assert!(!about::is_meant("") && !about::is_meant("width"));
    }

    #[test]
    fn sections_are_icons_where_there_is_little_room() {
        let (mut state, mut panel) = fresh();
        state.settings.panel.width = 400.0;
        let mut bench = Bench::new(400, 290);
        let area = Rect { w: 364.0, ..AREA };
        // The search is above the settings then, and the icons begin at the top.
        bench.click(16.0, SECTION_ROW * 2.5, |ui| {
            draw(ui, area, &state, &mut panel)
        });
        assert_eq!(panel.local.section, 2);
    }

    #[test]
    fn the_page_keeps_its_order_while_the_panel_opens() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(400, 290);
        // The panel is not as wide yet as it will be.
        let area = Rect { w: 300.0, ..AREA };
        bench.click(60.0, 34.0 + SECTION_ROW * 2.5, |ui| {
            draw(ui, area, &state, &mut panel)
        });
        assert_eq!(panel.local.section, 2);
    }

    #[test]
    fn the_keyboard_has_the_setting_explained_that_it_is_on() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        // The search, every section, and then the second setting.
        for _ in 0..1 + SECTIONS.len() + 2 {
            let (key, held) = (Key::Tab, Modifiers::default());
            let mut event = Event::Key { key, held };
            loop {
                bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
                if !std::mem::take(&mut bench.memory.again) {
                    break;
                }
                event = Event::FilesLeft;
            }
        }
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        let second = SECTIONS[0].entries[1].key;
        assert_eq!(
            (panel.local.pointed, panel.local.keyed),
            (None, Some(second))
        );
    }

    #[test]
    fn a_switch_sets_the_setting_wherever_its_row_is_clicked() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        let entry = &SECTIONS[0].entries[0];
        assert!(matches!(entry.kind, Kind::Toggle));
        let was = state.settings.get(entry.key).unwrap().as_bool().unwrap();
        for x in [FIRST.0, SIDE + 60.0] {
            bench.click(x, FIRST.1, |ui| draw(ui, AREA, &state, &mut panel));
            let actions = std::mem::take(&mut panel.actions);
            assert_eq!(actions, [Action::Set(entry.key, Value::Bool(!was))]);
        }
        assert_eq!(panel.local.pointed, Some(entry.key));
    }

    #[test]
    fn what_was_changed_can_be_set_back() {
        let (mut state, mut panel) = fresh();
        let entry = &SECTIONS[0].entries[0];
        let default = entry.default();
        let mut bench = Bench::new(500, 290);
        // It is left of the switch, and only there when there is something to undo.
        let x = 500.0 - MARGIN - 40.0 - 13.0;
        bench.click(x, FIRST.1, |ui| draw(ui, AREA, &state, &mut panel));
        let changed = !default.as_bool().unwrap();
        let actions = std::mem::take(&mut panel.actions);
        assert_eq!(actions, [Action::Set(entry.key, json!(changed))]);
        assert!(state.settings.set(entry.key, &json!(changed)));
        bench.click(x, FIRST.1, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::Set(entry.key, default)]);
    }

    #[test]
    fn typing_finds_settings_in_all_sections() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        let mut send = |event, panel: &mut Panel| {
            bench.send(event, |ui| draw(ui, AREA, &state, panel));
        };
        let held = Modifiers {
            command: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Modifiers::default()
        };
        let key = Key::Character('f');
        send(Event::Key { key, held }, &mut panel);
        send(Event::Typed("cpu colour".into()), &mut panel);
        assert_eq!(panel.local.settings_search, "cpu colour");
        // The one that is left is below the name of its section.
        let place = Point::new(SIDE + 60.0, TITLE + ROW / 2.0);
        send(Event::Moved(place), &mut panel);
        assert_eq!(panel.local.pointed, Some("stats.cpu_color"));
        let (key, held) = (Key::Escape, Modifiers::default());
        send(Event::Key { key, held }, &mut panel);
        assert_eq!(panel.local.settings_search, "");
    }

    #[test]
    fn typing_without_the_cursor_begins_with_other_words() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 290);
        panel.local.settings_search = "folder".into();
        for letter in ["a", "c", "c"] {
            let event = Event::Typed(letter.into());
            bench.send(event, |ui| draw(ui, AREA, &state, &mut panel));
        }
        assert_eq!(panel.local.settings_search, "acc");
    }

    #[test]
    fn every_section_fits_in_a_narrow_panel() {
        let (mut state, mut panel) = fresh();
        for width in [244.0, 360.0, 500.0, 900.0] {
            state.settings.panel.width = width + 36.0;
            let area = Rect { w: width, ..AREA };
            let mut bench = Bench::new(900, 290);
            for section in 0..SECTIONS.len() {
                panel.local.section = section;
                bench.paint(|ui| draw(ui, area, &state, &mut panel));
                bench.now += 1.0;
                bench.paint(|ui| draw(ui, area, &state, &mut panel));
                // Nothing may be drawn beside the page. Only its scrollbar is on the edge.
                let beside = (width as usize + 3).min(900)..900;
                let clean = |y| bench.target.row(y)[beside.clone()].iter().all(|p| *p == 0);
                assert!((0..290).all(clean), "section {section} at {width}");
            }
        }
    }

    #[test]
    fn nothing_changes_its_order_while_the_panel_grows() {
        let (state, mut panel) = fresh();
        let values = state.settings.values();
        let mut bench = Bench::new(500, 290);
        for section in 0..SECTIONS.len() {
            panel.local.section = section;
            bench.paint(|ui| {
                let mut rows = |width: f32| {
                    let area = Rect { w: width, ..AREA };
                    let frame = Frame::new(area, ui.look.room, &panel, &state);
                    let list = List::new(&state, &panel.local, &frame);
                    let (parts, height) = list.parts(ui, &values, &state, frame.list.w);
                    let rows = parts.iter().map(|(place, _)| (place.y, place.h));
                    (rows.collect::<Vec<_>>(), height)
                };
                let there = rows(panel.page_width(&state));
                assert_eq!(rows(250.0), there, "section {section}");
            });
        }
    }

    #[test]
    fn everything_that_changes_a_setting_has_room() {
        let (mut state, _) = fresh();
        state.screens = vec!["A large screen with a long name".into()];
        let mut bench = Bench::new(500, 40);
        let values = state.settings.values();
        // The narrowest panel and the one from the beginning.
        for (width, narrow) in [(200.0, true), (358.0, false)] {
            let mut sliders = Vec::new();
            for entry in SECTIONS.iter().flat_map(|section| section.entries) {
                let value = values.get(entry.key).unwrap_or(&Value::Null);
                let is_order = matches!(entry.kind, Kind::Order(_));
                bench.paint(|ui| {
                    let fit = Fit::new(ui, entry, value, &state, width);
                    let inside = width - 2.0 * MARGIN;
                    let key = entry.key;
                    if fit.below {
                        assert!(is_order || narrow, "{key} needs two lines");
                        assert!(fit.name.w <= inside - BACK, "{key}");
                    } else {
                        assert!(fit.name.w + BACK + fit.control <= inside, "{key}");
                        if matches!(entry.kind, Kind::Number { .. }) {
                            assert!(fit.control >= SLIDER.1 + NUMBER, "{key}");
                            sliders.push(fit.control);
                        }
                    }
                    let style = ui.look.text(12.5).lines(0);
                    let whole = ui.canvas.measure(entry.name(), &style, fit.name.w);
                    assert!(whole.h <= fit.line, "{key} is cut off");
                });
            }
            sliders.dedup();
            // On the narrowest, all of them may be below their names.
            assert!(sliders.len() <= 1, "all are as long: {sliders:?}");
        }
    }

    #[test]
    fn a_slider_below_its_name_can_be_used() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(200, 80);
        let entry = settings::entry("appearance.shadow").unwrap();
        let values = state.settings.values();
        let mut click = |x: f32, y: f32| {
            bench.click(x, y, |ui| {
                let height = row_height(ui, entry, &values, &state, 200.0);
                assert!(height > ROW);
                let row = Rect::new(0.0, 0.0, 200.0, height);
                draw_entry(ui, row, row.w, entry, &values, &state, &mut panel);
            });
            std::mem::take(&mut panel.actions)
        };
        // Where it was beside the name, there is nothing any more.
        assert_eq!(click(120.0, ROW / 2.0), []);
        let set = click(MARGIN + 1.0, ROW + 12.0);
        assert_eq!(set.first(), Some(&Action::Set(entry.key, json!(0))));
    }

    #[test]
    fn typefaces_are_picked_from_those_that_are_installed() {
        let (width, height) = (300.0, 400.0);
        let mut bench = Bench::new(300, 400);
        let first = bench.find_fonts().into_iter().next();
        let page = |ui: &mut Ui| {
            let line = Rect::new(0.0, 0.0, width, ROW);
            let picked = typeface(ui, Id::new("font"), line, &json!(""));
            ui.overlays(Rect::new(0.0, 0.0, width, height));
            picked
        };
        bench.click(width - 20.0, ROW / 2.0, page);
        for key in [Key::Down, Key::Enter] {
            let held = Modifiers::default();
            assert_eq!(bench.send(Event::Key { key, held }, page), None);
        }
        // Inter comes first, whatever its name is. It is what an empty text means.
        let picked = bench.send(Event::Left, page);
        assert_eq!(picked, Some(json!(first.unwrap_or_default())));
    }

    /// The row of one setting, with somebody who types into it.
    struct Row {
        bench: Bench,
        state: State,
        panel: Panel,
        entry: &'static Entry,
    }

    impl Row {
        /// Puts the cursor into the field.
        fn new(key: &str) -> Self {
            let (state, panel) = fresh();
            let mut row = Self {
                bench: Bench::new(500, 90),
                state,
                panel,
                entry: settings::entry(key).unwrap(),
            };
            // Behind the end of any text.
            row.click(450.0, ROW / 2.0);
            row
        }

        fn click(&mut self, x: f32, y: f32) {
            let (button, held) = (Button::Primary, Modifiers::default());
            self.send(Event::Moved(Point::new(x, y)));
            self.send(Event::Pressed {
                button,
                clicks: 1,
                held,
            });
            self.send(Event::Released(button));
        }

        /// Does what the program does after an event: it stores what was changed, looks at
        /// everything again and paints it.
        fn send(&mut self, event: Event) {
            let Self {
                bench,
                state,
                panel,
                entry,
            } = self;
            // Something else can be typed into below.
            let below = Rect::new(0.0, 50.0, 500.0, 30.0);
            let mut page = |ui: &mut Ui, state: &State| {
                let row = Rect::new(0.0, 0.0, 500.0, ROW);
                draw_entry(
                    ui,
                    row,
                    row.w,
                    entry,
                    &state.settings.values(),
                    state,
                    panel,
                );
                ui.field("below", below, "", Field::default());
            };
            bench.send(event, |ui| page(ui, state));
            bench.settle(|ui| page(ui, state));
            bench.paint(|ui| page(ui, state));
            for action in std::mem::take(&mut panel.actions) {
                let Action::Set(key, value) = action else {
                    panic!("{action:?}");
                };
                assert!(state.settings.set(key, &value), "{key}: {value}");
            }
        }

        fn key(&mut self, key: Key) {
            let held = Modifiers::default();
            self.send(Event::Key { key, held });
        }

        /// Types letter by letter, where `<` is the Backspace key.
        fn types(&mut self, text: &str) {
            for letter in text.chars() {
                match letter {
                    '<' => self.key(Key::Backspace),
                    letter => self.send(Event::Typed(letter.into())),
                }
            }
        }

        fn select_all(&mut self) {
            let held = Modifiers {
                command: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                ..Modifiers::default()
            };
            let key = Key::Character('a');
            self.send(Event::Key { key, held });
        }

        fn value(&self) -> Value {
            self.state.settings.get(self.entry.key).unwrap()
        }

        fn is_unclear(&mut self) -> bool {
            let id = setting(self.entry);
            self.bench.paint(|ui| ui.is_unclear(id))
        }
    }

    #[test]
    fn a_colour_can_be_typed_letter_by_letter() {
        let mut row = Row::new("appearance.accent");
        assert_eq!(row.value(), "#7c9cff");
        row.types("<");
        assert!(row.is_unclear());
        assert_eq!(row.value(), "#7c9cff", "the last one stays");
        row.types("0");
        assert_eq!((row.value(), row.is_unclear()), (json!("#7c9cf0"), false));
        row.types("<<<<<<<#30d158");
        assert_eq!(row.value(), "#30d158");
        for (text, color) in [
            ("orange", "#ff9f0a"),
            ("rgb(255, 170, 0)", "#ffaa00"),
            ("FA1", "#ffaa11"),
        ] {
            row.select_all();
            row.types(text);
            assert_eq!(row.value(), color, "{text}");
        }
        row.select_all();
        row.send(Event::Pasted(" #123456\n".into()));
        assert_eq!(row.value(), "#123456");
    }

    #[test]
    fn whoever_stops_halfway_keeps_the_last_colour() {
        let leave: [fn(&mut Row); 3] = [
            |row| row.key(Key::Escape),
            |row| row.key(Key::Tab),
            |row| row.click(100.0, 65.0),
        ];
        for leave in leave {
            let mut row = Row::new("appearance.accent");
            row.types("<<");
            assert_eq!(row.value(), "#7c9cff");
            // On the way, there are three digits, which is a colour, too.
            row.types("<");
            assert_eq!(row.value(), "#77cc99", "it may be meant");
            row.types("<");
            assert_eq!(row.value(), "#7c9cff", "it was not");
            leave(&mut row);
            assert!(!row.is_unclear());
            // The next letter comes after what is stored.
            row.click(450.0, ROW / 2.0);
            row.types("<e");
            assert_eq!(row.value(), "#7c9cfe");
        }
    }

    #[test]
    fn a_colour_that_is_set_elsewhere_takes_the_place_of_what_is_typed() {
        let mut row = Row::new("appearance.accent");
        row.types("<<");
        assert!(row.state.settings.set(row.entry.key, &json!("#112233")));
        row.send(Event::Left);
        assert!(!row.is_unclear());
        row.key(Key::End);
        row.types("<4");
        assert_eq!(row.value(), "#112234");
        // Also if it is the one from before.
        row.send(Event::Left);
        assert!(row.state.settings.set(row.entry.key, &json!("#112233")));
        row.types("<5");
        assert_eq!(row.value(), "#112235");
    }

    #[test]
    fn whoever_chooses_an_accent_gets_it() {
        let mut row = Row::new("appearance.accent");
        let from = |row: &Row| row.state.settings.appearance.accent_from;
        assert_eq!(from(&row), Accent::Artwork);
        row.types("<0");
        assert_eq!(
            (row.value(), from(&row)),
            (json!("#7c9cf0"), Accent::Custom)
        );
        // Setting it back says nothing about where the accent should come from.
        row.state.settings.appearance.accent_from = Accent::Artwork;
        row.click(500.0 - MARGIN - 112.0 - 13.0, ROW / 2.0);
        assert_eq!(
            (row.value(), from(&row)),
            (json!("#7c9cff"), Accent::Artwork)
        );
    }

    #[test]
    fn a_short_colour_is_written_out_after_the_enter_key() {
        let mut row = Row::new("appearance.accent");
        row.select_all();
        row.types("fa");
        row.key(Key::Enter);
        assert!(row.is_unclear(), "it can still be finished");
        row.types("0");
        row.key(Key::Enter);
        row.types("<1");
        assert_eq!(row.value(), "#ffaa01");
    }

    #[test]
    fn a_second_name_and_a_space_can_be_typed() {
        let mut row = Row::new("player.ignore_apps");
        row.types("Safari, Music Box,");
        assert_eq!(row.value(), json!(["Safari", "Music Box"]));
        row.types("<<<<Cards, X");
        assert_eq!(row.value(), json!(["Safari", "Music Cards", "X"]));
        let mut row = Row::new("notes.folder");
        row.types("~/My Notes ");
        assert_eq!(row.value(), "~/My Notes");
        row.types("2");
        assert_eq!(row.value(), "~/My Notes 2");
        row.select_all();
        row.types("<");
        assert_eq!(row.value(), "");
    }

    const OPTIONS: &[(&str, &str)] = &[("a", "Ape"), ("b", "Bee"), ("c", "Cat")];

    #[test]
    fn chips_take_an_option_out_and_put_it_back_at_the_end() {
        let (_, mut panel) = fresh();
        let mut bench = Bench::new(500, 40);
        let area = Rect::new(0.0, 0.0, 500.0, 24.0);
        let id = Id::new("order");
        let mut click = |x: f32, value: Value| {
            bench.click(x, 12.0, |ui| {
                order(ui, id, area, OPTIONS, &value, &mut panel)
            })
        };
        assert_eq!(click(14.0, json!(["a", "b", "c"])), Some(json!(["b", "c"])));
        // Now it is behind the others.
        let back = click(110.0, json!(["b", "c"]));
        assert_eq!(back, Some(json!(["b", "c", "a"])));
        // The same with the keyboard.
        let mut press = |event| {
            let value = json!(["b", "c"]);
            bench.send(event, |ui| order(ui, id, area, OPTIONS, &value, &mut panel))
        };
        let (key, held) = (Key::Tab, Modifiers::default());
        for _ in 0..3 {
            assert_eq!(press(Event::Key { key, held }), None);
        }
        let back = press(Event::Typed(" ".into()));
        assert_eq!(back, Some(json!(["b", "c", "a"])));
    }

    #[test]
    fn chips_leave_nothing_behind_on_a_line_that_is_gone() {
        const OPTIONS: &[(&str, &str)] = &[("a", "Ape"), ("b", "Bee"), ("l", "Something longer")];
        let (_, mut panel) = fresh();
        let mut bench = Bench::new(130, 90);
        let mut paint = |value: Value, lines: f32| {
            let area = Rect::new(0.0, 0.0, 130.0, lines * CHIPS);
            bench.now += 1.0;
            bench.paint(|ui| {
                let last = chips(ui, OPTIONS, &value, area.w).pop().unwrap();
                assert_eq!(last.place.y, (lines - 1.0) * CHIPS);
                order(ui, Id::new("order"), area, OPTIONS, &value, &mut panel);
            });
        };
        paint(json!(["a", "l", "b"]), 3.0);
        paint(json!(["l", "a", "b"]), 2.0);
        // It is still there in the first picture.
        let third = Rect::new(0.0, 2.0 * CHIPS, 130.0, CHIPS - 5.0);
        let wakes = &bench.memory.wakes;
        assert!(wakes.iter().any(|(_, area)| area.encloses(third)));
    }

    #[test]
    fn a_chip_can_be_pulled_to_another_place() {
        let (_, mut panel) = fresh();
        let mut bench = Bench::new(500, 40);
        let area = Rect::new(0.0, 0.0, 500.0, 24.0);
        let id = Id::new("order");
        let mut value = json!(["a", "b", "c"]);
        let mut send = |event| {
            let page = |ui: &mut Ui| order(ui, id, area, OPTIONS, &value, &mut panel);
            let changed = bench.send(event, page);
            if let Some(changed) = &changed {
                value = changed.clone();
            }
            changed
        };
        send(Event::Moved(Point::new(14.0, 12.0)));
        send(Event::Pressed {
            button: Button::Primary,
            clicks: 1,
            held: Modifiers::default(),
        });
        let moved = send(Event::Moved(Point::new(66.0, 12.0)));
        assert_eq!(moved, Some(json!(["b", "a", "c"])));
        // It is not a click, although the pointer is still on the chip.
        assert_eq!(send(Event::Released(Button::Primary)), None);
    }

    #[test]
    fn many_options_need_more_than_one_line() {
        let (state, _) = fresh();
        let mut bench = Bench::new(500, 40);
        let entry = settings::entry("stats.page").unwrap();
        let values = state.settings.values();
        let mut heights = Vec::new();
        bench.paint(|ui| {
            heights = [2000.0, 340.0, 200.0]
                .map(|width| row_height(ui, entry, &values, &state, width))
                .to_vec();
        });
        assert!(
            heights[0] < heights[1] && heights[1] < heights[2],
            "{heights:?}"
        );
    }
}
