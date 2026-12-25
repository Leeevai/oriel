//! The home page while nothing plays: the time, the date, and what comes next.

use super::{calendar, home};
use crate::{Id, Pointer, State, Ui, View, panel::Panel};
use chrono::{Datelike, TimeDelta, Timelike};
use oriel_core::{
    calendar::{Event, day_name, month_name},
    settings::{Idle, Page},
};
use oriel_draw::{Align, Color, Path, Point, Rect};
use std::f32::consts::TAU;

/// Height of the lines about something that comes next, and the space above them.
const NEXT: f32 = 30.0;
const ABOVE: f32 = 8.0;
/// The least width of what comes next beside the time.
const BESIDE: f32 = 130.0;

/// Draws the page. `side` is the height of artwork, which a clock with hands has too.
pub(super) fn draw(ui: &mut Ui, area: Rect, side: f32, state: &State, panel: &mut Panel) {
    let mut rest = area;
    let look = ui.look;
    // It grows with the page, like the artwork.
    let grown = (side / home::HEIGHT / look.room).max(0.7);
    let time = state.time;
    let date = format!("{} {}", time.day(), month_name(time.month()));
    let day = day_name(time.weekday());
    let has_hands = state.settings.player.idle == Idle::Hands && area.w > side + 90.0;
    let (title, size, below) = if has_hands {
        let face = rest.cut_left(side);
        rest.cut_left(18.0);
        clock_face(ui, face.centered(side, side), state);
        (day.to_string(), 24.0 * grown, date)
    } else {
        (state.clock(), 46.0 * grown, format!("{day}, {date}"))
    };
    let title_style = look.bold(size).digits();
    let below_style = look.dim(13.0 * grown.sqrt());
    let title_size = ui.canvas.measure(&title, &title_style, rest.w);
    let below_size = ui.canvas.measure(&below, &below_style, rest.w);
    let mut height = title_size.h + below_size.h;
    let events = coming(state);
    // What comes next is beside the time where there is room, or below it.
    let mut one = None;
    if !events.is_empty() {
        let width = title_size.w.max(below_size.w) + 34.0;
        if !has_hands && rest.w - width >= BESIDE {
            let mut column = rest;
            rest = column.cut_left(width);
            list(ui, column, &events, state, panel);
        } else if height + ABOVE + NEXT * look.room <= rest.h + 4.0 && rest.w > 90.0 {
            one = Some(first(&events, state));
            height += ABOVE + NEXT * look.room;
        }
    }
    let mut rows = rest.centered(rest.w, height);
    // Large digits begin a little further to the right than small letters.
    let row = rows.cut_top(title_size.h).shifted(-0.04 * size, 0.0);
    ui.changing_text("idle title", row, &title, &title_style, false);
    ui.text(rows.cut_top(below_size.h), &below, &below_style);
    if let Some(event) = one {
        rows.cut_top(ABOVE);
        entry(ui, rows, event, state, panel);
    }
    // Both the time and what is said about events are right for a minute.
    let left = 60.0 - f64::from(time.second()) - f64::from(time.nanosecond()) / 1e9;
    ui.redraw_at(ui.now() + left + 0.001, area);
}

/// What goes on now or begins within a day, the first one first.
pub(crate) fn coming(state: &State) -> Vec<&Event> {
    if !View::all(state).contains(&View::Page(Page::Calendar)) {
        return Vec::new();
    }
    let (now, today) = (state.time, state.time.date());
    let soon = now + TimeDelta::days(1);
    let days = state.agenda.days(today..soon.date() + TimeDelta::days(1));
    let events = days.into_iter().flat_map(|(day, events)| {
        // What takes several days counts on the first one.
        let begins = move |event: &&Event| event.start.date() == day || day == today;
        events.into_iter().filter(begins)
    });
    events
        .filter(|event| !event.all_day && !event.is_over(now) && event.start < soon)
        .collect()
}

/// The one that matters most: what begins within an hour, or else what goes on now.
fn first<'a>(events: &[&'a Event], state: &State) -> &'a Event {
    let hour = state.time + TimeDelta::hours(1);
    let near = |event: &&&Event| event.start > state.time && event.start <= hour;
    events.iter().find(near).unwrap_or(&events[0])
}

/// Draws as many events as there is room for, below each other.
fn list(ui: &mut Ui, area: Rect, events: &[&Event], state: &State, panel: &mut Panel) {
    let (row, gap) = (NEXT * ui.look.room, 9.0);
    let fitting = ((area.h + gap) / (row + gap)).floor().max(1.0) as usize;
    let shown = &events[..events.len().min(fitting)];
    let height = shown.len() as f32 * (row + gap) - gap;
    let mut rows = area.centered(area.w, height);
    for event in shown {
        entry(ui, rows.cut_top(row), event, state, panel);
        rows.cut_top(gap);
    }
}

/// Draws an event. A click leads to it in the calendar.
fn entry(ui: &mut Ui, area: Rect, event: &Event, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let (title_style, when_style) = (look.bold(12.0), look.dim(11.0));
    let title = match event.title.as_str() {
        "" => "Something begins",
        title => title,
    };
    let (when, soon) = calendar::when(event.start.date(), event, state);
    let widest = ui.canvas.measure(title, &title_style, area.w).w;
    let widest = widest.max(ui.canvas.measure(&when, &when_style, area.w).w);
    let place = Rect {
        w: (widest + 24.0).min(area.w),
        ..area
    };
    let id = Id::new(("event", &event.title, event.start));
    let response = ui.tile(id, place.inset_xy(-7.0, -3.0), 9.0);
    ui.point_with(&response, Pointer::Hand);
    let mut inside = place;
    let color = event.color.map(|[r, g, b]| Color::rgb(r, g, b));
    let bar = inside.cut_left(3.0).inset_xy(0.0, 1.0);
    let color = color.map_or(look.accent, |color| look.visible(color));
    ui.canvas.rounded(bar, 1.5, color);
    inside.cut_left(9.0);
    let half = inside.h / 2.0;
    ui.text(inside.cut_top(half), title, &title_style);
    let when_style = if soon {
        look.text(11.0).weight(600).align(Align::Left)
    } else {
        when_style
    };
    ui.text(inside, &when, &when_style.digits());
    if response.clicked {
        let (day, today) = (event.start.date(), state.time.date());
        panel.local.calendar.choose(day, today);
        panel.turn_to(ui, state, View::Page(Page::Calendar));
    }
}

/// Draws a clock with hands.
fn clock_face(ui: &mut Ui, area: Rect, state: &State) {
    let look = ui.look;
    let middle = area.center();
    let radius = area.w.min(area.h) / 2.0 - 1.0;
    ui.canvas.circle(middle, radius, look.fill);
    for hour in 0..12 {
        let quarter = hour % 3 == 0;
        let (from, width, color) = if quarter {
            (0.8, 2.4, look.text.faded(0.85))
        } else {
            (0.86, 1.6, look.faint)
        };
        let turn = hour as f32 / 12.0;
        line(ui, middle, turn, radius * from, radius * 0.9, width, color);
    }
    let seconds = state.time.num_seconds_from_midnight();
    let minutes = seconds as f32 / 60.0;
    let hour = (minutes / 720.0).fract();
    let minute = (minutes / 60.0).fract();
    line(ui, middle, hour, 0.0, radius * 0.5, 5.0, look.text);
    line(ui, middle, minute, 0.0, radius * 0.74, 3.4, look.text);
    // The hand for the seconds takes a short step for each.
    let at = seconds as f32;
    let at = ui.ease_from(Id::new("seconds"), at, at, 0.18, area);
    let turn = (at / 60.0).fract();
    line(
        ui,
        middle,
        turn,
        -radius * 0.16,
        radius * 0.8,
        1.6,
        look.accent,
    );
    ui.canvas.circle(middle, 3.6, look.accent);
    ui.canvas.circle(middle, 1.4, look.background);
    let left = 1000 - state.unix % 1000;
    ui.redraw_at(ui.now() + left as f64 / 1000.0 + 0.001, area);
}

/// Draws a line from the middle of a clock to its edge. `turn` is where it points
/// to: 0 is at the top, and 0.25 at the right.
fn line(ui: &mut Ui, middle: Point, turn: f32, from: f32, to: f32, width: f32, color: Color) {
    let (sin, cos) = (turn * TAU).sin_cos();
    let at = |far: f32| Point::new(middle.x + sin * far, middle.y - cos * far);
    let mut path = Path::new();
    path.move_to(at(from));
    path.line_to(at(to));
    ui.canvas.stroke_path(&path, width, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use chrono::{NaiveDate, NaiveDateTime};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 360.0, 112.0);

    /// Something that begins after some hours, on a Friday at ten o'clock.
    fn before(hours: i64) -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let day = NaiveDate::from_ymd_opt(2026, 9, 4).unwrap();
        let start: NaiveDateTime = day.and_hms_opt(10, 0, 0).unwrap();
        state.time = start;
        let event = Event {
            title: "Lunch".into(),
            start: start + TimeDelta::hours(hours),
            end: start + TimeDelta::hours(hours + 1),
            all_day: false,
            place: String::new(),
            link: String::new(),
            color: None,
        };
        state.agenda.set("Mine", vec![event]);
        let panel = Panel::new(&state);
        (state, panel)
    }

    #[test]
    fn what_comes_next_leads_to_the_calendar() {
        let (state, mut panel) = before(3);
        let mut bench = Bench::new(360, 112);
        // There is room for it beside the time.
        bench.click(230.0, 56.0, |ui| {
            draw(ui, AREA, 112.0, &state, &mut panel);
        });
        assert_eq!(panel.view, View::Page(Page::Calendar));
    }

    #[test]
    fn only_what_is_soon_comes_next() {
        assert_eq!(coming(&before(3).0).len(), 1);
        assert_eq!(coming(&before(23).0).len(), 1);
        assert_eq!(coming(&before(0).0).len(), 1, "it goes on");
        assert!(coming(&before(-1).0).is_empty(), "it is over");
        assert!(coming(&before(30).0).is_empty());
        let (mut state, _) = before(3);
        state.settings.calendar.enabled = false;
        assert!(coming(&state).is_empty());
    }

    #[test]
    fn what_begins_soon_matters_more_than_what_goes_on() {
        let (mut state, _) = before(0);
        let (mut later, _) = before(1);
        let days = later
            .agenda
            .days(state.time.date()..state.time.date() + TimeDelta::days(1));
        let next = days[0].1[0].clone();
        state.agenda.set("Other", vec![next.clone()]);
        assert_eq!(first(&coming(&state), &state), &next);
        later.time += TimeDelta::minutes(-30);
        let events = coming(&later);
        assert_eq!(first(&events, &later), events[0]);
    }
}
