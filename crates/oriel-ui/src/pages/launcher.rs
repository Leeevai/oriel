//! Finding and opening applications, links and everything else by typing.

use super::{Local, files, nothing, settings as setting};
use crate::{Action, Event, Id, Key, State, Ui, View, panel::Panel, widgets::Field};
use oriel_core::{
    kind::link_parts,
    launcher::{App, Choice, Hit},
    region::Region,
    settings::{self, Page},
};
use oriel_draw::{Align, Icon, Rect, Size, TextStyle};
use std::{rc::Rc, sync::Arc};

const HEIGHT: f32 = 236.0;
/// Height of the field, with the space below it.
const TOP: f32 = 40.0;
pub(crate) const FIELD: &str = "launcher";
/// Height of something that was found.
const ROW: f32 = 36.0;
/// The least width at which the words beside a name still say something.
const LEAST_NOTE: f32 = 48.0;
/// How small a long result can get, as a share of its usual size.
const SMALLEST: f32 = 0.6;
/// Height of the words above some icons.
const CAPTION: f32 = 21.0;

/// What was found the last time, and for what.
#[derive(Default)]
pub(crate) struct Found {
    key: Option<(String, Arc<[App]>, settings::Launcher, Region)>,
    hits: Rc<[Hit]>,
}

/// Height of the page. It gets lower when only a few things were found.
pub(crate) fn height(local: &Local) -> f32 {
    if local.launcher_text.trim().is_empty() {
        return HEIGHT;
    }
    let rows = local.launcher_found.hits.len().max(2) as f32;
    (TOP + rows * ROW).min(HEIGHT)
}

/// The applications whose icons are seen before somebody scrolls, and some more, by their
/// paths.
pub(crate) fn first(area: Rect, state: &State) -> Vec<String> {
    let grid = Grid::new(area, state);
    let rows = (area.h / grid.cell.h) as usize + 2;
    let cells = grid.cells.iter().take(rows * grid.columns);
    cells.map(|&at| state.apps[at].path.clone()).collect()
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    start(ui, panel);
    let mut top = area.cut_top(TOP);
    top.cut_bottom(8.0);
    if panel.local.launcher_text.trim().is_empty() {
        Grid::new(area, state).press_keys(ui, area, state, panel);
    } else {
        let hits = find(state, panel);
        press_keys(ui, area, &hits, state, panel);
    }
    search(ui, top, panel);
    // The text may be another one now.
    if panel.local.launcher_text.trim().is_empty() {
        Grid::new(area, state).draw(ui, area, state, panel);
        return;
    }
    let hits = find(state, panel);
    if hits.is_empty() {
        let hint = "Try fewer letters.";
        nothing(ui, area, Icon::MagnifyingGlass, "Nothing found", hint);
        return;
    }
    let chosen = panel.local.launcher_at.unwrap_or(0).min(hits.len() - 1);
    ui.scroll("hits", area, hits.len() as f32 * ROW, |ui, full| {
        let at = chosen as f32;
        let at = ui.ease_from(Id::new("hits at"), at, at, 0.12, full);
        let light = Rect::new(full.x, full.y + at * ROW, full.w, ROW);
        let color = ui.look.fill_strong;
        ui.exactly(|ui| ui.canvas.rounded(light, 9.0, color));
        for (index, hit) in hits.iter().enumerate() {
            let row = Rect::new(full.x, full.y + index as f32 * ROW, full.w, ROW);
            if ui.sees(row) && draw_hit(ui, row, hit, index == chosen, state, panel) {
                // The other keys are for the one that Tab went to.
                panel.local.launcher_at = Some(index);
            }
        }
    });
}

/// Puts the cursor into the field if the page was opened to type something, or if
/// somebody types. The Escape key takes the text away before it closes the panel.
fn start(ui: &mut Ui, panel: &mut Panel) {
    let local = &mut panel.local;
    if std::mem::take(&mut local.starts_search) || ui.searches() {
        ui.edit(FIELD, &local.launcher_text);
        if let Some(editing) = &mut ui.memory.editing {
            // With a letter in it, someone has begun to type.
            editing.quiet = local.launcher_text.is_empty();
        }
    }
    let escape = matches!(
        ui.event,
        Some(Event::Key {
            key: Key::Escape,
            ..
        })
    );
    if escape && ui.is_editing(FIELD) {
        if local.launcher_text.is_empty() {
            ui.memory.editing = None;
        } else {
            local.launcher_text.clear();
            local.launcher_at = None;
            ui.event = None;
            ui.redraw_everything();
        }
    }
}

fn search(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let field = Field {
        hint: "Find, calculate, convert or search the web",
        icon: Some(Icon::MagnifyingGlass),
        size: 14.0,
        ..Field::default()
    };
    let edited = ui.field(FIELD, area, &panel.local.launcher_text, field);
    if let Some(text) = edited.text {
        panel.local.launcher_text = text;
        panel.local.launcher_at = None;
        ui.scroll_to("hits", area, 0.0, 0.0);
        ui.redraw_everything();
    }
}

fn choice(state: &State) -> Choice<'_> {
    Choice {
        apps: &state.apps,
        uses: &state.uses,
        settings: &state.settings.launcher,
        pages: &state.settings.panel.pages,
        now: state.unix,
        here: state.here(),
    }
}

/// Looks for what fits the text, unless nothing has changed since the last time.
fn find(state: &State, panel: &mut Panel) -> Rc<[Hit]> {
    let text = &panel.local.launcher_text;
    let settings = &state.settings.launcher;
    let found = &mut panel.local.launcher_found;
    let known = found
        .key
        .as_ref()
        .is_some_and(|(known, apps, with, region)| {
            let same = known == text && with == settings && *region == state.region();
            same && Arc::ptr_eq(apps, &state.apps)
        });
    if !known {
        let mut hits = choice(state).find(text);
        let views = View::all(state);
        hits.retain(|hit| match hit {
            Hit::Countdown(_) => state.settings.timers.enabled,
            Hit::Page(page) => *page != Page::Launcher && views.contains(&View::Page(*page)),
            Hit::Translate(_) => views.contains(&View::Page(Page::Translate)),
            _ => true,
        });
        found.hits = hits.into();
        let (text, apps, region) = (text.clone(), state.apps.clone(), state.region());
        found.key = Some((text, apps, settings.clone(), region));
    }
    found.hits.clone()
}

/// Goes through what was found, and opens it.
fn press_keys(ui: &mut Ui, area: Rect, hits: &[Hit], state: &State, panel: &mut Panel) {
    let Some(Event::Key { key, .. }) = ui.event else {
        return;
    };
    let Some(last) = hits.len().checked_sub(1) else {
        return;
    };
    if ui.asks_for_menu() {
        return;
    }
    let at = panel.local.launcher_at.unwrap_or(0).min(last);
    let next = match key {
        Key::Down if at == last => 0,
        Key::Down => at + 1,
        Key::Up if at == 0 => last,
        Key::Up => at - 1,
        Key::PageDown => last,
        Key::PageUp => 0,
        Key::Enter => {
            ui.event = None;
            open(ui, &hits[at], state, panel);
            return;
        }
        _ => return,
    };
    ui.event = None;
    panel.local.launcher_at = Some(next);
    ui.go_along(hit_id(&words(&hits[next], state)));
    let top = next as f32 * ROW;
    ui.scroll_to("hits", area, top, top + ROW);
    ui.redraw(area);
}

/// Does what someone chose.
fn open(ui: &mut Ui, hit: &Hit, state: &State, panel: &mut Panel) {
    match hit {
        Hit::App(index) => {
            let Some(app) = state.apps.get(*index) else {
                return;
            };
            panel.actions.push(Action::Launch(app.path.clone()));
        }
        Hit::Page(page) => panel.turn_to(ui, state, View::Page(*page)),
        Hit::Settings(place) => {
            setting::show(&mut panel.local, place);
            panel.turn_to(ui, state, View::Settings);
        }
        Hit::Theme(theme) => {
            let changes = theme.changes(&state.settings).into_iter();
            let actions = changes.map(|(key, value)| Action::Set(key, value));
            panel.actions.extend(actions);
            // It can be seen right here, and another one may suit better.
            return;
        }
        Hit::Hide => panel.actions.push(Action::Hide),
        Hit::Quit => panel.actions.push(Action::Quit),
        Hit::Result { plain, .. } | Hit::Converted { plain, .. } => {
            // It is announced as something that was copied, below the closed shape.
            panel.actions.push(Action::Close);
            panel.actions.push(Action::Copy(plain.clone()));
        }
        Hit::Countdown(wanted) => {
            let add = state.count_down(wanted.clone());
            panel.actions.push(Action::Timer(add));
            let timers = View::Page(Page::Timers);
            if View::all(state).contains(&timers) {
                panel.local.timers = super::timers::Mode::Countdowns;
                panel.turn_to(ui, state, timers);
            } else {
                panel.actions.push(Action::Close);
            }
        }
        Hit::Bookmark { link, .. } | Hit::Link(link) | Hit::Search { link, .. } => {
            panel.actions.push(Action::Close);
            panel.actions.push(Action::OpenLink(link.clone()));
        }
        Hit::Mail(address) => {
            panel.actions.push(Action::Close);
            let link = format!("mailto:{address}");
            panel.actions.push(Action::OpenLink(link));
        }
        Hit::Translate(text) => panel.actions.push(Action::ShowTranslation(text.clone())),
    }
    panel.local.launcher_text.clear();
    panel.local.launcher_at = None;
    ui.redraw_everything();
}

fn hit_id((icon, title, note, verb): &(Icon, String, String, &str)) -> Id {
    // The end of a countdown moves on with every minute.
    let note = if *icon == Icon::Timer { "" } else { note };
    Id::new(("hit", verb, title, note))
}

/// How something that was found is shown: its icon, what it is called, what it
/// is, and what happens to it.
fn words(hit: &Hit, state: &State) -> (Icon, String, String, &'static str) {
    match hit {
        Hit::App(index) => {
            let name = state.apps.get(*index).map(|app| app.name.clone());
            let name = name.unwrap_or_default();
            (Icon::AppWindow, name, String::new(), "Open")
        }
        Hit::Page(page) => {
            let view = View::Page(*page);
            (view.icon(), view.name().into(), "Page".into(), "Go there")
        }
        Hit::Settings(place) => {
            let (icon, title, note) = setting::name(place);
            (icon, title.into(), note.into(), "Go there")
        }
        Hit::Theme(theme) => {
            let is_on = theme.is_on(&state.settings.appearance);
            let note = if is_on { "Your theme now" } else { "Theme" };
            (Icon::Palette, theme.name.into(), note.into(), "Use")
        }
        Hit::Hide => {
            let note = "Until you open it again";
            (Icon::EyeSlash, "Hide Oriel".into(), note.into(), "Hide")
        }
        Hit::Quit => (Icon::Power, "Quit Oriel".into(), String::new(), "Quit"),
        Hit::Result { shown, note, .. } => {
            let note = (*note).into();
            (Icon::Calculator, shown.clone(), note, "Copy")
        }
        Hit::Converted { shown, .. } => {
            (Icon::ArrowsLeftRight, shown.clone(), String::new(), "Copy")
        }
        Hit::Countdown(wanted) => {
            let [length, until] = state.promise(wanted.end);
            let (title, note) = match wanted.name.as_str() {
                "" => (length, until),
                name => (name.into(), format!("{length}, {until}")),
            };
            (Icon::Timer, title, note, "Start")
        }
        Hit::Bookmark { name, link } => {
            let (host, _) = link_parts(link);
            let note = if host == name { "" } else { host };
            (Icon::BookmarkSimple, name.clone(), note.into(), "Open")
        }
        Hit::Link(link) => {
            let (host, path) = link_parts(link);
            (Icon::Globe, host.into(), path.into(), "Open")
        }
        Hit::Mail(address) => {
            let note = "Mail".into();
            (Icon::EnvelopeSimple, address.clone(), note, "Write")
        }
        Hit::Search { site, words, .. } => (
            Icon::MagnifyingGlass,
            words.clone(),
            format!("Search {site}"),
            "Open",
        ),
        Hit::Translate(words) => (
            Icon::Translate,
            words.clone(),
            "Translate".into(),
            "Translate",
        ),
    }
}

/// Draws something that was found. Returns whether the keyboard acts on it.
fn draw_hit(
    ui: &mut Ui,
    row: Rect,
    hit: &Hit,
    chosen: bool,
    state: &State,
    panel: &mut Panel,
) -> bool {
    let look = ui.look;
    let shown = words(hit, state);
    let id = hit_id(&shown);
    let (icon, title, note, verb) = shown;
    let mut response = ui.tile(id, row, 9.0);
    response.focused |= chosen && ui.memory.tabbed().is_none();
    ui.row(&response, chosen);
    if chosen {
        ui.leads(&response);
    }
    if response.clicked {
        open(ui, hit, state, panel);
    }
    if matches!(hit, Hit::Countdown(_)) {
        ui.redraw_at(ui.now() + state.next_minute(), row);
    }
    let app = match hit {
        Hit::App(index) => state.apps.get(*index),
        _ => None,
    };
    if let Some(app) = app {
        let done = ui.actions(id, row, &response, || things_to_do(app, state));
        panel.actions.extend(done);
    }
    let mut inside = row.inset_xy(7.0, 0.0);
    let mark = inside.cut_left(26.0).centered(26.0, 26.0);
    if let Some(app) = app {
        draw_icon(ui, id, mark, app, state, panel);
    } else {
        ui.canvas.rounded(mark, 7.0, look.fill);
        ui.canvas
            .icon(mark.centered(15.0, 15.0), icon, look.icons, look.text);
    }
    inside.cut_left(10.0);
    if chosen {
        let key = inside.cut_right(14.0).centered(13.0, 13.0);
        ui.canvas
            .icon(key, Icon::ArrowElbowDownLeft, look.icons, look.dim);
        inside.cut_right(5.0);
    }
    // Results are what someone looks for, so they are larger.
    let result = matches!(hit, Hit::Result { .. } | Hit::Converted { .. });
    let mut style = if result {
        look.bold(16.0).digits()
    } else {
        look.text(13.0)
    };
    let mut width = |text: &str, style: &TextStyle| {
        let style = style.lines(1);
        ui.canvas.measure(text, &style, f32::MAX).w + 1.0
    };
    let (dim, small) = (look.dim(11.5), look.dim(11.0).align(Align::Right));
    let (mut title_width, note_width) = (width(&title, &style), width(&note, &dim));
    let verb_width = width(verb, &small);
    let beside = if result {
        // A number without its end or its note would be another one.
        let share = (inside.w - 8.0 - note_width) / title_width;
        let share = share.clamp(SMALLEST, 1.0);
        style.size *= share;
        title_width *= share;
        note_width
    } else {
        note_width.min(LEAST_NOTE)
    };
    // The name is more important than what is beside it, and the verb is the least.
    let taken = title_width + 8.0 + beside;
    if (chosen || response.hovered) && taken + 8.0 + verb_width <= inside.w {
        let place = inside.cut_right(verb_width);
        ui.later(|ui| ui.text(place, verb, &small));
        inside.cut_right(8.0);
    }
    ui.text(inside.cut_left(title_width), &title, &style);
    inside.cut_left(8.0);
    if result || inside.w >= beside {
        ui.text(inside, &note, &dim);
    }
    response.focused
}

/// Draws the icon of an application, and asks for it if it is not known yet.
fn draw_icon(ui: &mut Ui, id: Id, area: Rect, app: &App, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let icon = state.icons.get(&app.path);
    if icon.is_none() {
        panel.actions.push(Action::Icon(app.path.clone()));
    }
    let picture = icon.and_then(Option::as_ref);
    let missing = ui.ease_bool(id.part("missing"), picture.is_none(), area);
    if missing > 0.0 {
        ui.faded(missing, |ui| {
            let body = area.inset(area.w * 0.08);
            ui.canvas.rounded(body, body.w * 0.24, look.fill_strong);
            let letter = app.name.chars().next().unwrap_or(' ').to_uppercase();
            let style = look.bold(area.w * 0.4).align(Align::Center);
            ui.silent(|ui| ui.text(area, &letter.to_string(), &style));
        });
    }
    if let Some(picture) = picture {
        ui.faded(1.0 - missing, |ui| ui.canvas.picture(area, 0.0, picture));
    }
}

/// What the second button offers for an application.
fn things_to_do(app: &App, state: &State) -> Vec<(Icon, &'static str, Action)> {
    let mut pinned = state.settings.launcher.pinned.clone();
    let before = pinned.len();
    pinned.retain(|name| !name.eq_ignore_ascii_case(&app.name));
    let (icon, label) = if pinned.len() < before {
        (Icon::PushPinSlash, "Unpin")
    } else {
        pinned.push(app.name.clone());
        (Icon::PushPin, "Pin")
    };
    let pin = Action::Set("launcher.pinned", pinned.into());
    vec![
        (
            Icon::ArrowSquareOut,
            "Open",
            Action::Launch(app.path.clone()),
        ),
        (icon, label, pin),
        (
            Icon::FolderOpen,
            files::REVEAL,
            Action::Reveal(app.path.clone()),
        ),
    ]
}

/// The icons of applications: those that are used often, and then all of them.
struct Grid {
    columns: usize,
    cell: Size,
    icon: f32,
    /// The applications in the order of their icons.
    cells: Vec<usize>,
    /// How many of them are those that are used often.
    often: usize,
}

impl Grid {
    fn new(area: Rect, state: &State) -> Self {
        let settings = &state.settings.launcher;
        let icon = settings.icons;
        let least = icon + if settings.names { 32.0 } else { 18.0 };
        let columns = ((area.w / least) as usize).max(1);
        let cell = Size {
            w: area.w / columns as f32,
            h: icon + if settings.names { 30.0 } else { 14.0 },
        };
        let mut cells = choice(state).often(columns);
        let often = cells.len();
        cells.extend(0..state.apps.len());
        Self {
            columns,
            cell,
            icon,
            cells,
            often,
        }
    }

    /// The height of the icons that are used often, with the words above.
    fn split(&self) -> f32 {
        if self.often == 0 {
            0.0
        } else {
            CAPTION * 2.0 + self.cell.h
        }
    }

    /// Where an icon is, from the top left of all.
    fn place(&self, index: usize) -> Rect {
        let (index, top) = match index.checked_sub(self.often) {
            Some(index) => (index, self.split()),
            None => (index, CAPTION),
        };
        let (row, column) = (index / self.columns, index % self.columns);
        let Size { w, h } = self.cell;
        Rect::new(column as f32 * w, top + row as f32 * h, w, h)
    }

    fn height(&self) -> f32 {
        self.cells
            .len()
            .checked_sub(1)
            .map_or(0.0, |last| self.place(last).bottom())
    }

    fn id(&self, index: usize, state: &State) -> Id {
        let app = &state.apps[self.cells[index]];
        Id::new(("app", index < self.often, &app.path))
    }

    /// The icon that an arrow key leads to. Nothing means back to the field.
    fn next(&self, from: Option<usize>, key: Key) -> Option<usize> {
        let count = self.cells.len();
        let Some(from) = from else {
            return (key == Key::Down && count > 0).then_some(0);
        };
        match key {
            Key::Left => Some(from.saturating_sub(1)),
            Key::Right => Some((from + 1).min(count - 1)),
            Key::Down if from < self.often => {
                // The first row of the others is below.
                Some((self.often + from).min(count - 1))
            }
            Key::Down if from + self.columns < count => Some(from + self.columns),
            Key::Down => {
                let last_row = (count - 1 - self.often) / self.columns;
                let row = (from - self.often) / self.columns;
                Some(if row < last_row { count - 1 } else { from })
            }
            Key::Up if from < self.often => None,
            Key::Up if from >= self.often + self.columns => Some(from - self.columns),
            Key::Up => {
                let column = from - self.often;
                (self.often > 0).then(|| column.min(self.often - 1))
            }
            _ => Some(from),
        }
    }

    fn press_keys(&self, ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
        let Some(Event::Key { key, .. }) = ui.event else {
            return;
        };
        if ui.asks_for_menu() {
            return;
        }
        let at = panel.local.launcher_at.filter(|at| *at < self.cells.len());
        match (key, at) {
            (Key::Enter, Some(at)) => {
                if let Some(app) = state.apps.get(self.cells[at]) {
                    panel.actions.push(Action::Launch(app.path.clone()));
                }
            }
            (Key::Left | Key::Right | Key::Up, None) => return,
            (Key::Left | Key::Right | Key::Up | Key::Down, at) => {
                let next = self.next(at, key);
                panel.local.launcher_at = next;
                match next {
                    Some(next) => ui.go_along(self.id(next, state)),
                    None => ui.go_back(FIELD, &panel.local.launcher_text),
                }
                let place = next.map_or(Rect::default(), |next| self.place(next));
                // The words above the first row come along.
                let top = if place.y <= CAPTION { 0.0 } else { place.y };
                ui.scroll_to("apps", area, top, place.bottom());
                ui.redraw(area);
            }
            _ => return,
        }
        ui.event = None;
    }

    fn draw(&self, ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
        let look = ui.look;
        ui.scroll("apps", area, self.height(), |ui, full| {
            let style = look.dim(11.0).weight(550);
            let parts = [
                (0, 0.0, "Often used"),
                (self.often, self.split() - CAPTION, "All applications"),
            ];
            self.draw_light(ui, full, panel.local.launcher_at);
            for (index, app) in self.cells.iter().enumerate() {
                let part = parts.iter().find(|(first, ..)| *first == index);
                if let Some((_, top, words)) = part.filter(|_| self.often > 0) {
                    let line = Rect::new(full.x + 6.0, full.y + top, full.w, CAPTION - 5.0);
                    ui.heading(line, words, &style);
                }
                let place = self.place(index).shifted(full.x, full.y);
                let app = &state.apps[*app];
                if ui.sees(place) && self.draw_app(ui, place, index, app, state, panel) {
                    // The other keys are for the one that Tab went to.
                    panel.local.launcher_at = Some(index);
                }
            }
        });
    }

    /// The light behind the icon that the arrow keys went to. It glides there.
    fn draw_light(&self, ui: &mut Ui, full: Rect, at: Option<usize>) {
        let id = Id::new("app light");
        let at = at.filter(|at| *at < self.cells.len());
        let lit = ui.ease_bool(id, at.is_some(), full);
        let Some(at) = at else {
            return;
        };
        let place = self.place(at);
        let x = ui.ease_from(id.part("x"), place.x, place.x, 0.12, full);
        let y = ui.ease_from(id.part("y"), place.y, place.y, 0.12, full);
        let light = Rect { x, y, ..place }.shifted(full.x, full.y);
        let color = ui.look.fill_strong.faded(lit);
        ui.exactly(|ui| ui.canvas.rounded(light.inset(1.0), 13.0, color));
    }

    /// Draws an icon. Returns whether the keyboard acts on it.
    fn draw_app(
        &self,
        ui: &mut Ui,
        place: Rect,
        index: usize,
        app: &App,
        state: &State,
        panel: &mut Panel,
    ) -> bool {
        let look = ui.look;
        let id = self.id(index, state);
        let body = place.inset(1.0);
        let mut response = ui.tile(id, body, 13.0);
        if response.clicked {
            panel.actions.push(Action::Launch(app.path.clone()));
        }
        let chosen = panel.local.launcher_at == Some(index);
        response.focused |= chosen && ui.memory.tabbed().is_none();
        if chosen {
            ui.leads(&response);
        }
        let done = ui.actions(id, body, &response, || things_to_do(app, state));
        panel.actions.extend(done);
        let give = ui.pressed(id, &response, body);
        let mut inside = body.inset_xy(3.0, 6.0);
        let names = state.settings.launcher.names;
        let name = names.then(|| inside.cut_bottom(14.0));
        let side = self.icon * (1.0 - 0.08 * give);
        let icon = inside.cut_top(self.icon).centered(side, side);
        draw_icon(ui, id, icon, app, state, panel);
        if let Some(line) = name {
            let style = look.text(10.5).align(Align::Center);
            ui.text(line, &app.name, &style);
        } else {
            ui.tip(&response, place, &app.name);
        }
        response.focused
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modifiers, Screen, bench::Bench};
    use oriel_core::{settings::Settings, timers::Command};

    const AREA: Rect = Rect::new(0.0, 0.0, 504.0, 236.0);

    struct Desk {
        bench: Bench,
        state: State,
        panel: Panel,
    }

    impl Desk {
        /// A page with as many applications as wanted, called App 10, App 11, ...
        fn new(count: usize) -> Self {
            let screen = Screen {
                size: Size { w: 800.0, h: 600.0 },
                scale: 1.0,
                notch: None,
            };
            let mut state = State::new(Settings::default(), screen);
            let app = |index| App {
                name: format!("App {index}"),
                path: format!("/{index}.app"),
            };
            state.set_apps((10..10 + count).map(app).collect());
            for app in state.apps.iter() {
                state.icons.insert(app.path.clone(), None);
            }
            let mut panel = Panel::new(&state);
            panel.local.starts_search = true;
            Self {
                bench: Bench::new(504, 236),
                state,
                panel,
            }
        }

        fn send(&mut self, event: Event) {
            let (state, panel) = (&self.state, &mut self.panel);
            self.bench.send(event, |ui| draw(ui, AREA, state, panel));
            self.bench.settle(|ui| draw(ui, AREA, state, panel));
        }

        fn press(&mut self, key: Key) {
            let held = Modifiers::default();
            self.send(Event::Key { key, held });
        }

        fn click(&mut self, x: f32, y: f32) {
            let (state, panel) = (&self.state, &mut self.panel);
            self.bench.click(x, y, |ui| draw(ui, AREA, state, panel));
        }

        fn paint(&mut self) {
            let (state, panel) = (&self.state, &mut self.panel);
            self.bench.paint(|ui| draw(ui, AREA, state, panel));
        }

        fn launched(&mut self) -> Vec<String> {
            let actions = std::mem::take(&mut self.panel.actions);
            let launched = actions.into_iter().filter_map(|action| match action {
                Action::Launch(path) => Some(path),
                _ => None,
            });
            launched.collect()
        }
    }

    #[test]
    fn typing_and_enter_open_the_best_match() {
        let mut desk = Desk::new(20);
        desk.paint();
        desk.send(Event::Typed("17".into()));
        desk.press(Key::Enter);
        assert_eq!(desk.launched(), ["/17.app"]);
        assert!(desk.panel.local.launcher_text.is_empty());
        // The arrow keys go to the others.
        desk.send(Event::Typed("app 1".into()));
        desk.press(Key::Down);
        desk.press(Key::Down);
        desk.press(Key::Up);
        desk.press(Key::Enter);
        assert_eq!(desk.launched(), ["/11.app"]);
    }

    #[test]
    fn letters_go_on_in_the_field_after_tab() {
        let mut desk = Desk::new(20);
        desk.send(Event::Typed("app 1".into()));
        desk.press(Key::Tab);
        desk.send(Event::Typed("7".into()));
        assert_eq!(desk.panel.local.launcher_text, "app 17");
        desk.press(Key::Enter);
        assert_eq!(desk.launched(), ["/17.app"]);
    }

    #[test]
    fn enter_opens_what_tab_went_to() {
        let mut desk = Desk::new(20);
        desk.send(Event::Typed("app 1".into()));
        for key in [Key::Tab, Key::Tab, Key::Enter] {
            desk.press(key);
        }
        assert_eq!(desk.launched(), ["/11.app"]);
        // The first thing is the field, and the icons are behind it.
        for key in [Key::Tab, Key::Tab, Key::Tab, Key::Right] {
            desk.press(key);
        }
        assert!(desk.bench.memory.tabbed().is_some(), "the ring goes along");
        desk.press(Key::Enter);
        assert_eq!(desk.launched(), ["/12.app"]);
        // From the first row, the way up leads back to the field.
        desk.press(Key::Up);
        desk.send(Event::Typed("17".into()));
        desk.press(Key::Enter);
        assert_eq!(desk.launched(), ["/17.app"]);
    }

    #[test]
    fn keys_open_what_can_be_done_with_an_application() {
        let mut desk = Desk::new(20);
        let mut asks = |event| {
            desk.send(event);
            desk.press(Key::Menu);
            desk.bench.memory.menu.take().is_some()
        };
        assert!(!asks(Event::Left), "none is chosen");
        let (key, held) = (Key::Down, Modifiers::default());
        assert!(asks(Event::Key { key, held }));
        assert!(asks(Event::Typed("app 1".into())), "the first one is");
        assert!(desk.launched().is_empty());
    }

    #[test]
    fn a_click_opens_an_application() {
        let mut desk = Desk::new(20);
        desk.click(20.0, 80.0);
        assert_eq!(desk.launched(), ["/10.app"]);
        // Once something was used, it is above the others as well.
        desk.state.uses.count("/25.app", 0);
        desk.click(20.0, 100.0);
        assert_eq!(desk.launched(), ["/25.app"]);
        desk.click(20.0, 190.0);
        assert_eq!(desk.launched(), ["/10.app"]);
    }

    #[test]
    fn icons_are_asked_for_when_they_come_into_sight() {
        let mut desk = Desk::new(60);
        let known = std::mem::take(&mut desk.state.icons);
        desk.paint();
        let asked = desk.panel.actions.len();
        assert!((14..60).contains(&asked), "{asked}");
        assert!(desk.panel.actions.contains(&Action::Icon("/10.app".into())));
        desk.panel.actions.clear();
        desk.state.icons = known;
        desk.paint();
        assert!(desk.panel.actions.is_empty(), "once is enough");
    }

    #[test]
    fn results_are_copied_and_searches_open() {
        let mut desk = Desk::new(3);
        desk.paint();
        desk.send(Event::Typed("6 * 7".into()));
        desk.press(Key::Enter);
        let copied = [Action::Close, Action::Copy("42".into())];
        assert_eq!(std::mem::take(&mut desk.panel.actions), copied);
        desk.send(Event::Typed("tide".into()));
        desk.press(Key::Enter);
        let link = "https://www.google.com/search?q=tide".into();
        let opened = [Action::Close, Action::OpenLink(link)];
        assert_eq!(std::mem::take(&mut desk.panel.actions), opened);
        desk.send(Event::Typed("someone@example.org".into()));
        desk.press(Key::Enter);
        let link = "mailto:someone@example.org".into();
        let opened = [Action::Close, Action::OpenLink(link)];
        assert_eq!(std::mem::take(&mut desk.panel.actions), opened);
    }

    #[test]
    fn a_setting_opens_and_a_theme_is_used_at_once() {
        let mut desk = Desk::new(3);
        desk.paint();
        desk.send(Event::Typed("theme snow".into()));
        desk.press(Key::Enter);
        let used = std::mem::take(&mut desk.panel.actions);
        assert!(used.iter().all(|action| matches!(action, Action::Set(..))));
        assert!(!used.is_empty());
        let local = &desk.panel.local;
        assert_eq!(local.launcher_text, "theme snow", "another may suit better");
        desk.press(Key::Escape);
        desk.send(Event::Typed("closed width".into()));
        desk.press(Key::Enter);
        assert_eq!(desk.panel.view, View::Settings);
        assert_eq!(desk.panel.local.sought, Some("panel.idle_width"));
        assert!(desk.panel.actions.is_empty());
    }

    #[test]
    fn a_countdown_starts_on_its_page() {
        let mut desk = Desk::new(3);
        desk.paint();
        desk.send(Event::Typed("tea 4 min".into()));
        desk.press(Key::Enter);
        assert_eq!(desk.panel.view, View::Page(Page::Timers));
        let (name, length) = ("tea".into(), 240_000);
        let add = Action::Timer(Command::Add { name, length });
        assert_eq!(desk.panel.actions, [add]);
    }

    #[test]
    fn escape_takes_the_text_away_first() {
        let mut desk = Desk::new(3);
        desk.paint();
        desk.send(Event::Typed("text".into()));
        desk.press(Key::Escape);
        assert!(desk.panel.local.launcher_text.is_empty());
        assert!(desk.bench.memory.editing.is_some());
        desk.press(Key::Escape);
        assert!(desk.bench.memory.editing.is_none());
    }

    #[test]
    fn arrow_keys_go_through_the_icons() {
        let mut desk = Desk::new(16);
        for index in [11, 12, 13] {
            desk.state.uses.count(&format!("/{index}.app"), 0);
        }
        let grid = Grid::new(AREA, &desk.state);
        assert_eq!((grid.columns, grid.often, grid.cells.len()), (7, 3, 19));
        let go = |from: usize, key| grid.next(Some(from), key);
        assert_eq!(grid.next(None, Key::Down), Some(0));
        assert_eq!(go(0, Key::Up), None, "back to the field");
        assert_eq!(go(1, Key::Down), Some(4));
        assert_eq!(go(4, Key::Up), Some(1));
        assert_eq!(go(9, Key::Up), Some(2), "there is no icon right above");
        assert_eq!(go(4, Key::Down), Some(11));
        assert_eq!(go(15, Key::Down), Some(18), "the last row is short");
        assert_eq!(go(18, Key::Down), Some(18));
        assert_eq!(go(18, Key::Right), Some(18));
        assert_eq!(go(3, Key::Left), Some(2));
    }

    #[test]
    fn the_page_is_as_high_as_what_was_found() {
        let mut desk = Desk::new(20);
        desk.paint();
        assert_eq!(height(&desk.panel.local), HEIGHT);
        desk.send(Event::Typed("6 * 7".into()));
        assert_eq!(height(&desk.panel.local), TOP + 2.0 * ROW);
        desk.press(Key::Escape);
        desk.send(Event::Typed("app".into()));
        assert_eq!(height(&desk.panel.local), HEIGHT);
    }
}
