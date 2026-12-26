//! A month at a glance, and what happens on its days.

use super::settings;
use crate::{
    Action, Event as Input, Id, Key, Pointer, State, Ui, View, panel::Panel, spoken::Kind,
    widgets::Tone,
};
use jiff::{ToSpan, civil::Date};
use oriel_core::calendar::{self, Access, Event, SHOWN_WEEKS};
use oriel_draw::{Align, Color, Icon, Rect, TextStyle};

const HEIGHT: f32 = 212.0;
/// The width that the month and the list need beside each other.
const BESIDE: f32 = 340.0;
/// Height of the page with the list below the month, the share of it that the month takes,
/// and the least height of its rows.
const STACKED: f32 = 296.0;
const SHARE: f32 = 0.6;
const LEAST: f32 = 20.0;
/// Height of what is above the days: the name of the month, and those of the days.
const NAME: f32 = 24.0;
const NAMES: f32 = 17.0;
/// How many days the list goes on after the chosen one.
const AHEAD: i32 = 45;
/// How many events are listed at most.
const MOST: usize = 80;
/// How long a month takes to slide away, in seconds.
const SLIDE: f32 = 0.26;
/// How long before a call its button is there, in minutes.
const SOON: i64 = 10;
/// How much the number of a day is above the middle, for the points below it, and the size
/// of those.
const RAISED: f32 = 1.5;
const POINT: f32 = 3.0;
const BUTTON: f32 = 28.0;
const LINK: &str = "Add a link";
/// The page in the settings of macOS where people say who can see their calendar.
const PRIVACY: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars";

/// What is shown. Without a choice, it follows the day it is.
#[derive(Default)]
pub(crate) struct Shown {
    /// The first day of the month.
    month: Option<Date>,
    day: Option<Date>,
    /// Whether what is over today is listed too.
    earlier: bool,
}

impl Shown {
    /// Chooses a day, and turns to its month.
    pub fn choose(&mut self, day: Date, today: Date) {
        self.day = (day != today).then_some(day);
        self.show_month(day, today);
    }

    fn show_month(&mut self, day: Date, today: Date) {
        let month = day.first_of_month();
        self.month = (month != today.first_of_month()).then_some(month);
    }
}

/// How many months `day` is after `today`.
fn months_after(day: Date, today: Date) -> i32 {
    let months = |day: Date| i32::from(day.year()) * 12 + i32::from(day.month());
    months(day) - months(today)
}

/// The first day of another month, some months later or earlier.
fn turned(month: Date, by: i32) -> Date {
    month.first_of_month().saturating_add(by.months())
}

pub(crate) fn height(state: &State) -> f32 {
    if is_stacked(state) { STACKED } else { HEIGHT }
}

/// Whether the list is below the month, because there is no room beside it.
fn is_stacked(state: &State) -> bool {
    let settings = &state.settings;
    let width = settings.panel.width - 2.0 * settings.appearance.padding;
    // The month is as wide with small text.
    width.min(super::width(state)) < BESIDE
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let today = state.time.date();
    press_keys(ui, &mut panel.local.calendar, today);
    let whole = area;
    let place = if is_stacked(state) {
        let least = NAME + NAMES + SHOWN_WEEKS as f32 * LEAST * ui.look.room;
        let place = area.cut_top((area.h * SHARE).max(least));
        area.cut_top(6.0);
        place
    } else {
        let place = area.cut_left((area.w * 0.42).clamp(168.0, 232.0));
        area.cut_left(16.0);
        place
    };
    month(ui, place, state, &mut panel.local.calendar, today);
    if state.agenda.is_known() {
        agenda(ui, area, state, panel, today);
    } else {
        connect(ui, area, state, panel);
    }
    // At midnight, it is another day.
    let passed = state.time.duration_since(state.time.start_of_day());
    ui.redraw_at(ui.now() + 86_400.5 - passed.as_secs_f64(), whole);
}

fn press_keys(ui: &mut Ui, shown: &mut Shown, today: Date) {
    let Some(Input::Key { key, held }) = ui.event else {
        return;
    };
    let day = shown.day.unwrap_or(today);
    let to = match key {
        _ if held.shortcut() => return,
        Key::Left => day.saturating_sub(1.day()),
        Key::Right => day.saturating_add(1.day()),
        Key::Up => day.saturating_sub(1.week()),
        Key::Down => day.saturating_add(1.week()),
        Key::PageUp => day.saturating_sub(1.month()),
        Key::PageDown => day.saturating_add(1.month()),
        Key::Home => today,
        _ => return,
    };
    ui.event = None;
    shown.choose(to, today);
    ui.redraw_everything();
}

/// The month with its name and the arrows to the next one.
fn month(ui: &mut Ui, mut area: Rect, state: &State, shown: &mut Shown, today: Date) {
    let look = ui.look;
    let first = shown.month.unwrap_or(today.first_of_month());
    let mut top = area.cut_top(NAME);
    let arrows = [
        (Icon::CaretRight, "Next month", 1),
        (Icon::CaretLeft, "Last month", -1),
    ];
    for (icon, tip, by) in arrows {
        let place = top.cut_right(24.0);
        let response = ui.icon_button(tip, place, icon, 13.0, false);
        ui.tip(&response, place, tip);
        if response.clicked {
            shown.show_month(turned(first, by), today);
            ui.redraw_everything();
        }
    }
    let away = shown.month.is_some() || shown.day.is_some();
    let place = top.cut_right(24.0);
    let seen = ui.ease_bool(Id::new("away"), away, place);
    if seen > 0.0 {
        ui.faded(seen, |ui| {
            let response = ui.icon_button("today", place, Icon::ArrowCounterClockwise, 13.0, false);
            ui.tip(&response, place, "Back to today");
            if response.clicked && away {
                *shown = Shown::default();
                ui.redraw_everything();
            }
        });
    }
    top.cut_left(6.0);
    let style = look.bold(13.5).digits();
    let month = calendar::month_name(first.month());
    let mut name = format!("{month} {}", first.year());
    if ui.canvas.measure(&name, &style, f32::MAX).w > top.w {
        // The year can be done without.
        name = month.into();
    }
    ui.changing_text("month", top, &name, &style, false);

    let mut names = area.cut_top(NAMES);
    let numbered = state.settings.calendar.week_numbers;
    if numbered {
        names.cut_left(22.0);
    }
    let style = TextStyle {
        color: look.faint,
        ..look.text(10.0).align(Align::Center)
    };
    let mut day = state.week_start();
    for place in names.columns(7, 0.0) {
        ui.silent(|ui| ui.text(place, &calendar::day_name(day)[..2], &style));
        day = day.next();
    }

    // Months slide past each other, however many there are on the way.
    let target = months_after(first, today);
    let at = ui.ease_from(
        Id::new("month at"),
        target as f32,
        target as f32,
        SLIDE,
        area,
    );
    ui.clipped(area, |ui| {
        for step in at.floor() as i32..=at.ceil() as i32 {
            let apart = step as f32 - at;
            let place = area.shifted(apart * (area.w + 10.0), 0.0);
            let live = step == target;
            ui.exactly(|ui| {
                ui.faded(1.0 - apart.abs().min(1.0), |ui| {
                    let id = Id::new("days");
                    ui.group(id, Kind::Choices, &name, place, |ui| {
                        grid(ui, place, turned(today, step), state, shown, live);
                    });
                });
            });
        }
    });
}

/// The days of one month. Only one that is `live` listens to the pointer.
fn grid(ui: &mut Ui, mut area: Rect, month: Date, state: &State, shown: &mut Shown, live: bool) {
    let look = ui.look;
    let today = state.time.date();
    let first = calendar::first_shown(month, state.week_start());
    let height = area.h / SHOWN_WEEKS as f32;
    let row = |area: Rect, week: usize| Rect {
        y: area.y + height * week as f32,
        h: height,
        ..area
    };
    if state.settings.calendar.week_numbers {
        let column = area.cut_left(22.0);
        let style = TextStyle {
            color: look.faint,
            ..look.text(9.5).digits().align(Align::Center)
        };
        for week in 0..SHOWN_WEEKS {
            let start = first.saturating_add((week as i32).weeks());
            let number = calendar::week_number(start);
            let place = row(column, week);
            ui.silent(|ui| ui.text(place, &number.to_string(), &style));
        }
    }
    let width = area.w / 7.0;
    let place = |day: Date| {
        let after = (day - first).get_days();
        let week = usize::try_from(after / 7).ok()?;
        (after >= 0 && week < SHOWN_WEEKS).then(|| Rect {
            x: area.x + width * (after % 7) as f32,
            w: width,
            ..row(area, week)
        })
    };
    let around = |cell: Rect| cell.centered(26.0_f32.min(width - 2.0), height.min(26.0) - 1.0);
    let chosen = shown.day.unwrap_or(today);
    if let Some(cell) = place(chosen).filter(|_| live) {
        // The light glides from day to day.
        let to = around(cell);
        let id = Id::new("day light");
        let x = ui.ease(id.part("x"), to.x - area.x, area);
        let y = ui.ease(id.part("y"), to.y - area.y, area);
        let light = Rect::new(area.x + x, area.y + y, to.w, to.h);
        ui.canvas.rounded(light, 8.0, look.fill_strong);
    }
    // Two digits take 1.25 times the size, and numbers should not touch each other.
    let size = look.text(12.0).size.min((width - 7.0) / 1.25);
    let last = first.saturating_add((SHOWN_WEEKS as i32).weeks());
    let busy = if ui.is_painting() || ui.describes() {
        state.agenda.days(first..last)
    } else {
        Vec::new()
    };
    for day in first.series(1.day()).take(SHOWN_WEEKS * 7) {
        let Some(cell) = place(day) else {
            continue;
        };
        if live {
            let id = Id::new(("day", day));
            let response = ui.interact(id, cell);
            ui.point_with(&response, Pointer::Hand);
            let lit = ui.ease_bool(id, response.hovered && day != chosen, cell);
            if lit > 0.0 {
                ui.canvas.rounded(around(cell), 8.0, look.fill.faded(lit));
            }
            if ui.sees(cell) {
                ui.describe(id, Kind::Choice, cell);
                ui.about(id, |part| {
                    part.on = Some(day == chosen);
                    part.name = called(day, state, &busy);
                });
            }
            if response.clicked || ui.wants_press(id) {
                shown.choose(day, today);
                ui.redraw_everything();
            }
        }
        if !ui.sees(cell) {
            continue;
        }
        let style = if day == today {
            TextStyle {
                color: look.accent,
                ..look.bold(12.0).weight(700)
            }
        } else if day.month() == month.month() {
            look.text(12.0)
        } else {
            TextStyle {
                color: look.faint,
                ..look.text(12.0)
            }
        };
        let events = busy.iter().find(|(date, _)| *date == day);
        let events = events.map_or(&[][..], |(_, events)| events.as_slice());
        let style = TextStyle { size, ..style }.digits().align(Align::Center);
        // There is always room for the points, so that all numbers are in line.
        ui.text(cell.shifted(0.0, -RAISED), &day.day().to_string(), &style);
        let outside = if day.month() == month.month() {
            1.0
        } else {
            0.4
        };
        // Digits are not as high as the size of the text. The points belong to those above
        // them, so they have to be much closer to them than to the next ones.
        let digits = size * 0.73;
        let above = (height - digits - POINT) * 0.25;
        let below = digits / 2.0 - RAISED + above.clamp(1.0, 3.6);
        let row = Rect {
            y: cell.center().y + below,
            h: POINT,
            ..cell
        };
        dots(ui, row, events, outside);
    }
}

/// What a day is called, with how much happens on it.
fn called(day: Date, state: &State, busy: &[(Date, Vec<&Event>)]) -> String {
    let (weekday, today) = (calendar::day_name(day.weekday()), state.time.date());
    let date = calendar::short_date(day, today, state.region());
    let mut words = format!("{weekday}, {date}");
    if day == today {
        words += ", today";
    }
    let events = busy.iter().find(|(date, _)| *date == day);
    match events.map_or(0, |(_, events)| events.len()) {
        0 => {}
        1 => words += ", 1 event",
        count => words += &format!(", {count} events"),
    }
    words
}

/// Points in the colours of what happens on a day, three at most, in the middle of a row.
fn dots(ui: &mut Ui, row: Rect, events: &[&Event], opacity: f32) {
    let mut colors: Vec<Color> = Vec::new();
    for event in events {
        let color = color_of(ui, event);
        if !colors.contains(&color) {
            colors.push(color);
        }
    }
    colors.truncate(3);
    let gap = 1.5;
    let row = row.centered(colors.len() as f32 * (POINT + gap) - gap, POINT);
    for (place, color) in row.columns(colors.len().max(1), gap).zip(colors) {
        ui.canvas.rounded(place, POINT / 2.0, color.faded(opacity));
    }
}

/// The colour of an event, light or dark enough to be seen.
fn color_of(ui: &Ui, event: &Event) -> Color {
    let look = ui.look;
    event
        .color
        .map_or(look.accent, |[r, g, b]| look.visible(Color::rgb(r, g, b)))
}

/// One line of the list.
enum Line<'a> {
    Day(Date),
    /// Nothing happens on the chosen day.
    Nothing,
    /// So many things are over today.
    Earlier(usize),
    Event(Date, &'a Event),
}

impl Line<'_> {
    fn height(&self) -> f32 {
        match self {
            Self::Day(_) | Self::Nothing | Self::Earlier(_) => 24.0,
            Self::Event(_, event) if event.all_day => 27.0,
            Self::Event(..) => 41.0,
        }
    }
}

/// What happens on the chosen day, and on those after it.
fn agenda(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel, today: Date) {
    lost(ui, &mut area, state, panel);
    let chosen = panel.local.calendar.day.unwrap_or(today);
    let days = chosen..chosen.saturating_add(AHEAD.days());
    let days = state.agenda.days(days);
    let lines = list(&days, chosen, state, panel.local.calendar.earlier);
    let height: f32 = lines.iter().map(Line::height).sum();
    let id = Id::new(("agenda", chosen));
    let seen = ui.ease_from(id, 0.0, 1.0, 0.2, area);
    ui.faded(seen, |ui| {
        ui.scroll(id.part("list"), area, height, |ui, full| {
            let mut top = full.y;
            for line in &lines {
                let place = Rect {
                    y: top,
                    h: line.height(),
                    ..full
                };
                top += place.h;
                if ui.sees(place) {
                    draw_line(ui, place, line, state, panel, today);
                }
            }
        });
    });
    // Times such as "in 12 min" change with every minute.
    let left = 60.0 - f64::from(state.time.second());
    ui.redraw_at(ui.now() + left + 0.1, area);
}

/// What the list says, from the chosen day on.
fn list<'a>(
    days: &[(Date, Vec<&'a Event>)],
    chosen: Date,
    state: &State,
    earlier: bool,
) -> Vec<Line<'a>> {
    let mut lines = vec![Line::Day(chosen)];
    if days.first().is_none_or(|(day, _)| *day != chosen) {
        lines.push(Line::Nothing);
    }
    let mut left = MOST;
    for (day, events) in days {
        // What goes on from the day before was listed there.
        let begins = |event: &&Event| *day == chosen || event.start.date() == *day;
        let events: Vec<&Event> = events.iter().copied().filter(begins).collect();
        if events.is_empty() || left == 0 {
            continue;
        }
        if *day != chosen {
            lines.push(Line::Day(*day));
        }
        left -= events.len().min(left);
        let is_past = |event: &&Event| *day == state.time.date() && event.is_over(state.time);
        let past = events.iter().filter(|event| is_past(event)).count();
        let hides = past > 1 && !earlier;
        if past > 1 {
            lines.push(Line::Earlier(past));
        }
        let shown = events.into_iter().filter(|event| !hides || !is_past(event));
        lines.extend(shown.map(|event| Line::Event(*day, event)));
    }
    lines
}

fn draw_line(ui: &mut Ui, place: Rect, line: &Line, state: &State, panel: &mut Panel, today: Date) {
    let look = ui.look;
    match line {
        Line::Day(day) => {
            let mut row = place.inset_xy(8.0, 0.0);
            let region = state.region();
            let name = calendar::call_day(*day, today, region);
            let weekday = calendar::day_name(day.weekday());
            let date = calendar::short_date(*day, today, region);
            // Nothing is said twice.
            let more = match name.as_str() {
                name if name == date => weekday.into(),
                name if name == weekday => date.clone(),
                _ => format!("{weekday}, {date}"),
            };
            let short = if name == date { "" } else { &date };
            ui.together_as(Kind::Heading, place, |ui| {
                let width = ui.text(row, &name, &look.bold(12.5)).w;
                row.cut_left(width + 8.0);
                let style = look.dim(11.0).align(Align::Right);
                let more = ui.fitting(&[&more, short], &style, row.w);
                ui.text(row, more, &style);
            });
        }
        Line::Earlier(count) => {
            let all = &mut panel.local.calendar.earlier;
            let id = Id::new("earlier");
            let response = ui.tile(id, place.inset_xy(0.0, 1.0), 7.0);
            ui.point_with(&response, Pointer::Hand);
            let mut row = place.inset_xy(8.0, 0.0);
            let mark = row.cut_left(11.0).centered(10.0, 10.0);
            let icon = if *all {
                Icon::CaretDown
            } else {
                Icon::CaretRight
            };
            ui.canvas.icon(mark, icon, look.icons, look.dim);
            ui.text(row, &format!("{count} earlier today"), &look.dim(11.0));
            if response.clicked {
                *all = !*all;
                ui.redraw_everything();
            }
        }
        Line::Nothing => {
            ui.text(place.inset_xy(8.0, 0.0), "Nothing planned", &look.dim(11.5));
        }
        Line::Event(day, event) => ui.thing(&event.title, place, |ui| {
            draw_event(ui, place, *day, event, state, panel);
        }),
    }
}

fn draw_event(
    ui: &mut Ui,
    place: Rect,
    day: Date,
    event: &Event,
    state: &State,
    panel: &mut Panel,
) {
    let look = ui.look;
    let id = Id::new(("event", day, &event.title, event.start));
    let row = place.inset_xy(0.0, 1.0);
    let mut response = ui.interact(id, row);
    let has_link = !event.link.is_empty();
    if has_link {
        ui.focusable(id, row, &mut response);
    }
    let lit = ui.ease_bool(id.part("lit"), response.hovered || response.focused, row);
    let color = color_of(ui, event);
    if event.all_day {
        let color = color.faded(0.16 + 0.08 * lit);
        ui.canvas.rounded(row, 7.0, color);
    } else if lit > 0.0 {
        ui.canvas.rounded(row, 9.0, look.fill.faded(lit));
    }
    let mut inside = row.inset_xy(8.0, 0.0);
    let until = event.start.duration_since(state.time).as_mins();
    let is_on = event.start <= state.time && !event.is_over(state.time);
    if event.is_call() && !event.all_day && (is_on || (0..=SOON).contains(&until)) {
        let width = ui.button_width("Join");
        let button = inside.cut_right(width).centered(width, 24.0);
        if ui.button(id.part("join"), button, "Join", Tone::Accent) {
            panel.act(Action::OpenLink(event.link.clone()));
        }
        inside.cut_right(8.0);
    } else if has_link && lit > 0.0 {
        let icon = if event.is_call() {
            Icon::VideoCamera
        } else {
            Icon::ArrowSquareOut
        };
        let mark = inside.cut_right(16.0).centered(14.0, 14.0);
        ui.canvas.icon(mark, icon, look.icons, look.dim.faded(lit));
        inside.cut_right(6.0);
    }
    if has_link {
        ui.focus_ring(&response, row, 9.0);
        ui.point_with(&response, Pointer::Hand);
        if response.clicked {
            panel.actions.push(Action::OpenLink(event.link.clone()));
        }
    }
    let title = if event.title.is_empty() {
        "Without a name"
    } else {
        &event.title
    };
    let over = event.is_over(state.time);
    ui.faded(if over { 0.45 } else { 1.0 }, |ui| {
        let bar = inside.cut_left(3.0);
        inside.cut_left(8.0);
        ui.canvas
            .rounded(bar.centered(3.0, bar.h - 12.0), 1.5, color);
        if event.all_day {
            let last = event.end.date().yesterday().unwrap_or(day);
            if last > day {
                let last = calendar::call_day(last, state.time.date(), state.region());
                let text = format!("until {last}");
                let style = look.dim(10.5);
                let width = ui.canvas.measure(&text, &style, inside.w * 0.6).w.ceil() + 1.0;
                let place = inside.cut_right(width);
                ui.later(|ui| ui.text(place, &text, &style));
                inside.cut_right(6.0);
            }
            ui.text(inside, title, &look.text(12.0));
            return;
        }
        let mut lines = inside.centered(inside.w, 34.0);
        ui.text(lines.cut_top(18.0), title, &look.bold(12.0));
        let (when, near) = when(day, event, state);
        let style = look.dim(10.5).digits();
        let style = if near {
            TextStyle {
                color: look.accent,
                ..style
            }
        } else {
            style
        };
        // How long until then says more than when it ends.
        let short = when.split(',').next().unwrap_or_default();
        let when = ui.fitting(&[&when, short], &style, lines.w);
        let width = ui.canvas.measure(when, &style, lines.w).w.ceil() + 1.0;
        ui.text(lines.cut_left(width), when, &style);
        let place = event.place.lines().next().unwrap_or_default();
        // A link is no place that says something to people.
        if !place.is_empty() && !place.starts_with("http") {
            lines.cut_left(7.0);
            let faint = TextStyle {
                color: look.faint,
                ..look.dim(10.5)
            };
            ui.text(lines, place, &faint);
        }
    });
}

/// When something is on some day, and whether that is now or soon.
pub(super) fn when(day: Date, event: &Event, state: &State) -> (String, bool) {
    let midnight = day.at(0, 0, 0, 0);
    let next = midnight.saturating_add(1.day());
    let (start, end) = (state.clock_at(event.start), state.clock_at(event.end));
    let until = event.start.duration_since(state.time).as_secs();
    if event.start <= state.time && state.time < event.end && midnight <= state.time {
        let ends_here = event.end <= state.time.saturating_add(1.day());
        let text = if ends_here {
            format!("now, until {end}")
        } else {
            "now".into()
        };
        return (text, true);
    }
    if (1..=3600).contains(&until) {
        let minutes = (until + 59) / 60;
        return (format!("in {minutes} min, until {end}"), true);
    }
    let text = match (event.start < midnight, event.end > next) {
        (true, true) => "all day".into(),
        (true, false) => format!("until {end}"),
        (false, true) => format!("from {start}"),
        (false, false) if event.start == event.end => start,
        (false, false) => format!("{start} – {end}"),
    };
    (text, false)
}

/// A line about calendars that could not be read.
fn lost(ui: &mut Ui, area: &mut Rect, state: &State, panel: &mut Panel) {
    let Some((_, reason)) = state.lost_calendars.first() else {
        return;
    };
    let look = ui.look;
    let mut row = area.cut_bottom(20.0);
    let id = Id::new("lost calendars");
    let mut response = ui.interact(id, row);
    ui.focusable(id, row, &mut response);
    ui.focus_ring(&response, row, 7.0);
    ui.tip(&response, row, reason);
    ui.point_with(&response, Pointer::Hand);
    if response.clicked {
        to_settings(ui, state, panel);
    }
    row.cut_left(8.0);
    let mark = row.cut_left(14.0).centered(13.0, 13.0);
    ui.canvas
        .icon(mark, Icon::Warning, look.icons, look.warning);
    row.cut_left(6.0);
    let text = match state.lost_calendars.len() {
        1 => "A calendar could not be read".into(),
        count => format!("{count} calendars could not be read"),
    };
    ui.text(row, &text, &look.dim(10.5));
}

fn to_settings(ui: &mut Ui, state: &State, panel: &mut Panel) {
    settings::show(&mut panel.local, "calendar");
    panel.turn_to(ui, state, View::Settings);
}

/// What can be done while no calendar is known.
fn connect(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let (title, hint, first) = match state.access {
        Access::Denied => (
            "Oriel may not see your calendar",
            "You can change that in the settings of macOS",
            Some((
                ["Open the settings", "Settings"],
                Action::OpenLink(PRIVACY.into()),
            )),
        ),
        Access::Unasked | Access::Granted => (
            "Your events can be here",
            "From the calendar of this Mac, or from a link",
            Some((["Show my events", "This Mac"], Action::AskCalendar)),
        ),
        Access::Asked => (
            "May Oriel see your calendar?",
            "macOS asks you that right now",
            None,
        ),
        Access::Missing => (
            "Your events can be here",
            "Most online calendars have a link for that",
            None,
        ),
    };
    let (space, gap) = (14.0, 6.0);
    let below = if state.access == Access::Asked {
        0.0
    } else {
        space + BUTTON
    };
    let (words, mut rows) = super::nothing_above(ui, area, below, title, hint);
    super::nothing(ui, words, Icon::CalendarBlank, title, hint);
    if state.access == Access::Asked {
        return;
    }
    rows.cut_top(space);
    let Some(([long, short], action)) = first else {
        let row = rows.centered(ui.button_width(LINK), BUTTON);
        if ui.button("add a calendar", row, LINK, Tone::Accent) {
            to_settings(ui, state, panel);
        }
        return;
    };
    // Both are always beside each other, with fewer words where there is little room.
    let mut width = |label| ui.button_width(label);
    let sizes = [(long, LINK), (long, "Link"), (short, "Link")]
        .map(|(first, second)| [(first, width(first)), (second, width(second))]);
    let fits = |[first, second]: &&[(&str, f32); 2]| first.1 + gap + second.1 <= area.w;
    let [first, second] = *sizes.iter().find(fits).unwrap_or(&sizes[2]);
    let mut row = rows.centered(first.1 + gap + second.1, BUTTON);
    if ui.button("connect", row.cut_left(first.1), first.0, Tone::Accent) {
        panel.act(action);
    }
    row.cut_left(gap);
    if ui.button("add a calendar", row, second.0, Tone::Plain) {
        to_settings(ui, state, panel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Look, Modifiers, Screen, bench::Bench};
    use jiff::civil::{DateTime, date as day};
    use oriel_core::settings::{Page, SECTIONS, Settings};
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, HEIGHT);
    /// The middle of the row that the arrows are in.
    const TOP: f32 = 12.0;

    /// Tuesday, 8 December 2026, at 14:32:08.
    fn fresh() -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 900.0, h: 600.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.set_time(1_796_740_328_000, 0);
        let panel = Panel::new(&state);
        (state, panel)
    }

    /// A time in that December.
    fn at(date: i8, hour: i8, minute: i8) -> DateTime {
        day(2026, 12, date).at(hour, minute, 0, 0)
    }

    fn event(title: &str, start: DateTime, end: DateTime) -> Event {
        Event {
            title: title.into(),
            start,
            end,
            all_day: false,
            place: String::new(),
            link: String::new(),
            color: None,
        }
    }

    /// The middle of a day in the month, by its week and its place in the week.
    fn cell(week: usize, place: usize) -> (f32, f32) {
        let (width, height) = (210.0 / 7.0, (HEIGHT - 41.0) / SHOWN_WEEKS as f32);
        let x = width * (place as f32 + 0.5);
        (x, 41.0 + height * (week as f32 + 0.5))
    }

    #[test]
    fn a_click_on_a_day_shows_it() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, HEIGHT as usize);
        let mut click = |(x, y): (f32, f32), panel: &mut Panel| {
            bench.click(x, y, |ui| draw(ui, AREA, &state, panel));
            bench.now += 1.0;
            bench.paint(|ui| draw(ui, AREA, &state, panel));
        };
        click(cell(2, 4), &mut panel);
        assert_eq!(panel.local.calendar.day, Some(day(2026, 12, 18)));
        assert_eq!(panel.local.calendar.month, None, "it is in this month");
        // The last rows are in January.
        click(cell(4, 5), &mut panel);
        assert_eq!(panel.local.calendar.day, Some(day(2027, 1, 2)));
        assert_eq!(panel.local.calendar.month, Some(day(2027, 1, 1)));
        // There is a way back as long as something else is shown.
        click((150.0, TOP), &mut panel);
        assert_eq!(panel.local.calendar.day, None);
        assert_eq!(panel.local.calendar.month, None);
    }

    #[test]
    fn on_a_narrow_page_the_list_is_below_the_month() {
        let (mut state, mut panel) = fresh();
        assert_eq!(height(&state), HEIGHT);
        state.settings.panel.width = 280.0;
        assert_eq!(height(&state), STACKED);
        let soon = Event {
            link: "https://meet.google.com/abc-defg-hij".into(),
            ..event("Soon", at(8, 14, 35), at(8, 15, 0))
        };
        state.agenda.set("a", vec![soon]);
        let mut bench = Bench::new(244, STACKED as usize);
        // Also with the least height that the settings allow.
        for h in [STACKED, STACKED * 0.8] {
            let area = Rect::new(0.0, 0.0, 244.0, h);
            let month = (h * SHARE).max(41.0 + 6.0 * LEAST);
            let y = month + 6.0 + 24.0 + 20.0;
            assert!(y + 20.0 < h, "all of it can be seen");
            bench.click(212.0, y, |ui| draw(ui, area, &state, &mut panel));
            assert_eq!(std::mem::take(&mut panel.actions).len(), 2, "it opens");
            // The last day that is shown is far to the right.
            bench.click(230.0, month - 8.0, |ui| {
                draw(ui, area, &state, &mut panel);
            });
            assert_eq!(panel.local.calendar.day, Some(day(2027, 1, 10)));
            panel.local.calendar = Shown::default();
        }
    }

    #[test]
    fn arrows_turn_the_months() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, HEIGHT as usize);
        for (x, month) in [
            (198.0, Some(day(2027, 1, 1))),
            (198.0, Some(day(2027, 2, 1))),
            (174.0, Some(day(2027, 1, 1))),
            (174.0, None),
            (174.0, Some(day(2026, 11, 1))),
        ] {
            bench.click(x, TOP, |ui| draw(ui, AREA, &state, &mut panel));
            assert_eq!(panel.local.calendar.month, month);
            assert_eq!(panel.local.calendar.day, None, "today stays chosen");
        }
    }

    #[test]
    fn keys_go_from_day_to_day() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, HEIGHT as usize);
        let held = Modifiers::default();
        for (key, chosen) in [
            (Key::Left, Some(day(2026, 12, 7))),
            (Key::Up, Some(day(2026, 11, 30))),
            (Key::PageDown, Some(day(2026, 12, 30))),
            (Key::Down, Some(day(2027, 1, 6))),
            (Key::Home, None),
        ] {
            bench.send(Input::Key { key, held }, |ui| {
                draw(ui, AREA, &state, &mut panel);
            });
            assert_eq!(panel.local.calendar.day, chosen);
            let month = chosen.map(Date::first_of_month);
            let other = month.filter(|month| *month != day(2026, 12, 1));
            assert_eq!(panel.local.calendar.month, other);
        }
    }

    #[test]
    fn a_call_that_is_near_can_be_joined() {
        let (mut state, mut panel) = fresh();
        let link = "https://meet.google.com/abc-defg-hij";
        let call = |title: &str, start, end| Event {
            link: link.into(),
            ..event(title, start, end)
        };
        let soon = call("Soon", at(8, 14, 35), at(8, 15, 0));
        let later = call("Later", at(8, 18, 0), at(8, 19, 0));
        state.agenda.set("a", vec![soon, later]);
        let mut bench = Bench::new(500, HEIGHT as usize);
        // The name of the day is above the two.
        let mut click = |y| {
            bench.click(468.0, y, |ui| draw(ui, AREA, &state, &mut panel));
            std::mem::take(&mut panel.actions)
        };
        let open = || Action::OpenLink(link.into());
        assert_eq!(click(24.0 + 20.0), [open(), Action::Close]);
        assert_eq!(click(24.0 + 41.0 + 20.0), [open()]);
        // The last one is the first that comes the other way around.
        for (key, shift, asked) in [(Key::Tab, true, None), (Key::Enter, false, Some(open()))] {
            let held = Modifiers {
                shift,
                ..Modifiers::default()
            };
            bench.send(Input::Key { key, held }, |ui| {
                draw(ui, AREA, &state, &mut panel);
            });
            assert_eq!(std::mem::take(&mut panel.actions), Vec::from_iter(asked));
        }
    }

    #[test]
    fn without_a_calendar_there_are_ways_to_get_one() {
        let (mut state, mut panel) = fresh();
        state.access = Access::Unasked;
        let mut bench = Bench::new(500, HEIGHT as usize);
        let row = HEIGHT / 2.0 + 56.0 - 14.0;
        let mut asked = Vec::new();
        for x in (230..490).step_by(10) {
            bench.click(x as f32, row, |ui| draw(ui, AREA, &state, &mut panel));
            asked.append(&mut panel.actions);
        }
        asked.dedup();
        assert_eq!(asked, [Action::AskCalendar]);
        assert_eq!(panel.view, View::Settings, "the other one leads there");
        assert_eq!(SECTIONS[panel.local.section].id, "calendar");

        panel.view = View::Page(Page::Calendar);
        state.access = Access::Asked;
        for x in (230..490).step_by(10) {
            bench.click(x as f32, row, |ui| draw(ui, AREA, &state, &mut panel));
        }
        assert!(panel.actions.is_empty(), "the system wants an answer first");
        assert_eq!(panel.view, View::Page(Page::Calendar));

        state.access = Access::Denied;
        let first = (230..490).step_by(10).find_map(|x| {
            bench.click(x as f32, row, |ui| draw(ui, AREA, &state, &mut panel));
            let asked = std::mem::take(&mut panel.actions);
            (!asked.is_empty()).then_some(asked)
        });
        let settings = Action::OpenLink(PRIVACY.into());
        assert_eq!(first.unwrap(), [settings, Action::Close]);
    }

    /// Looks at the page without a calendar on a panel of some size.
    fn check_ways(access: Access, [width, height, font_size, padding]: [f32; 4]) {
        let case = format!("{access:?}, {width} by {height}, text {font_size}, padding {padding}");
        let (mut state, mut panel) = fresh();
        state.access = access;
        (state.settings.panel.width, state.settings.panel.height) = (width, height);
        let look = &mut state.settings.appearance;
        (look.font_size, look.padding) = (font_size, padding);
        let page = View::Page(Page::Calendar);
        let area = Rect {
            w: width - 2.0 * padding,
            h: super::super::height(page, &state, &panel.local),
            ..AREA
        };
        let mut bench = Bench::new(area.w as usize, area.h as usize);
        bench.look = Look::new(&state.settings.appearance, None, state.wishes);
        let spoken = bench.describe(|ui| draw(ui, area, &state, &mut panel));
        let named = |names: &[&'static str]| {
            let found = names.iter().filter_map(|name| {
                let part = spoken.parts.iter().find(|part| part.name == *name)?;
                Some((*name, part.area))
            });
            found.collect::<Vec<_>>()
        };
        let title = named(&["Your events can be here", "Oriel may not see your calendar"])[0].1;
        if is_stacked(&state) {
            let least = 41.0 + 6.0 * LEAST * bench.look.room;
            assert!(title.y >= (area.h * SHARE).max(least), "{case}");
        }
        let first = named(&[
            "Show my events",
            "This Mac",
            "Open the settings",
            "Settings",
        ]);
        let second = named(&[LINK, "Link"]);
        assert_eq!(
            first.len(),
            usize::from(access != Access::Missing),
            "{case}"
        );
        assert_eq!(second.len(), 1, "{case}");
        for (name, place) in first.iter().chain(&second) {
            let least = bench.paint(|ui| ui.button_width(name));
            assert!(place.w >= least, "{name} is cut: {case}");
            assert!(area.encloses(*place), "{name} is outside: {case}");
            assert!(place.y >= title.bottom(), "{name} is on the title: {case}");
        }
        for (name, place) in first {
            assert!(
                place.right() <= second[0].1.x,
                "{name} is on the other: {case}"
            );
        }
    }

    #[test]
    fn the_ways_to_a_calendar_have_room_on_every_panel() {
        for access in [Access::Unasked, Access::Denied, Access::Missing] {
            for [width, height] in [[280.0, 80.0], [280.0, 100.0], [380.0, 80.0]] {
                for [text, padding] in [[80.0, 18.0], [100.0, 32.0], [140.0, 18.0], [140.0, 32.0]] {
                    check_ways(access, [width, height, text, padding]);
                }
            }
        }
    }

    /// The lines of the list, in words.
    fn words(state: &State, chosen: Date, earlier: bool) -> Vec<String> {
        let days = state.agenda.days(chosen..chosen + 20.days());
        let today = state.time.date();
        let lines = list(&days, chosen, state, earlier).into_iter();
        let words = lines.map(|line| match line {
            Line::Day(day) => format!("{}:", calendar::call_day(day, today, state.region())),
            Line::Nothing => "nothing".into(),
            Line::Earlier(count) => format!("{count} earlier"),
            Line::Event(_, event) => event.title.clone(),
        });
        words.collect()
    }

    #[test]
    fn what_is_over_is_put_together() {
        let (mut state, _) = fresh();
        let trip = Event {
            all_day: true,
            ..event("Trip", at(7, 0, 0), at(12, 0, 0))
        };
        let early = event("Early", at(8, 7, 0), at(8, 8, 0));
        let morning = event("Morning", at(8, 9, 0), at(8, 10, 0));
        let now = event("Now", at(8, 14, 0), at(8, 15, 0));
        let next = event("Next", at(9, 9, 0), at(9, 10, 0));
        let events = vec![trip, early.clone(), morning, now, next.clone()];
        state.agenda.set("a", events);
        let today = day(2026, 12, 8);
        assert_eq!(
            words(&state, today, false),
            ["Today:", "2 earlier", "Trip", "Now", "Tomorrow:", "Next"]
        );
        assert_eq!(
            words(&state, today, true)[1..5],
            ["2 earlier", "Trip", "Early", "Morning"]
        );
        // One thing takes no more room than a line about it.
        state.agenda.set("a", vec![early, next]);
        assert_eq!(words(&state, today, false)[..2], ["Today:", "Early"]);
        assert_eq!(
            words(&state, day(2026, 12, 10), false),
            ["Thursday:", "nothing"]
        );
    }

    #[test]
    fn times_are_said_as_people_say_them() {
        let (state, _) = fresh();
        let said = |date, start, end| {
            let day = day(2026, 12, date);
            when(day, &event("", start, end), &state)
        };
        let plain = |text: &str| (text.to_string(), false);
        let near = |text: &str| (text.to_string(), true);
        assert_eq!(
            said(8, at(8, 14, 0), at(8, 15, 0)),
            near("now, until 15:00")
        );
        assert_eq!(
            said(8, at(8, 14, 35), at(8, 15, 5)),
            near("in 3 min, until 15:05")
        );
        assert_eq!(said(8, at(8, 18, 0), at(8, 20, 0)), plain("18:00 – 20:00"));
        assert_eq!(said(8, at(8, 18, 0), at(8, 18, 0)), plain("18:00"));
        // Something that goes on for days.
        let (start, end) = (at(9, 22, 0), at(11, 2, 0));
        assert_eq!(said(9, start, end), plain("from 22:00"));
        assert_eq!(said(10, start, end), plain("all day"));
        assert_eq!(said(11, start, end), plain("until 2:00"));
    }
}
