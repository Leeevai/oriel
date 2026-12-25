//! The row at the top of the open panel.

use crate::{Id, State, Ui, View, spoken::Kind};
use oriel_core::stats::BatteryInfo;
use oriel_draw::{Align, Icon, Point, Rect, TextStyle};

/// Width of an icon with the space around it.
const TAB: f32 = 32.0;
/// The size of the light behind the icon of the current page.
const PILL: (f32, f32) = (30.0, 24.0);

/// Draws the row around the real notch, if there is one. Returns what to show
/// instead of `current`.
pub(crate) fn draw(
    ui: &mut Ui,
    area: Rect,
    notch: Option<Rect>,
    state: &State,
    current: View,
) -> Option<View> {
    let (mut left, mut right) = sides(area, notch);
    let views = View::all(state);
    let (settings, pages) = views.split_last()?;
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
    let places = places(left, notch.map(|_| right), pages.len());
    // What does not fit is in a menu, in the last place.
    let shown = if pages.len() > places.len() {
        places.len().saturating_sub(1)
    } else {
        pages.len()
    };
    let (shown, hidden) = pages.split_at(shown);
    let chosen = hidden.iter().position(|view| *view == current);
    let at = shown.iter().position(|view| *view == current);
    let at = at.or(chosen.map(|_| shown.len()));
    pill(ui, area, at.and_then(|at| places.get(at)).copied());
    let entered = ui.enter(Id::new("pages"), Kind::Tabs, "Pages", area);
    for (view, place) in shown.iter().zip(&places) {
        let place = *place;
        if tab(ui, place, *view, current) {
            picked = Some(*view);
        }
        if view.calls(state) {
            let id = Id::new(("tab", view));
            ui.about(id, |part| part.more = "Something is over".into());
            let at = Point::new(place.center().x + 8.0, place.center().y - 7.0);
            ui.canvas.circle(at, 2.75, ui.look.warning);
        }
    }
    if let Some(place) = places.last().filter(|_| !hidden.is_empty()) {
        let id = Id::new("more pages");
        let place = *place;
        let dots = ui.icon_button(id, place, Icon::DotsThree, 16.0, chosen.is_some());
        ui.label(&dots, "More pages");
        if dots.clicked {
            let names: Vec<_> = hidden.iter().map(|view| view.name()).collect();
            ui.open_menu(id, place.centered(TAB, 24.0), &names, chosen);
        }
        picked = ui.picked(id).map(|at| hidden[at]).or(picked);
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
    let fitting = |side: Rect| (side.w / TAB) as usize;
    // The first one is in line with everything below.
    let left = Rect {
        x: left.x - (TAB - PILL.0) / 2.0,
        ..left
    };
    let tab = |x: f32| Rect { x, w: TAB, ..left };
    let first = fitting(left).min(count);
    let mut places: Vec<_> = (0..first).map(|at| tab(left.x + at as f32 * TAB)).collect();
    if let Some(right) = right {
        let others = fitting(right).min(count - first);
        let start = right.right() - others as f32 * TAB;
        places.extend((0..others).map(|at| tab(start + at as f32 * TAB)));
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
    let to = at.x - row.x;
    let x = ui.ease_from(id.part("place"), to, to, 0.26, area);
    let light = Rect {
        x: row.x + x + (TAB - PILL.0) / 2.0,
        w: PILL.0,
        ..area
    };
    let color = ui.look.text.faded(0.14 * lit);
    ui.exactly(|ui| ui.canvas.rounded(light, 9.0, color));
}

/// Draws the icon of a view. Returns whether it was clicked.
fn tab(ui: &mut Ui, area: Rect, view: View, current: View) -> bool {
    let place = area.centered(area.w, 26.0);
    let response = ui.icon_button(("tab", view), place, view.icon(), 16.0, view == current);
    ui.tip(&response, place, view.name());
    let open = Some(view == current);
    ui.about(Id::new(("tab", view)), |part| {
        (part.kind, part.on) = (Kind::Tab, open)
    });
    response.clicked
}

/// What there is to say about a battery.
fn words(info: &BatteryInfo) -> String {
    let plugged = info.state.plugged_in() == Some(true);
    let more = if plugged { ", plugged in" } else { "" };
    format!("Battery {:.0}%{more}", info.percent)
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
    use oriel_core::settings::{Page, Settings};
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

    #[test]
    fn icons_lead_to_their_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let home = View::Page(Page::Home);
        let mut click =
            |x: f32, current| bench.click(x, 18.0, |ui| draw(ui, ROW, None, &state, current));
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
                    draw(ui, ROW, None, &state, View::default())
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
        let page = |ui: &mut Ui| draw(ui, ROW, None, &state, View::default());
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
    fn icons_go_on_beside_a_notch() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let notch = Some(Rect::new(90.0, 0.0, 200.0, 32.0));
        let page = |ui: &mut Ui| draw(ui, ROW, notch, &state, View::default());
        let stats = Some(View::Page(Page::Stats));
        // The last one is next to the settings.
        let last = ROW.right() - PILL.0 - 9.0 - TAB / 2.0;
        assert_eq!(bench.click(last, 18.0, page), stats);
        let clipboard = Some(View::Page(Page::Clipboard));
        assert_eq!(bench.click(last - TAB, 18.0, page), clipboard);
        assert_eq!(bench.click(200.0, 18.0, page), None, "that is the notch");
    }

    #[test]
    fn pages_that_do_not_fit_are_in_a_menu() {
        let (state, mut bench) = (state(), Bench::new(440, 200));
        let notch = Some(Rect::new(100.0, 0.0, 280.0, 32.0));
        let page = |ui: &mut Ui| {
            let picked = draw(ui, ROW, notch, &state, View::default());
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
