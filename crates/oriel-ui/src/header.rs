//! The row at the top of the open panel.

use crate::{Id, State, Ui, View};
use chrono::Timelike;
use oriel_core::stats::{BatteryInfo, BatteryState};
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
    right.cut_right(6.0);
    if let Some(info) = state
        .battery
        .as_ref()
        .filter(|_| state.settings.panel.show_battery)
    {
        battery(ui, right.cut_right(29.0).centered(29.0, 14.0), info);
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
    // What does not fit is in a menu.
    let mut left = Rect {
        x: left.x - (TAB - PILL.0) / 2.0,
        ..left
    };
    let fitting = (left.w / TAB) as usize;
    let shown = if pages.len() > fitting {
        fitting.saturating_sub(1)
    } else {
        pages.len()
    };
    let (shown, hidden) = pages.split_at(shown);
    let chosen = hidden.iter().position(|view| *view == current);
    let at = shown.iter().position(|view| *view == current);
    pill(ui, left, at.or(chosen.map(|_| shown.len())));
    for view in shown {
        let place = left.cut_left(TAB);
        if tab(ui, place, *view, current) {
            picked = Some(*view);
        }
        if view.calls(state) {
            let at = Point::new(place.center().x + 8.0, place.center().y - 7.0);
            ui.canvas.circle(at, 2.75, ui.look.warning);
        }
    }
    if !hidden.is_empty() {
        let id = Id::new("more pages");
        let place = left.cut_left(TAB);
        if ui
            .icon_button(id, place, Icon::DotsThree, 16.0, chosen.is_some())
            .clicked
        {
            let names: Vec<_> = hidden.iter().map(|view| view.name()).collect();
            ui.open_menu(id, place.centered(TAB, 24.0), &names, chosen);
        }
        picked = ui.picked(id).map(|at| hidden[at]).or(picked);
    }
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

/// Draws the light behind the current page, which slides from one to the next.
/// `at` is the place of the page in the row, if it is there.
fn pill(ui: &mut Ui, row: Rect, at: Option<usize>) {
    let area = row.centered(row.w, PILL.1);
    let id = Id::new("pill");
    let lit = ui.ease_bool(id, at.is_some(), area);
    let Some(at) = at else {
        return;
    };
    let place = ui.ease_from(id.part("place"), at as f32, at as f32, 0.26, area);
    let light = Rect {
        x: area.x + place * TAB + (TAB - PILL.0) / 2.0,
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
    response.clicked
}

/// Draws a battery with the charge in it.
fn battery(ui: &mut Ui, area: Rect, info: &BatteryInfo) {
    let look = ui.look;
    let mut body = area;
    let cap = body.cut_right(3.0);
    ui.canvas.rounded(cap.centered(2.0, 5.0), 1.0, look.dim);
    body.w -= 0.5;
    let charging = matches!(info.state, BatteryState::Charging | BatteryState::Full);
    let color = if charging {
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
    // Parts of the number are on the charge and parts are not.
    let text = format!("{:.0}", info.percent);
    let style = look.bold(10.0).align(Align::Center);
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
    use crate::{Event, Key, Screen, bench::Bench};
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
    fn pages_that_do_not_fit_are_in_a_menu() {
        let (state, mut bench) = (state(), Bench::new(440, 200));
        let notch = Some(Rect::new(100.0, 0.0, 240.0, 32.0));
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
