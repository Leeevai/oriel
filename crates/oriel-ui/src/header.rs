//! The row at the top of the open panel.

mod glides;

pub(crate) use glides::Glides;

use crate::{
    Action, Id, State, Ui, View,
    pages::{self, Local},
    spoken::Kind,
    ui::Response,
};
use glides::Mark;
use oriel_core::{
    keys::Chord,
    settings::{Page, PageIcons, Settings},
    stats::BatteryInfo,
};
use oriel_draw::{Align, Icon, Point, Rect, TextStyle};
use serde_json::json;

/// Width of an icon with the space around it.
const TAB: f32 = 32.0;
/// The size of the light behind the icon of the current page.
const PILL: (f32, f32) = (30.0, 24.0);
/// Width of the battery.
const BATTERY: f32 = 29.0;

/// What a screen reader says about the dot.
pub(crate) const WAITS: &str = "Something is over";
/// Height of the row without a notch.
const ROW: f32 = 36.0;
/// So many icons should fit before the time and the battery are shown as well.
const ENOUGH: usize = 3;
/// So many should fit beside a notch, or else they are below it, where there is more room.
const MANY: usize = 6;

/// What somebody chose in the row.
#[derive(Debug, PartialEq)]
pub(crate) enum Picked {
    /// Show this.
    View(View),
    /// Do this.
    Act(Action),
}

/// The height of all of it. `row` is as wide as it will be, and may be of any height.
pub(crate) fn height(row: Rect, notch: Option<Rect>, state: &State) -> f32 {
    let Some(notch) = notch else {
        return ROW;
    };
    // It is as high below the notch as beside it, so that it can move in one piece.
    let beside = notch.h.max(30.0) + 5.0;
    if fits_beside(row, notch, state) {
        beside
    } else {
        notch.h + beside
    }
}

/// Whether there is room for the row beside a notch. If not, it is below.
fn fits_beside(row: Rect, notch: Rect, state: &State) -> bool {
    let enough = match state.settings.panel.icons {
        PageIcons::Auto => MANY,
        PageIcons::Beside => ENOUGH,
        PageIcons::Below => return false,
    };
    let (_, right) = sides(row, notch);
    let count = View::all(state).len() - 1;
    let ends = Ends::of(state);
    let places = Row::new(row, Some(notch), count, ends).places;
    right.w >= ends.width() && places.len() >= enough.min(count)
}

/// Draws the row around the real notch, or below it. `area` is where it is now, and `whole`
/// where it will be once the panel is open. Shows that the panel is at `current`.
pub(crate) fn draw(
    ui: &mut Ui,
    (mut area, mut whole): (Rect, Rect),
    notch: Option<Rect>,
    state: &State,
    current: View,
    local: &mut Local,
) -> Option<Picked> {
    let beside = notch.filter(|notch| fits_beside(whole, *notch, state));
    if let Some(notch) = notch.filter(|_| beside.is_none()) {
        area.cut_top(notch.h);
        whole.cut_top(notch.h);
    }
    let views = View::all(state);
    let (settings, others) = views.split_last()?;
    let time = state.clock();
    let style = ui.look.bold(12.0).digits().align(Align::Right);
    let mut ends = Ends::of(state);
    if ends.clock > 0.0 {
        let width = ui.canvas.measure(&time, &style, whole.w).w + 2.0;
        ends.clock = ends.clock.max(width);
    }
    // While the panel opens, everything stays at the end where it belongs.
    let (left, right) = (area.x - whole.x, area.right() - whole.right());
    let row = Row::fitting(whole, beside, others.len(), ends).moved(left, right);
    let windows = row.windows(area, beside);
    let all = windows[0].union(windows[1]);
    let side = |at: usize| usize::from(at >= row.first);
    // They fade in and out like the icons that they make room for.
    let [clock, charge] = &mut local.ends;
    if let Some(info) = &state.battery
        && let Some((place, there)) = come_and_go(ui, "battery", row.battery, charge, area)
    {
        ui.faded(there, |ui| battery(ui, place.centered(BATTERY, 14.0), info));
    }
    if let Some((place, there)) = come_and_go(ui, "clock", row.clock, clock, area) {
        ui.faded(there, |ui| ui.text(place, &time, &style));
        // Paint again when the minute is over.
        let left = 60.0 - f64::from(state.time.second());
        ui.redraw_at(ui.now() + left, area);
    }
    let pinned = others.iter().filter(|view| view.is_pinned(state)).count();
    let (shown, hidden) = split(others, pinned, row.places.len(), current);
    let chosen = hidden.iter().position(|view| *view == current);
    let mut marks: Vec<Mark> = shown.into_iter().map(Some).collect();
    if !hidden.is_empty() {
        marks.push(None);
    }
    let open = marks.iter().copied().find(|mark| *mark == Some(current));
    let lit = open.or(chosen.map(|_| None));
    let gone = others.iter().copied().map(Some).chain([None]);
    let gone = gone.filter(|mark| !marks.contains(mark));
    let shines = ui.ease_bool(Id::new("pill"), lit.is_some(), area);
    if shines == 0.0 {
        // It comes back where it is needed next.
        local.glides.lit = None;
    }
    local.glides.follow(ui, area, &row, &marks, lit);
    pill(ui, area, &local.glides, shines);
    let mut picked = None;
    let entered = ui.enter(Id::new("pages"), Kind::Tabs, "Pages", area);
    ui.clipped(all, |ui| fade(ui, area, gone, &mut local.glides));
    for (at, (mark, place)) in marks.iter().zip(&row.places).enumerate() {
        let there = ui.ease_bool(seen(*mark), true, *place);
        let aside = local.glides.aside(*mark, ui.now());
        // On its way, it may come from the other side of the notch.
        let window = match aside {
            0.0 => windows[side(at)],
            _ => all,
        };
        let mut draw = |ui: &mut Ui| {
            let Some(view) = *mark else {
                if let Some(at) = more(ui, *place, state, &hidden, chosen) {
                    let view = hidden.get(at).copied();
                    picked = Some(view.map_or_else(|| choose(local), Picked::View));
                }
                return;
            };
            let response = tab(ui, *place, view, current);
            if response.clicked {
                picked = Some(Picked::View(view));
            }
            if let View::Page(page) = view
                && let Some(action) =
                    ui.actions(id(view), *place, &response, || things_to_do(page, state))
            {
                picked = Some(action.map_or_else(|| choose(local), Picked::Act));
            }
            dot(ui, *place, id(view), view.calls(state));
        };
        ui.clipped(window, |ui| {
            ui.moved(aside, 0.0, |ui| ui.faded(there, &mut draw));
        });
    }
    // Last, because Tab goes from one to the next as they are drawn.
    let corner = row.settings;
    let lit = ui.ease_bool(Id::new("settings lit"), current == *settings, corner);
    if lit > 0.0 {
        let color = ui.look.text.faded(0.14 * lit);
        ui.canvas
            .rounded(corner.centered(PILL.0, PILL.1), 9.0, color);
    }
    if tab(ui, corner, *settings, current).clicked {
        // The same icon leads back.
        let back = current == *settings;
        picked = Some(Picked::View(if back { views[0] } else { *settings }));
    }
    if state.versions.newer.is_some() {
        let id = Id::new(("tab", settings));
        ui.about(id, |part| part.more = "There is a new version".into());
        let at = Point::new(corner.center().x + 8.0, corner.center().y - 7.0);
        ui.canvas.circle(at, 2.75, ui.look.accent);
    }
    ui.leave(entered);
    picked
}

/// Where something at the right end of the `row` is, and how much of it can be seen. For a
/// moment, that is also where it was `last`, from that end.
fn come_and_go(
    ui: &mut Ui,
    name: &str,
    place: Option<Rect>,
    last: &mut Option<Rect>,
    row: Rect,
) -> Option<(Rect, f32)> {
    let there = ui.ease_bool(Id::new(("header", name)), place.is_some(), row);
    if let Some(place) = place {
        *last = Some(place.shifted(-row.right(), 0.0));
    } else if there == 0.0 {
        *last = None;
    }
    Some((last.as_ref()?.shifted(row.right(), 0.0), there))
}

/// What is at the right end, besides the settings.
#[derive(Clone, Copy)]
struct Ends {
    /// Room for the time, or 0 without it.
    clock: f32,
    battery: bool,
}

impl Ends {
    fn of(state: &State) -> Self {
        let Settings {
            panel, appearance, ..
        } = &state.settings;
        // As much as any time needs, so that nothing moves at ten o'clock.
        let clock = if state.clock().len() > 5 { 58.0 } else { 37.0 };
        let shown = f32::from(u8::from(panel.show_clock));
        Self {
            clock: shown * clock * appearance.font_size / 100.0,
            battery: panel.show_battery && state.battery.is_some(),
        }
    }

    /// The room they need together with the settings.
    fn width(self) -> f32 {
        let battery = if self.battery { BATTERY + 9.0 } else { 0.0 };
        PILL.0 + 6.0 + battery + self.clock + 3.0
    }
}

/// Where everything in the row is.
struct Row {
    /// For the pages. The last one is for the menu if not all of them fit.
    places: Vec<Rect>,
    /// How many of them are at the left of a notch.
    first: usize,
    clock: Option<Rect>,
    battery: Option<Rect>,
    settings: Rect,
}

impl Row {
    fn new(area: Rect, notch: Option<Rect>, count: usize, ends: Ends) -> Self {
        let (mut left, mut right) = notch.map_or((area, area), |notch| sides(area, notch));
        // The settings are apart, at the other end.
        let settings = right.cut_right(PILL.0);
        right.cut_right(6.0);
        let battery = ends.battery.then(|| {
            let place = right.cut_right(BATTERY);
            right.cut_right(9.0);
            place
        });
        let clock = (ends.clock > 0.0).then(|| right.cut_right(ends.clock));
        if notch.is_none() {
            // The icons may take all that the other side does not need.
            left.w = (right.right() - 8.0 - left.x).max(0.0);
        }
        right.cut_right(3.0);
        let places = places(left, notch.map(|_| right), count);
        let at_left = |place: &&Rect| notch.is_none_or(|notch| place.x < notch.x);
        Self {
            first: places.iter().filter(at_left).count(),
            places,
            clock,
            battery,
            settings,
        }
    }

    /// The same without the time, and then without the battery, if few icons would fit.
    fn fitting(area: Rect, notch: Option<Rect>, count: usize, ends: Ends) -> Self {
        let mut row = Self::new(area, notch, count, ends);
        for battery in [ends.battery, false] {
            if row.places.len() < ENOUGH.min(count) {
                let clock = 0.0;
                row = Self::new(area, notch, count, Ends { clock, battery });
            }
        }
        row
    }

    /// Moves what is at the left and what is at the right.
    fn moved(mut self, left: f32, right: f32) -> Self {
        let (at_left, at_right) = self.places.split_at_mut(self.first);
        for place in at_left {
            place.x += left;
        }
        let ends = self.clock.iter_mut().chain(&mut self.battery);
        for place in ends.chain(at_right).chain([&mut self.settings]) {
            place.x += right;
        }
        self
    }

    /// Where icons can be seen at the left and at the right. While the panel is narrower
    /// than it will be, a notch or what is at the right covers some of them.
    fn windows(&self, area: Rect, notch: Option<Rect>) -> [Rect; 2] {
        let ends = self.clock.or(self.battery).unwrap_or(self.settings);
        let (end, start) = notch.map_or((ends.x, ends.x), |notch| (notch.x, notch.right()));
        let area = area.inset_xy(-8.0, 0.0);
        let left = Rect {
            w: (end - area.x).max(0.0),
            ..area
        };
        let right = Rect {
            x: start,
            w: (ends.x - start).max(0.0),
            ..area
        };
        [left, right]
    }
}

/// Draws “…”, which opens a menu of the `hidden` pages. Returns what was picked from it: one
/// of them, or what is after the last one.
fn more(
    ui: &mut Ui,
    place: Rect,
    state: &State,
    hidden: &[View],
    chosen: Option<usize>,
) -> Option<usize> {
    let id = Id::new("more pages");
    let place = place.centered(place.w, 26.0);
    let calls = hidden.iter().enumerate();
    let calls = calls.filter(|(_, view)| view.calls(state));
    let calling: Vec<_> = calls.map(|(at, _)| at).collect();
    let response = ui.icon_button(id, place, Icon::DotsThree, 16.0, chosen.is_some());
    ui.tip(&response, place, "More pages");
    dot(ui, place, Id::new(id), !calling.is_empty());
    if response.clicked {
        let mut names: Vec<_> = hidden.iter().map(|view| view.name()).collect();
        let mut icons: Vec<_> = hidden.iter().map(|view| view.icon()).collect();
        let views = View::all(state);
        let keys = hidden.iter().map(|view| keys(&views, *view));
        names.push("Choose pages…");
        icons.push(Icon::SlidersHorizontal);
        // Close to the icon, because there is not much room below a low page.
        ui.open_menu(id, place.centered(TAB, 18.0), &names, chosen)
            .with_icons(icons)
            .with_keys(keys.collect())
            .with_dots(calling)
            .line_after(hidden.len());
    }
    ui.picked(id)
}

/// Leads to the settings that say which pages there are.
fn choose(local: &mut Local) -> Picked {
    pages::settings::show(local, "panel.pages");
    Picked::View(View::Settings)
}

/// What the second button offers for the icon of a page. Without an action, it leads to
/// the choice of pages.
fn things_to_do(page: Page, state: &State) -> Vec<(Icon, &'static str, Option<Action>)> {
    let panel = &state.settings.panel;
    let is_other = |other: &Page| *other != page;
    let mut pinned: Vec<_> = panel.pinned.iter().copied().filter(is_other).collect();
    let (icon, label) = if pinned.len() < panel.pinned.len() {
        (Icon::PushPinSlash, "Unpin")
    } else {
        pinned.push(page);
        (Icon::PushPin, "Pin")
    };
    let mut things = vec![(
        icon,
        label,
        Some(Action::Set("panel.pinned", json!(pinned))),
    )];
    // The last one stays, besides the settings.
    if View::all(state).len() > 2 {
        let others: Vec<_> = panel.pages.iter().copied().filter(is_other).collect();
        let hide = Action::Set("panel.pages", json!(others));
        things.push((Icon::EyeSlash, "Hide", Some(hide)));
    }
    things.push((Icon::SlidersHorizontal, "Choose pages…", None));
    things
}

/// The pages that have an icon in a row with so many places, and those in the menu. The
/// open one always has an icon: the last one, if it would be in the menu. Only the first
/// ones, which are `pinned`, do not make way for it.
fn split(pages: &[View], pinned: usize, places: usize, current: View) -> (Vec<View>, Vec<View>) {
    if pages.len() <= places {
        return (pages.to_vec(), Vec::new());
    }
    // The last place is that of the menu.
    let (shown, hidden) = pages.split_at(places.saturating_sub(1));
    let (mut shown, mut hidden) = (shown.to_vec(), hidden.to_vec());
    let open = hidden.iter().position(|view| *view == current);
    let last = shown.iter_mut().skip(pinned).last();
    if let Some((last, open)) = last.zip(open) {
        hidden.remove(open);
        hidden.insert(0, std::mem::replace(last, current));
    }
    (shown, hidden)
}

/// The keys that lead to a view, if there are some.
fn keys(views: &[View], view: View) -> String {
    let at = views.iter().position(|other| *other == view);
    let chord = at.and_then(|at| Chord::parse(&format!("CmdOrCtrl+{}", at + 1)));
    let chord = chord.filter(|_| at < Some(9));
    let between = if cfg!(target_os = "macos") { "" } else { "+" };
    chord.map_or_else(String::new, |chord| chord.caps().join(between))
}

/// Remembers how far an icon can be seen.
fn seen(mark: Mark) -> Id {
    Id::new(("seen in the row", mark))
}

/// The parts of the row that a notch does not hide.
fn sides(area: Rect, notch: Rect) -> (Rect, Rect) {
    let (left, right) = (notch.x - 6.0, notch.right() + 6.0);
    let mut one = area;
    let mut other = area;
    one.w = (left - area.x).max(0.0);
    other.x = right;
    other.w = (area.right() - right).max(0.0);
    (one, other)
}

/// Where icons fit, up to a `count`. If there is something in the middle, they go
/// on at its right side, where they are next to what is there already.
fn places(left: Rect, right: Option<Rect>, count: usize) -> Vec<Rect> {
    // They get a little closer where that makes room for one more.
    let fitting = |side: Rect| (side.w / PILL.0) as usize;
    let apart = |side: Rect, count: usize| match count {
        0 | 1 => TAB,
        _ => ((side.w - PILL.0) / (count - 1) as f32).min(TAB),
    };
    let first = fitting(left).min(count);
    let wide = apart(left, first);
    let row = |x: f32, wide: f32, count: usize| {
        let place = move |at: usize| Rect {
            x: x + at as f32 * wide,
            w: wide,
            ..left
        };
        (0..count).map(place)
    };
    // The first one is in line with everything below.
    let mut places: Vec<_> = row(left.x - (wide - PILL.0) / 2.0, wide, first).collect();
    if let Some(right) = right {
        let others = fitting(right).min(count - first);
        let wide = apart(right, others).min(wide);
        places.extend(row(right.right() - others as f32 * wide, wide, others));
    }
    places
}

/// Draws the light behind the current page, which slides from one to the next.
fn pill(ui: &mut Ui, row: Rect, glides: &Glides, there: f32) {
    let Some(x) = glides.light(row, ui.now()) else {
        return;
    };
    let light = Rect {
        x: x - PILL.0 / 2.0,
        w: PILL.0,
        ..row.centered(row.w, PILL.1)
    };
    let color = ui.look.text.faded(0.14 * there);
    ui.exactly(|ui| ui.canvas.rounded(light, 9.0, color));
}

/// Has the icons that are not in the row any more fade where they were.
fn fade(ui: &mut Ui, row: Rect, gone: impl Iterator<Item = Mark>, glides: &mut Glides) {
    for mark in gone {
        let there = ui.ease_bool(seen(mark), false, row);
        if there == 0.0 {
            glides.forget(mark);
        } else if let Some(x) = glides.x(mark, row, ui.now()) {
            let place = Rect { x, w: 0.0, ..row }.centered(16.0, 16.0);
            let icon = mark.map_or(Icon::DotsThree, View::icon);
            let color = ui.look.symbol.faded(there);
            ui.canvas.icon(place, icon, ui.look.icons, color);
        }
    }
}

/// The icon of a view.
pub(crate) fn id(view: View) -> Id {
    Id::new(("tab", view))
}

/// Draws the icon of a view.
fn tab(ui: &mut Ui, area: Rect, view: View, current: View) -> Response {
    let place = area.centered(area.w, 26.0);
    let response = ui.icon_button(("tab", view), place, view.icon(), 16.0, view == current);
    ui.tip(&response, place, view.name());
    let open = Some(view == current);
    ui.about(id(view), |part| (part.kind, part.on) = (Kind::Tab, open));
    response
}

/// What there is to say about a battery.
fn words(info: &BatteryInfo) -> String {
    let plugged = info.state.plugged_in() == Some(true);
    let more = if plugged { ", plugged in" } else { "" };
    format!("Battery {:.0}%{more}", info.percent)
}

/// Draws a dot on the icon with this id if there is something that waits for the person.
fn dot(ui: &mut Ui, place: Rect, id: Id, waits: bool) {
    let at = Point::new(place.center().x + 8.0, place.center().y - 7.0);
    let area = Rect::new(at.x, at.y, 0.0, 0.0).inset(-4.0);
    let seen = ui.ease_bool(id.part("dot"), waits, area);
    if seen > 0.0 {
        ui.canvas.circle(at, 2.75 * seen, ui.look.warning);
    }
    if waits {
        ui.about(id, |part| part.more = WAITS.into());
    }
}

/// Draws a battery with the charge in it.
pub(crate) fn battery(ui: &mut Ui, area: Rect, info: &BatteryInfo) {
    ui.says(area, || words(info), |ui| draw_battery(ui, area, info));
}

fn draw_battery(ui: &mut Ui, area: Rect, info: &BatteryInfo) {
    let look = ui.look;
    let mut body = area;
    let cap = body.cut_right(3.0);
    ui.canvas.rounded(cap.centered(2.0, 5.0), 1.0, look.dim);
    body.w -= 0.5;
    let color = if info.state.plugged_in() == Some(true) {
        look.good
    } else if info.percent < 20.0 {
        look.bad
    } else {
        look.text
    };
    let share = (info.percent / 100.0).clamp(0.0, 1.0);
    ui.canvas.rounded(body, 4.5, look.text.faded(0.25));
    ui.clipped(
        Rect {
            w: body.w * share,
            ..body
        },
        |ui| {
            ui.canvas.rounded(body, 4.5, color);
        },
    );
    // Parts of the number are on the charge and parts are not. It fits into the
    // battery, however large other text is.
    let text = format!("{:.0}", info.percent);
    let style = TextStyle::new(10.0, look.text)
        .weight(600)
        .align(Align::Center);
    let on = TextStyle {
        color: color.readable(),
        ..style
    };
    let off = TextStyle {
        color: look.text,
        ..style
    };
    ui.clipped(
        Rect {
            w: body.w * share,
            ..body
        },
        |ui| ui.text(body, &text, &on),
    );
    let rest = Rect {
        x: body.x + body.w * share,
        w: body.w * (1.0 - share),
        ..body
    };
    ui.clipped(rest, |ui| ui.text(body, &text, &off));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Key, Modifiers, Screen, bench::Bench};
    use oriel_core::timers::{Command, Plan};
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(20.0, 0.0, 400.0, 36.0);
    /// A row with room for only two icons and the settings.
    const SHORT: Rect = Rect::new(20.0, 0.0, 130.0, 36.0);

    fn state() -> State {
        let size = Size { w: 440.0, h: 300.0 };
        let mut settings = Settings::default();
        settings.panel.pages = vec![Page::Home, Page::Shelf, Page::Clipboard, Page::Stats];
        State::new(
            settings,
            Screen {
                size,
                scale: 1.0,
                notch: None,
            },
        )
    }

    fn show(
        ui: &mut Ui,
        row: Rect,
        notch: Option<Rect>,
        state: &State,
        current: View,
    ) -> Option<View> {
        view(draw(
            ui,
            (row, row),
            notch,
            state,
            current,
            &mut Local::default(),
        ))
    }

    fn view(picked: Option<Picked>) -> Option<View> {
        match picked? {
            Picked::View(view) => Some(view),
            Picked::Act(action) => panic!("{action:?}"),
        }
    }

    #[test]
    fn icons_lead_to_their_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let home = View::Page(Page::Home);
        let mut click =
            |x: f32, current| bench.click(x, 18.0, |ui| show(ui, AREA, None, &state, current));
        assert_eq!(click(22.0 + TAB, home), Some(View::Page(Page::Shelf)));
        assert_eq!(click(AREA.right() - 8.0, home), Some(View::Settings));
        assert_eq!(
            click(AREA.right() - 8.0, View::Settings),
            Some(home),
            "and back"
        );
        assert_eq!(click(180.0, home), None);
    }

    #[test]
    fn the_keyboard_goes_from_left_to_right() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let held = Modifiers::default();
        for expected in View::all(&state) {
            let mut send = |key| {
                bench.send(Event::Key { key, held }, |ui| {
                    show(ui, AREA, None, &state, View::default())
                })
            };
            assert_eq!(send(Key::Tab), None);
            assert_eq!(send(Key::Enter), Some(expected));
        }
    }

    #[test]
    fn all_pages_have_an_icon_where_there_is_room() {
        let (mut state, mut bench) = (state(), Bench::new(440, 60));
        state.settings.panel.pages = Page::ALL.to_vec();
        let count = View::all(&state).len() - 1;
        let last = AREA.x + TAB * (count as f32 - 0.5);
        assert!(last > AREA.center().x || count < 7);
        let page = |ui: &mut Ui| show(ui, AREA, None, &state, View::default());
        let expected = View::all(&state)[count - 1];
        assert_eq!(bench.click(last, 18.0, page), Some(expected));
    }

    #[test]
    fn nothing_is_behind_the_notch() {
        let notch = Rect::new(120.0, 0.0, 200.0, 32.0);
        let (left, right) = sides(AREA, notch);
        assert!(left.right() < notch.x && right.x > notch.right());
        assert_eq!(right.right(), AREA.right());
    }

    #[test]
    fn icons_get_closer_to_make_room_for_one_more() {
        // What a notch leaves of the usual width.
        let left = Rect::new(18.0, 0.0, 153.5, 37.0);
        let right = Rect::new(368.5, 0.0, 76.5, 37.0);
        let row = places(left, Some(right), 11);
        assert_eq!(row.len(), 5 + 2);
        let pill = |at: usize| row[at].centered(PILL.0, PILL.1);
        assert_eq!(pill(0).x, left.x, "in line with everything below");
        assert!((pill(4).right() - left.right()).abs() < 0.01);
        assert!(pill(5).x >= right.x && row[6].right() == right.right());
        assert!(row.iter().all(|place| place.w >= PILL.0));
        // Where there is enough room, nothing gets closer.
        let row = places(left, Some(right), 4);
        assert!(row.iter().all(|place| place.w == TAB));
    }

    /// The row of a panel of some width, on a screen with a notch in the middle of it.
    fn across(width: f32) -> (Rect, Rect) {
        let row = Rect::new(18.0, 0.0, width - 36.0, 37.0);
        (row, Rect::new((width - 185.0) / 2.0, 0.0, 185.0, 32.0))
    }

    #[test]
    fn a_narrow_panel_has_the_row_below_the_notch() {
        let (state, mut bench) = (state(), Bench::new(280, 80));
        for (width, beside) in [(280.0, false), (400.0, false), (440.0, true), (900.0, true)] {
            let (row, notch) = across(width);
            assert_eq!(fits_beside(row, notch, &state), beside, "{width}");
            let expected = if beside { 37.0 } else { 32.0 + 37.0 };
            assert_eq!(height(row, Some(notch), &state), expected);
        }
        let (row, notch) = across(280.0);
        let row = Rect {
            h: 32.0 + 37.0,
            ..row
        };
        let mut click = |y: f32| {
            let page = |ui: &mut Ui| show(ui, row, Some(notch), &state, View::default());
            bench.click(18.0 + 1.5 * TAB, y, page)
        };
        assert_eq!(click(16.0), None, "that is beside the notch");
        assert_eq!(click(32.0 + 18.0), Some(View::Page(Page::Shelf)));
    }

    #[test]
    fn people_choose_where_the_icons_are() {
        let mut state = state();
        state.settings.panel.pages = Page::ALL.to_vec();
        let mut widths = |icons: PageIcons| {
            state.settings.panel.icons = icons;
            [300.0, 420.0, 460.0, 540.0, 900.0].map(|width| {
                let (row, notch) = across(width);
                let fits = fits_beside(row, notch, &state);
                let row = Row::fitting(row, fits.then_some(notch), 11, Ends::of(&state));
                (fits, row.places.len())
            })
        };
        let auto = widths(PageIcons::Auto);
        assert_eq!(
            auto.map(|(fits, _)| fits),
            [false, false, false, true, true]
        );
        assert!(auto.iter().all(|(_, icons)| *icons >= MANY), "{auto:?}");
        let beside = widths(PageIcons::Beside);
        assert_eq!(
            beside.map(|(fits, _)| fits),
            [false, true, true, true, true]
        );
        let below = widths(PageIcons::Below);
        assert!(below.iter().all(|(fits, _)| !fits));
        assert_eq!(below[3].1, 11, "all of them");
    }

    #[test]
    fn the_second_button_pins_and_hides_pages() {
        let (mut state, mut bench) = (state(), Bench::new(440, 300));
        let mut local = Local::default();
        let mut pick = |state: &State, downs: usize| {
            let mut page = |ui: &mut Ui| {
                let home = View::default();
                let picked = draw(ui, (AREA, AREA), None, state, home, &mut local);
                ui.overlays(Rect::new(0.0, 0.0, 440.0, 300.0));
                picked
            };
            // The third icon from the left.
            bench.send(
                Event::Moved(Point::new(AREA.x + TAB * 2.5, 18.0)),
                &mut page,
            );
            let (button, held) = (crate::Button::Secondary, Modifiers::default());
            let clicks = 1;
            let press = Event::Pressed {
                button,
                clicks,
                held,
            };
            bench.send(press, &mut page);
            bench.send(Event::Released(button), &mut page);
            for key in std::iter::repeat_n(Key::Down, downs).chain([Key::Enter]) {
                bench.send(Event::Key { key, held }, &mut page);
            }
            let picked = bench.send(Event::Left, &mut page);
            (picked, local.sought.take())
        };
        let set = |key, pages: &[Page]| Some(Picked::Act(Action::Set(key, json!(pages))));
        let pinned = [Page::Clipboard];
        assert_eq!(pick(&state, 1), (set("panel.pinned", &pinned), None));
        let others = [Page::Home, Page::Shelf, Page::Stats];
        assert_eq!(pick(&state, 2), (set("panel.pages", &others), None));
        let settings = Some(Picked::View(View::Settings));
        assert_eq!(pick(&state, 3), (settings, Some("panel.pages")));
        // Three of them are pinned now, in this order.
        state.settings.panel.pinned = vec![Page::Stats, Page::Home, Page::Clipboard];
        let others = [Page::Stats, Page::Home];
        assert_eq!(pick(&state, 1), (set("panel.pinned", &others), None));
        // Somebody who has one page keeps it.
        state.settings.panel.pages = vec![Page::Home];
        let labels = things_to_do(Page::Home, &state);
        let labels = labels.iter().map(|(_, label, _)| *label);
        assert_eq!(labels.collect::<Vec<_>>(), ["Unpin", "Choose pages…"]);
    }

    #[test]
    fn the_time_and_the_battery_give_way_to_icons() {
        let ends = Ends {
            clock: 52.0,
            battery: true,
        };
        let row = |width: f32| {
            let area = Rect::new(32.0, 0.0, width - 64.0, ROW);
            let row = Row::fitting(area, None, 11, ends);
            assert!(row.places.len() >= ENOUGH, "{width}");
            let last = row.places.last().unwrap().right();
            let next = row.clock.or(row.battery).unwrap_or(row.settings);
            assert!(last < next.x, "{width}");
            (row.clock.is_some(), row.battery.is_some())
        };
        assert_eq!(row(540.0), (true, true));
        assert_eq!(row(280.0), (false, true));
        assert_eq!(row(230.0), (false, false));
    }

    #[test]
    fn the_time_fades_where_it_was() {
        let (mut bench, mut last) = (Bench::new(440, 60), None);
        let mut paint = |place: Option<Rect>, width: f32| {
            bench.now += 0.08;
            let row = Rect::new(0.0, 0.0, width, 36.0);
            bench.paint(|ui| come_and_go(ui, "clock", place, &mut last, row))
        };
        let time = Rect::new(300.0, 0.0, 37.0, 36.0);
        assert_eq!(paint(None, 400.0), None);
        assert_eq!(paint(Some(time), 400.0).unwrap().0, time);
        for _ in 0..3 {
            paint(Some(time), 400.0);
        }
        assert_eq!(paint(Some(time), 400.0), Some((time, 1.0)));
        // The row gets narrower meanwhile.
        paint(None, 390.0);
        let (place, there) = paint(None, 380.0).unwrap();
        assert_eq!(place, time.shifted(-20.0, 0.0));
        assert!(0.0 < there && there < 1.0, "{there}");
        paint(None, 380.0);
        paint(None, 380.0);
        assert_eq!(paint(None, 380.0), None);
    }

    #[test]
    fn everything_stays_at_its_end_while_the_panel_opens() {
        let (whole, notch) = across(540.0);
        let ends = Ends {
            clock: 0.0,
            battery: true,
        };
        let open = Row::fitting(whole, Some(notch), 11, ends);
        let (first, count) = (open.places[0].x - whole.x, open.places.len());
        let area = whole.inset_xy(100.0, 0.0);
        let opens = open.moved(100.0, -100.0);
        assert_eq!(opens.places.len(), count);
        assert_eq!(opens.places[0].x - area.x, first);
        assert_eq!(opens.settings.right(), area.right());
        // What does not fit yet is covered by the notch, and not on the other side of it.
        let [left, right] = opens.windows(area, Some(notch));
        assert!(opens.places[opens.first - 1].right() > notch.x);
        assert_eq!((left.right(), right.x), (notch.x, notch.right()));
    }

    #[test]
    fn icons_glide_when_there_is_room_for_fewer() {
        let (mut state, mut bench) = (state(), Bench::new(960, 80));
        state.settings.panel.pages = Page::ALL.to_vec();
        let mut local = Local::default();
        // Where everything is that can be seen, from the left edge of the row.
        let mut paint = |bench: &mut Bench, width: f32, current: View| {
            let (row, notch) = across(width);
            let row = Rect {
                h: height(row, Some(notch), &state),
                ..row
            };
            bench.now += 1.0 / 60.0;
            let show = |ui: &mut Ui| {
                draw(ui, (row, row), Some(notch), &state, current, &mut local);
            };
            bench.paint(show);
            let marks = View::all(&state).into_iter().map(Some).chain([None]);
            let x = |mark| Some((mark, local.glides.x(mark, row, bench.now)? - row.x));
            let icons: Vec<_> = marks.filter_map(x).collect();
            (icons, local.glides.light(row, bench.now).unwrap() - row.x)
        };
        let home = View::Page(Page::Home);
        for (one, other) in [
            (540.0, 500.0),
            (500.0, 400.0),
            (400.0, 340.0),
            (340.0, 540.0),
        ] {
            for _ in 0..30 {
                paint(&mut bench, one, home);
            }
            let (before, _) = paint(&mut bench, one, home);
            let (after, _) = paint(&mut bench, other, home);
            let moved = other - one;
            for (mark, x) in &before {
                let (_, now) = after.iter().find(|(known, _)| known == mark).unwrap();
                let along = [*x, x + moved].iter().any(|x| (x - now).abs() < 0.1);
                assert!(along, "{mark:?} jumps from {x} to {now}");
            }
            for _ in 0..30 {
                let (icons, light) = paint(&mut bench, other, home);
                assert_eq!((icons[0].0, icons[0].1), (Some(home), light));
            }
        }
        // When the page changes, the light needs a moment.
        let shelf = View::Page(Page::Shelf);
        let (icons, light) = paint(&mut bench, 540.0, shelf);
        assert_eq!(icons[0].1, light);
        for _ in 0..30 {
            paint(&mut bench, 540.0, shelf);
        }
        let (icons, light) = paint(&mut bench, 540.0, shelf);
        assert_eq!(icons[1].1, light);
    }

    #[test]
    fn icons_go_on_beside_a_notch() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let notch = Some(Rect::new(90.0, 0.0, 200.0, 32.0));
        let page = |ui: &mut Ui| show(ui, AREA, notch, &state, View::default());
        let stats = Some(View::Page(Page::Stats));
        // The last one is next to the settings.
        let last = AREA.right() - PILL.0 - 9.0 - TAB / 2.0;
        assert_eq!(bench.click(last, 18.0, page), stats);
        let clipboard = Some(View::Page(Page::Clipboard));
        assert_eq!(bench.click(last - TAB, 18.0, page), clipboard);
        assert_eq!(bench.click(200.0, 18.0, page), None, "that is the notch");
    }

    #[test]
    fn the_open_page_always_has_an_icon() {
        let pages: Vec<_> = Page::ALL.iter().map(|page| View::Page(*page)).collect();
        for places in 2..=pages.len() {
            for current in &pages {
                let (shown, hidden) = split(&pages, 0, places, *current);
                assert!(shown.contains(current));
                assert_eq!(shown.len() + usize::from(!hidden.is_empty()), places);
                let mut all = [shown, hidden].concat();
                all.sort_by_key(|view| pages.iter().position(|page| page == view));
                assert_eq!(all, pages, "none is missing, and none is there twice");
            }
        }
        let (shown, hidden) = split(&pages, 0, 4, pages[6]);
        assert_eq!(shown, [pages[0], pages[1], pages[6]]);
        assert_eq!(hidden[..3], [pages[2], pages[3], pages[4]]);
        // The settings have an icon of their own.
        assert_eq!(split(&pages, 0, 4, View::Settings).0, pages[..3]);
        assert_eq!(split(&pages, 0, 0, pages[1]).1, pages);
        // Those that are pinned stay, however many there are.
        assert_eq!(
            split(&pages, 2, 4, pages[6]).0,
            [pages[0], pages[1], pages[6]]
        );
        for pinned in 3..=pages.len() {
            let (shown, hidden) = split(&pages, pinned, 4, pages[6]);
            assert_eq!((&shown[..], &hidden[..]), pages.split_at(3));
        }
    }

    #[test]
    fn the_menu_leads_to_the_choice_of_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 200));
        let mut local = Local::default();
        let mut page = |ui: &mut Ui| {
            let picked = draw(
                ui,
                (SHORT, SHORT),
                None,
                &state,
                View::default(),
                &mut local,
            );
            ui.overlays(Rect::new(0.0, 0.0, 440.0, 200.0));
            view(picked)
        };
        bench.click(15.0 + TAB * 1.5, 18.0, &mut page);
        bench.paint(&mut page);
        let held = Modifiers::default();
        bench.send(Event::Key { key: Key::Up, held }, &mut page);
        let enter = Event::Key {
            key: Key::Enter,
            held,
        };
        bench.send(enter, &mut page);
        let picked = bench.send(Event::Left, &mut page);
        assert_eq!(picked, Some(View::Settings));
        assert_eq!(local.sought, Some("panel.pages"));
    }

    #[test]
    fn keys_lead_to_the_first_nine() {
        let mut state = state();
        state.settings.panel.pages = Page::ALL.to_vec();
        let views = View::all(&state);
        assert!(["⌘2", "Ctrl+2"].contains(&keys(&views, views[1]).as_str()));
        assert!(keys(&views, views[8]).ends_with('9'));
        assert_eq!(keys(&views, views[9]), "");
    }

    #[test]
    fn a_finished_timer_calls_from_the_menu() {
        let mut state = state();
        state.settings.panel.pages = Page::ALL.to_vec();
        let mut bench = Bench::new(540, 300);
        let row = Rect::new(18.0, 0.0, 504.0, 37.0);
        let notch = Some(Rect::new(177.5, 0.0, 185.0, 32.0));
        let page = |ui: &mut Ui, state: &State| {
            show(ui, row, notch, state, View::default());
            ui.overlays(Rect::new(0.0, 0.0, 540.0, 300.0));
        };
        let more = row.right() - PILL.0 - 9.0 - TAB / 2.0;
        let dotted = |bench: &Bench| bench.target.row(11)[more as usize + 8] != 0;
        bench.paint(|ui| page(ui, &state));
        assert!(!dotted(&bench));
        let add = Command::Add {
            name: String::new(),
            length: 1,
        };
        let plan = Plan::new(&state.settings.timers);
        state.timers.obey(add, state.unix, &plan);
        state.unix += 5000;
        state.timers.tick(state.unix, &plan);
        assert!(View::Page(Page::Timers).calls(&state));
        bench.paint(|ui| page(ui, &state));
        bench.now += 1.0;
        bench.paint(|ui| page(ui, &state));
        assert!(dotted(&bench));
        bench.click(more, 18.0, |ui| page(ui, &state));
        let menu = bench.memory.menu.as_ref().expect("the timers are in there");
        assert_eq!(menu.dots().len(), 1);
    }

    #[test]
    fn pages_that_do_not_fit_are_in_a_menu() {
        let (state, mut bench) = (state(), Bench::new(440, 200));
        let page = |ui: &mut Ui| {
            let picked = show(ui, SHORT, None, &state, View::default());
            ui.overlays(Rect::new(0.0, 0.0, 440.0, 200.0));
            picked
        };
        // Two icons fit, so one page and the menu are shown.
        assert_eq!(bench.click(15.0 + TAB * 1.5, 18.0, page), None);
        assert!(bench.memory.menu.is_some());
        bench.paint(page);
        let down = Event::Key {
            key: Key::Down,
            held: Default::default(),
        };
        let enter = Event::Key {
            key: Key::Enter,
            held: Default::default(),
        };
        bench.send(down, page);
        bench.send(enter, page);
        assert_eq!(bench.send(Event::Left, page), Some(View::Page(Page::Shelf)));
    }
}
