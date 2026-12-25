//! The row at the top of the open panel.

use crate::{
    Id, State, Ui, View,
    pages::{self, Local},
    spoken::Kind,
};
use oriel_core::{keys::Chord, stats::BatteryInfo};
use oriel_draw::{Align, Icon, Point, Rect, TextStyle};

/// Width of an icon with the space around it.
const TAB: f32 = 32.0;
/// The size of the light behind the icon of the current page.
const PILL: (f32, f32) = (30.0, 24.0);

/// What a screen reader says about the dot.
pub(crate) const WAITS: &str = "Something is over";

/// Draws the row around the real notch, if there is one. Returns what to show
/// instead of `current`.
pub(crate) fn draw(
    ui: &mut Ui,
    area: Rect,
    notch: Option<Rect>,
    state: &State,
    current: View,
    local: &mut Local,
) -> Option<View> {
    let (mut left, mut right) = sides(area, notch);
    let views = View::all(state);
    let (settings, others) = views.split_last()?;
    let mut picked = None;
    // The settings are apart, at the other end.
    let corner = right.cut_right(PILL.0);
    right.cut_right(6.0);
    if let Some(info) = state
        .battery
        .as_ref()
        .filter(|_| state.settings.panel.show_battery)
    {
        let place = right.cut_right(29.0).centered(29.0, 14.0);
        battery(ui, place, info);
        right.cut_right(9.0);
    }
    if state.settings.panel.show_clock {
        let time = state.clock();
        let style = ui.look.bold(12.0).digits();
        let width = ui.canvas.measure(&time, &style, right.w).w + 2.0;
        ui.text(right.cut_right(width), &time, &style);
        // Paint again when the minute is over.
        let left = 60.0 - f64::from(state.time.second());
        ui.redraw_at(ui.now() + left, area);
    }
    if notch.is_none() {
        // The icons may take all that the other side does not need.
        left.w = (right.right() - 8.0 - left.x).max(0.0);
    }
    right.cut_right(3.0);
    let places = places(left, notch.map(|_| right), others.len());
    let (shown, hidden) = split(others, places.len(), current);
    let chosen = hidden.iter().position(|view| *view == current);
    let at = shown.iter().position(|view| *view == current);
    let at = at.or(chosen.map(|_| shown.len()));
    pill(ui, area, at.and_then(|at| places.get(at)).copied());
    let entered = ui.enter(Id::new("pages"), Kind::Tabs, "Pages", area);
    for (view, place) in shown.iter().zip(&places) {
        let there = ui.ease_bool(seen(*view), true, *place);
        ui.faded(there, |ui| {
            if tab(ui, *place, *view, current) {
                picked = Some(*view);
            }
            dot(ui, *place, id(*view), view.calls(state));
        });
    }
    // What was in the last place before fades into what is there now.
    if let Some(place) = shown.len().checked_sub(1).map(|last| places[last]) {
        for view in &hidden {
            let there = ui.ease_bool(seen(*view), false, place);
            if there > 0.0 {
                let color = ui.look.symbol.faded(there);
                let icon = place.centered(16.0, 16.0);
                ui.canvas.icon(icon, view.icon(), ui.look.icons, color);
            }
        }
    }
    if let Some(place) = places.last().filter(|_| !hidden.is_empty()) {
        let id = Id::new("more pages");
        let place = place.centered(place.w, 26.0);
        let calls = hidden
            .iter()
            .enumerate()
            .filter(|(_, view)| view.calls(state));
        let calling: Vec<_> = calls.map(|(at, _)| at).collect();
        let on = chosen.is_some();
        let response = ui.icon_button(id, place, Icon::DotsThree, 16.0, on);
        ui.tip(&response, place, "More pages");
        if response.clicked {
            let mut names: Vec<_> = hidden.iter().map(|view| view.name()).collect();
            let mut icons: Vec<_> = hidden.iter().map(|view| view.icon()).collect();
            let keys = hidden.iter().map(|view| keys(&views, *view));
            names.push("Choose pages…");
            icons.push(Icon::SlidersHorizontal);
            // Close to the icon, because there is not much room below a low page.
            ui.open_menu(id, place.centered(TAB, 18.0), &names, chosen)
                .with_icons(icons)
                .with_keys(keys.collect())
                .with_dots(calling.clone())
                .line_after(hidden.len());
        }
        dot(ui, place, Id::new(id), !calling.is_empty());
        if let Some(at) = ui.picked(id) {
            picked = hidden.get(at).copied().or_else(|| {
                pages::settings::show(local, "panel.pages");
                Some(*settings)
            });
        }
    }
    // Last, because Tab goes from one to the next as they are drawn.
    let lit = ui.ease_bool(Id::new("settings lit"), current == *settings, corner);
    if lit > 0.0 {
        let color = ui.look.text.faded(0.14 * lit);
        ui.canvas
            .rounded(corner.centered(PILL.0, PILL.1), 9.0, color);
    }
    if tab(ui, corner, *settings, current) {
        // The same icon leads back.
        picked = Some(if current == *settings {
            views[0]
        } else {
            *settings
        });
    }
    ui.leave(entered);
    picked
}

/// The pages that have an icon in a row with so many places, and those in the menu. The
/// open one always has an icon: the last one, if it would be in the menu.
fn split(pages: &[View], places: usize, current: View) -> (Vec<View>, Vec<View>) {
    if pages.len() <= places {
        return (pages.to_vec(), Vec::new());
    }
    // The last place is that of the menu.
    let (shown, hidden) = pages.split_at(places.saturating_sub(1));
    let (mut shown, mut hidden) = (shown.to_vec(), hidden.to_vec());
    let open = hidden.iter().position(|view| *view == current);
    if let Some((last, open)) = shown.last_mut().zip(open) {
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

/// Remembers how far the icon of a view can be seen.
fn seen(view: View) -> Id {
    Id::new(("seen in the row", view))
}

/// The parts of the row that nothing hides.
fn sides(area: Rect, notch: Option<Rect>) -> (Rect, Rect) {
    let (left, right) = match notch {
        Some(notch) => (notch.x - 6.0, notch.right() + 6.0),
        None => (area.center().x, area.center().x),
    };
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
/// `at` is where the page is in the row, if it is there.
fn pill(ui: &mut Ui, row: Rect, at: Option<Rect>) {
    let area = row.centered(row.w, PILL.1);
    let id = Id::new("pill");
    let lit = ui.ease_bool(id, at.is_some(), area);
    let Some(at) = at else {
        return;
    };
    let to = at.center().x - row.x;
    let x = ui.ease_from(id.part("place"), to, to, 0.26, area);
    let light = Rect {
        x: row.x + x - PILL.0 / 2.0,
        w: PILL.0,
        ..area
    };
    let color = ui.look.text.faded(0.14 * lit);
    ui.exactly(|ui| ui.canvas.rounded(light, 9.0, color));
}

/// The icon of a view.
pub(crate) fn id(view: View) -> Id {
    Id::new(("tab", view))
}

/// Draws the icon of a view. Returns whether it was clicked.
fn tab(ui: &mut Ui, area: Rect, view: View, current: View) -> bool {
    let place = area.centered(area.w, 26.0);
    let response = ui.icon_button(("tab", view), place, view.icon(), 16.0, view == current);
    ui.tip(&response, place, view.name());
    let open = Some(view == current);
    ui.about(id(view), |part| (part.kind, part.on) = (Kind::Tab, open));
    response.clicked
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
    use oriel_core::{
        settings::{Page, Settings},
        timers::{Command, Plan},
    };
    use oriel_draw::Size;

    const ROW: Rect = Rect::new(20.0, 0.0, 400.0, 36.0);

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
        draw(ui, row, notch, state, current, &mut Local::default())
    }

    #[test]
    fn icons_lead_to_their_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let home = View::Page(Page::Home);
        let mut click =
            |x: f32, current| bench.click(x, 18.0, |ui| show(ui, ROW, None, &state, current));
        assert_eq!(click(22.0 + TAB, home), Some(View::Page(Page::Shelf)));
        assert_eq!(click(ROW.right() - 8.0, home), Some(View::Settings));
        assert_eq!(
            click(ROW.right() - 8.0, View::Settings),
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
                    show(ui, ROW, None, &state, View::default())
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
        let last = ROW.x + TAB * (count as f32 - 0.5);
        assert!(last > ROW.center().x || count < 7);
        let page = |ui: &mut Ui| show(ui, ROW, None, &state, View::default());
        let expected = View::all(&state)[count - 1];
        assert_eq!(bench.click(last, 18.0, page), Some(expected));
    }

    #[test]
    fn nothing_is_behind_the_notch() {
        let notch = Rect::new(120.0, 0.0, 200.0, 32.0);
        let (left, right) = sides(ROW, Some(notch));
        assert!(left.right() < notch.x && right.x > notch.right());
        assert_eq!(right.right(), ROW.right());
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

    #[test]
    fn icons_go_on_beside_a_notch() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let notch = Some(Rect::new(90.0, 0.0, 200.0, 32.0));
        let page = |ui: &mut Ui| show(ui, ROW, notch, &state, View::default());
        let stats = Some(View::Page(Page::Stats));
        // The last one is next to the settings.
        let last = ROW.right() - PILL.0 - 9.0 - TAB / 2.0;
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
                let (shown, hidden) = split(&pages, places, *current);
                assert!(shown.contains(current));
                assert_eq!(shown.len() + usize::from(!hidden.is_empty()), places);
                let mut all = [shown, hidden].concat();
                all.sort_by_key(|view| pages.iter().position(|page| page == view));
                assert_eq!(all, pages, "none is missing, and none is there twice");
            }
        }
        let (shown, hidden) = split(&pages, 4, pages[6]);
        assert_eq!(shown, [pages[0], pages[1], pages[6]]);
        assert_eq!(hidden[..3], [pages[2], pages[3], pages[4]]);
        // The settings have an icon of their own.
        assert_eq!(split(&pages, 4, View::Settings).0, pages[..3]);
        assert_eq!(split(&pages, 0, pages[1]).1, pages);
    }

    #[test]
    fn the_menu_leads_to_the_choice_of_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 200));
        let notch = Some(Rect::new(100.0, 0.0, 280.0, 32.0));
        let mut local = Local::default();
        let mut page = |ui: &mut Ui| {
            let picked = draw(ui, ROW, notch, &state, View::default(), &mut local);
            ui.overlays(Rect::new(0.0, 0.0, 440.0, 200.0));
            picked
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
        let notch = Some(Rect::new(100.0, 0.0, 280.0, 32.0));
        let page = |ui: &mut Ui| {
            let picked = show(ui, ROW, notch, &state, View::default());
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
