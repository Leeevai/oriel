//! Countdowns, a stopwatch, and work in rounds.

use crate::{
    Action, Id, State, Ui,
    motion::FRAME,
    panel::Panel,
    widgets::{Field, Tone},
};
use oriel_core::{
    format,
    timers::{self, Command, Countdown, Phase, Plan},
};
use oriel_draw::{Align, Color, Icon, Rect};
use std::f32::consts::PI;

pub(crate) const HEIGHT: f32 = 168.0;
const GAP: f32 = 8.0;
const RADIUS: f32 = 14.0;
/// The least width of a countdown.
const CARD: f32 = 204.0;
/// From this width on, its buttons are large and beside its name.
const WIDE: f32 = 340.0;
/// The size of a quick countdown while there is nothing else.
const QUICK: (f32, f32) = (92.0, 60.0);
const FIELD: &str = "timer-field";
/// How long it takes something new to come into sight, in seconds.
const APPEAR: f32 = 0.22;

/// What the page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    #[default]
    Countdowns,
    Stopwatch,
    Rounds,
}

const MODES: [(Mode, &str); 3] = [
    (Mode::Countdowns, "Countdown"),
    (Mode::Stopwatch, "Stopwatch"),
    (Mode::Rounds, "Rounds"),
];

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let whole = area;
    let mut top = area.cut_top(26.0);
    area.cut_top(10.0);
    let mode = panel.local.timers;
    let names = MODES.map(|(_, name)| name);
    let place = top.cut_left((top.w * 0.54).clamp(238.0, 280.0 * ui.look.room));
    if let Some(chosen) = ui.segments("timers", place, &names, mode as usize) {
        panel.local.timers = MODES[chosen].0;
        ui.redraw_everything();
    }
    top.cut_left(GAP);
    let shown = ui.ease_from(Id::new(("timers", mode)), 0.0, 1.0, APPEAR, whole);
    ui.faded(shown, |ui| match mode {
        Mode::Countdowns => {
            entry(ui, top, panel);
            countdowns(ui, area, state, panel);
        }
        Mode::Stopwatch => stopwatch(ui, area, state, panel),
        Mode::Rounds => rounds(ui, area, state, panel),
    });
}

/// The field to type a countdown into.
fn entry(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let look = ui.look;
    let read = timers::read(&panel.local.timer_text);
    let field = Field {
        hint: "Tea 4 min",
        icon: Some(Icon::Plus),
        ..Field::default()
    };
    let edited = ui.field(FIELD, area, &panel.local.timer_text, field);
    if let Some(text) = edited.text {
        panel.local.timer_text = text;
        ui.redraw(area);
    }
    // What is typed is said back the way it was understood.
    let mut end = area.inset_xy(3.0, 3.0);
    let mut start = edited.entered;
    match &read {
        Some((_, length)) => {
            let label = format!("Start {}", format::length(*length));
            let place = end.cut_right(ui.button_width(&label).min(end.w * 0.6));
            start |= ui.button("timer-start", place, &label, Tone::Accent);
        }
        None if !panel.local.timer_text.is_empty() && area.w > 150.0 => {
            let style = look.dim(10.5).align(Align::Right);
            ui.text(end.inset_xy(6.0, 0.0), "How long?", &style);
        }
        None => {}
    }
    if let Some((name, length)) = read.filter(|_| start) {
        let command = Command::Add { name, length };
        panel.actions.push(Action::Timer(command));
        panel.local.timer_text.clear();
    }
}

/// The countdowns that start with a click, as the settings have them.
fn quick(state: &State) -> impl Iterator<Item = (String, u64)> {
    let texts = state.settings.timers.quick.iter();
    texts.filter_map(|text| timers::read(text))
}

fn countdowns(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let list = &state.timers.countdowns;
    if list.is_empty() {
        quick_tiles(ui, area, state, panel);
        return;
    }
    quick_row(ui, area.cut_bottom(24.0), state, panel);
    area.cut_bottom(GAP);
    let count = list.len() as f32;
    let width = if count < 3.0 {
        (area.w + GAP) / count - GAP
    } else {
        // The last one that fits is cut, so that one sees that there are more.
        CARD.min(area.w)
    };
    let all = (width + GAP) * count - GAP;
    ui.scroll_across("countdowns", area, all, |ui, whole| {
        for (index, countdown) in list.iter().enumerate() {
            // The others make room for a new one, and close the gap of an old one.
            let id = Id::new(("countdown", countdown.id));
            let left = (width + GAP) * index as f32;
            let left = ui.ease_from(id.part("left"), left, left, APPEAR, whole);
            let width = ui.ease_from(id.part("width"), width, width, APPEAR, whole);
            let place = Rect::new(whole.x + left, whole.y, width, whole.h);
            let shown = ui.ease_from(id.part("shown"), 0.0, 1.0, APPEAR, place);
            if ui.sees(place) {
                ui.exactly(|ui| {
                    ui.faded(shown, |ui| card(ui, id, place, countdown, state, panel));
                });
            }
        }
    });
}

/// One countdown: a ring with what is left, its name, and what can be done.
fn card(ui: &mut Ui, id: Id, area: Rect, countdown: &Countdown, state: &State, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut inside = area.inset_xy(11.0, 9.0);
    let side = inside.h.min(82.0);
    let place = inside.cut_left(side).centered(side, side);
    let running = countdown.watch.is_running();
    let left = countdown.left(state.unix);
    if countdown.over {
        bell(ui, id, place);
    } else {
        let color = if running { look.accent } else { look.dim };
        dial(ui, place, (left, countdown.length), running, color);
    }
    inside.cut_left(13.0);
    let wide = area.w > WIDE;
    let (side, gap) = if wide {
        (36.0, 8.0)
    } else {
        // They stand closer where there is little room.
        let side = ((inside.w + 8.0) / 3.0).min(24.0);
        (side, ((inside.w + 8.0) / 3.0 - side).min(3.0))
    };
    let row = side * 3.0 + gap * 2.0;
    let mut rows = inside.centered(inside.w, if wide { 36.0 } else { 64.0 });
    let mut buttons = if wide {
        inside.cut_right(row + 6.0).centered(row, side)
    } else {
        // The icons start where the text does.
        Rect {
            w: row,
            ..rows.cut_bottom(24.0).shifted(-5.0, 0.0)
        }
    };
    rows.w = inside.w;
    let length = format::length(countdown.length);
    let name = match (countdown.name.as_str(), countdown.over) {
        ("", true) => "Time is up",
        ("", false) => &length,
        (name, _) => name,
    };
    let line = rows.cut_top(19.0);
    let style = look.bold(if wide { 15.0 } else { 13.5 });
    ui.running_text(id.part("name"), line, name, &style, true);
    let note = if countdown.over {
        format!("after {length}")
    } else if running {
        format!("until {}", state.clock_in(left))
    } else {
        String::from("paused")
    };
    ui.text(rows.cut_top(15.0), &note, &look.dim(11.0).digits());
    let (icon, tip) = match (countdown.over, running) {
        (true, _) => (Icon::ArrowCounterClockwise, "Start again"),
        (false, true) => (Icon::Pause, "Pause"),
        (false, false) => (Icon::Play, "Go on"),
    };
    let more = Command::Extend(countdown.id, 60_000);
    let choices = [
        (icon, tip, Command::Toggle(countdown.id)),
        (Icon::Plus, "One more minute", more),
        (Icon::X, "Remove", Command::Remove(countdown.id)),
    ];
    for (icon, tip, command) in choices {
        let place = buttons.cut_left(side);
        if wide {
            ui.canvas.rounded(place, side * 0.36, look.fill);
        }
        let size = if wide { 16.0 } else { 14.0 };
        let response = ui.icon_button(id.part(tip), place, icon, size, false);
        ui.tip(&response, place, tip);
        if response.clicked {
            panel.actions.push(Action::Timer(command));
        }
        buttons.cut_left(gap);
    }
}

/// A ring around the time that is left of some length.
fn dial(ui: &mut Ui, area: Rect, (left, length): (u64, u64), running: bool, color: Color) {
    let look = ui.look;
    let thickness = (area.w * 0.066).clamp(3.0, 9.0);
    let share = left as f32 / length.max(1) as f32;
    ui.ring(area, thickness, share, color);
    let text = remaining(left);
    // Hours need more room than minutes.
    let size = area.w * if text.len() > 5 { 0.18 } else { 0.24 };
    let style = look.bold(size).digits().align(Align::Center);
    ui.text(area, &text, &style);
    if running {
        ui.redraw_at(ui.now() + next_second(left), area.inset(area.w * 0.2));
        // The ring moves by half a pixel at a time.
        let steps = 2.0 * PI * area.w * ui.canvas.scale();
        let step = length as f64 / 1000.0 / f64::from(steps);
        ui.redraw_at(ui.now() + step.clamp(FRAME, 1.0), area);
    }
}

/// A bell that rings where the time was.
fn bell(ui: &mut Ui, id: Id, area: Rect) {
    let look = ui.look;
    let time = ui.since(id.part("bell")) as f32;
    let beat = 0.5 + 0.5 * (time * PI * 1.4).cos();
    let thickness = (area.w * 0.066).clamp(3.0, 9.0);
    let color = look.warning;
    ui.ring(area, thickness, 1.0, color.faded(0.35 + 0.65 * beat));
    let size = area.w * (0.3 + 0.03 * beat);
    ui.exactly(|ui| {
        let place = area.centered(size, size);
        ui.canvas.icon(place, Icon::BellRinging, look.icons, color);
    });
    if look.pace > 0.0 {
        ui.redraw_at(ui.now() + 1.0 / 30.0, area);
    }
}

/// What is left, in full seconds. It is only zero at the very end.
pub(crate) fn remaining(left: u64) -> String {
    format::duration(left.div_ceil(1000) as f64)
}

/// How long it takes until [`remaining`] says something else, in seconds.
pub(crate) fn next_second(left: u64) -> f64 {
    let part = left % 1000;
    (if part == 0 { 1000 } else { part }) as f64 / 1000.0 + 0.001
}

/// Writes a number large and its unit small, both in the middle of `area`.
fn amount(ui: &mut Ui, area: Rect, length: u64, size: f32) {
    let look = ui.look;
    let (number, unit) = match length / 1000 {
        seconds if seconds < 60 => (seconds.to_string(), "s"),
        seconds if seconds < 3600 && seconds % 60 == 0 => ((seconds / 60).to_string(), "min"),
        seconds if seconds < 3600 => (format::duration(seconds as f64), "min"),
        seconds if seconds % 3600 == 0 => ((seconds / 3600).to_string(), "h"),
        seconds => (
            format!("{}:{:02}", seconds / 3600, seconds % 3600 / 60),
            "h",
        ),
    };
    let (large, small) = (look.bold(size).digits(), look.dim(size * 0.55));
    let number_width = ui.canvas.measure(&number, &large, f32::MAX).w;
    let unit_width = ui.canvas.measure(unit, &small, f32::MAX).w;
    let mut row = area.centered(number_width + 4.0 + unit_width, size * 1.3);
    ui.text(row.cut_left(number_width + 1.0), &number, &large);
    row.cut_left(3.0);
    // Both stand on the same line.
    row.cut_top(size * 0.36);
    ui.text(
        Rect {
            w: row.w + 2.0,
            ..row
        },
        unit,
        &small,
    );
}

/// The quick countdowns, large.
fn quick_tiles(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let quick: Vec<_> = quick(state).collect();
    let most = ((area.w + GAP) / (QUICK.0 + GAP)) as usize;
    let columns = quick.len().div_ceil(2).clamp(1, most.max(1));
    let rows = quick.len().div_ceil(columns);
    let height = ((area.h + GAP) / rows.max(1) as f32 - GAP).clamp(QUICK.1, 130.0);
    let all = (height + GAP) * rows as f32 - GAP;
    ui.scroll("quick", area, all, |ui, whole| {
        for (row, items) in quick.chunks(columns).enumerate() {
            let line = Rect {
                y: whole.y + (height + GAP) * row as f32,
                h: height,
                ..whole
            };
            for (place, (name, length)) in line.columns(columns, GAP).zip(items) {
                ui.canvas.rounded(place, RADIUS, look.card);
                let id = Id::new(("quick", name, length));
                let response = ui.tile(id, place, RADIUS);
                let give = ui.pressed(id, &response, place);
                let mut inside = place;
                if !name.is_empty() {
                    let label = inside.centered(place.w - 12.0, 42.0).cut_top(14.0);
                    ui.text(label, name, &look.dim(11.0).align(Align::Center));
                    inside = inside.shifted(0.0, 8.0);
                }
                amount(ui, inside, *length, 22.0 * (1.0 - 0.06 * give));
                if response.clicked {
                    let (name, length) = (name.clone(), *length);
                    let command = Command::Add { name, length };
                    panel.actions.push(Action::Timer(command));
                }
            }
        }
    });
}

/// The quick countdowns, as small as they can be.
fn quick_row(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let quick = quick(state).map(|(name, length)| {
        let label = match name.as_str() {
            "" => format::length(length),
            name => format!("{name} {}", format::length(length)),
        };
        let width = ui.button_width(&label);
        (name, length, label, width)
    });
    let quick: Vec<_> = quick.collect();
    let (mut used, mut count) = (0.0, 0);
    for (.., width) in &quick {
        if used + width > area.w {
            break;
        }
        used += width + 5.0;
        count += 1;
    }
    // What is left of the row goes to all of them.
    let more = (area.w + 5.0 - used) / count.max(1) as f32;
    for (name, length, label, width) in quick.into_iter().take(count) {
        let width = width + more;
        let id = ("quick-small", &name, length);
        if ui.button(id, area.cut_left(width), &label, Tone::Plain) {
            let command = Command::Add { name, length };
            panel.actions.push(Action::Timer(command));
        }
        area.cut_left(5.0);
    }
}

fn stopwatch(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let stopwatch = &state.timers.stopwatch;
    let elapsed = stopwatch.watch.elapsed(state.unix);
    let running = stopwatch.watch.is_running();
    let side = area.cut_right((area.w * 0.38).clamp(120.0, 210.0));
    area.cut_right(GAP);
    ui.canvas.rounded(area, RADIUS, look.card);

    let mut rows = area.centered(area.w - 20.0, 96.0);
    let time = rows.cut_top(54.0);
    let (large, small) = (look.bold(44.0).digits(), look.dim(24.0).digits());
    let seconds = format::duration((elapsed / 1000) as f64);
    let tenth = format!(".{}", elapsed / 100 % 10);
    let width = ui.canvas.measure(&seconds, &large, f32::MAX).w;
    let small_width = ui.canvas.measure(&tenth, &small, f32::MAX).w;
    let mut line = time.centered(width + small_width + 4.0, time.h);
    ui.text(line.cut_left(width + 1.0), &seconds, &large);
    line.cut_top(17.0);
    ui.text(line, &tenth, &small);
    if running {
        let next = 100 - elapsed % 100;
        ui.redraw_at(ui.now() + next as f64 / 1000.0 + 0.001, time);
    }

    let row = rows.cut_bottom(28.0);
    let mut row = row.centered(176.0_f32.min(row.w), 28.0).columns(2, GAP);
    let (left, right) = (row.next().unwrap_or(area), row.next().unwrap_or(area));
    let (label, tone) = match (running, elapsed) {
        (true, _) => ("Pause", Tone::Plain),
        (false, 0) => ("Start", Tone::Accent),
        (false, _) => ("Go on", Tone::Accent),
    };
    if ui.button("stopwatch-toggle", right, label, tone) {
        panel.actions.push(Action::Timer(Command::ToggleStopwatch));
    }
    let (label, command) = if running || elapsed == 0 {
        ("Lap", Command::Lap)
    } else {
        ("Reset", Command::ResetStopwatch)
    };
    let usable = elapsed > 0;
    let shown = ui.ease_bool(Id::new("stopwatch-usable"), usable, left);
    ui.faded(0.4 + 0.6 * shown, |ui| {
        if ui.button("stopwatch-other", left, label, Tone::Plain) && usable {
            panel.actions.push(Action::Timer(command));
        }
    });
    laps(ui, side, state);
}

/// Every lap, with the one that goes on at the top.
fn laps(ui: &mut Ui, area: Rect, state: &State) {
    const ROW: f32 = 22.0;
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let stopwatch = &state.timers.stopwatch;
    let elapsed = stopwatch.watch.elapsed(state.unix);
    let inside = area.inset_xy(12.0, 7.0);
    if stopwatch.laps.is_empty() {
        let style = look.dim(11.5).align(Align::Center);
        ui.text(inside, "Laps go here", &style);
        return;
    }
    let times: Vec<u64> = stopwatch.lap_times().collect();
    let (best, worst) = (times.iter().min(), times.iter().max());
    let current = elapsed - stopwatch.laps.last().copied().unwrap_or(0);
    let height = ROW * (times.len() + 1) as f32;
    let [good, bad] = [look.good, look.bad].map(|color| ui.legible(color, inside, look.card));
    ui.scroll("laps", inside, height, |ui, whole| {
        for (index, time) in std::iter::once(&current).chain(&times).enumerate() {
            let mut row = Rect::new(whole.x, whole.y + ROW * index as f32, whole.w, ROW);
            if !ui.sees(row) {
                continue;
            }
            let color = match index {
                0 => look.dim,
                _ if times.len() > 1 && Some(time) == best => good,
                _ if times.len() > 1 && Some(time) == worst => bad,
                _ => look.text,
            };
            let style = oriel_draw::TextStyle {
                color,
                ..look.text(12.0).digits()
            };
            let text = precise(*time);
            ui.text(row, &text, &style.align(Align::Right));
            row.w -= 60.0;
            let number = times.len() + 1 - index;
            ui.text(row, &format!("Lap {number}"), &style);
            if index == 0 && stopwatch.watch.is_running() {
                ui.redraw_at(ui.now() + 0.1, row);
                let end = Rect {
                    x: whole.right() - 60.0,
                    w: 60.0,
                    ..row
                };
                ui.redraw_at(ui.now() + 0.1, end);
            }
        }
    });
}

/// A length with tenths of seconds, such as `1:02.3`.
fn precise(length: u64) -> String {
    let seconds = format::duration((length / 1000) as f64);
    format!("{seconds}.{}", length / 100 % 10)
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Work => "Work",
        Phase::Pause => "Short break",
        Phase::LongPause => "Long break",
    }
}

fn rounds(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let plan = Plan::new(&state.settings.timers);
    let rounds = &state.timers.rounds;
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut inside = area.inset_xy(14.0, 11.0);
    let side = inside.h;
    let place = inside.cut_left(side);
    let running = rounds.watch.is_running();
    let left = rounds.left(state.unix, &plan);
    let color = match rounds.phase {
        Phase::Work => look.accent,
        Phase::Pause | Phase::LongPause => look.good,
    };
    let shade = if running || rounds.is_new() {
        color
    } else {
        look.dim
    };
    let length = plan.length(rounds.phase);
    dial(ui, place, (left, length), running, shade);
    inside.cut_left(20.0);

    let mut rows = inside.centered(inside.w, 94.0);
    let mut line = rows.cut_top(22.0);
    let next = rounds.next(&plan);
    let then = format!(
        "then {}, {}",
        phase_name(next).to_lowercase(),
        format::length(plan.length(next))
    );
    let name = phase_name(rounds.phase);
    let style = look.bold(17.0);
    let width = ui.canvas.measure(name, &style, line.w).w + 14.0;
    ui.text(line.cut_left(width), name, &style);
    let dim = look.dim(11.0);
    if ui.canvas.measure(&then, &dim, f32::MAX).w <= line.w {
        ui.text(line, &then, &dim.align(Align::Right));
    }
    let count = plan.rounds.max(1);
    let round = (rounds.done + u32::from(rounds.phase == Phase::Work)).clamp(1, count);
    let mut note = format!("Round {round} of {count}");
    if running {
        note += &format!(", until {}", state.clock_in(left));
    }
    ui.text(rows.cut_top(16.0), &note, &dim.digits());

    // A bar for every round, which fills while it lasts.
    rows.cut_top(9.0);
    let bars = rows.cut_top(5.0);
    let bars = Rect {
        w: bars.w.min(44.0 * count as f32),
        ..bars
    };
    let worked = 1.0 - left as f32 / length.max(1) as f32;
    for (index, bar) in bars.columns(count as usize, 5.0).enumerate() {
        let share = match (index as u32).cmp(&rounds.done) {
            std::cmp::Ordering::Less => 1.0,
            std::cmp::Ordering::Equal if rounds.phase == Phase::Work => worked,
            _ => 0.0,
        };
        ui.canvas.rounded(bar, bar.h / 2.0, look.fill_strong);
        if share > 0.0 {
            let filled = Rect {
                w: (bar.w * share).max(bar.h),
                ..bar
            };
            ui.exactly(|ui| ui.canvas.rounded(filled, bar.h / 2.0, look.accent));
        }
    }
    if running {
        ui.redraw_at(ui.now() + 1.0, bars);
    }

    let mut row = rows.cut_bottom(28.0);
    let (label, tone) = match (running, rounds.watch.elapsed(state.unix)) {
        (true, _) => ("Pause", Tone::Plain),
        (false, 0) => ("Start", Tone::Accent),
        (false, _) => ("Go on", Tone::Accent),
    };
    let place = row.cut_left(84.0);
    if ui.button("rounds-toggle", place, label, tone) {
        panel.actions.push(Action::Timer(Command::ToggleRounds));
    }
    row.cut_left(GAP);
    let choices = [
        (Icon::SkipForward, "Skip", Command::Skip),
        (
            Icon::ArrowCounterClockwise,
            "Start over",
            Command::ResetRounds,
        ),
    ];
    for (icon, tip, command) in choices {
        let place = row.cut_left(28.0);
        let response = ui.icon_button(("rounds", tip), place, icon, 15.0, false);
        ui.tip(&response, place, tip);
        if response.clicked {
            panel.actions.push(Action::Timer(command));
        }
        row.cut_left(4.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Key, Modifiers, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, HEIGHT);

    fn fresh() -> (State, Panel) {
        let size = Size { w: 900.0, h: 600.0 };
        let screen = Screen {
            size,
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.unix = 1_000_000;
        let panel = Panel::new(&state);
        (state, panel)
    }

    /// Does what the page asked for.
    fn obey(state: &mut State, panel: &mut Panel) -> Vec<Command> {
        let plan = Plan::new(&state.settings.timers);
        let mut commands = Vec::new();
        for action in panel.actions.drain(..) {
            let Action::Timer(command) = action else {
                panic!("{action:?}");
            };
            state.timers.obey(command.clone(), state.unix, &plan);
            commands.push(command);
        }
        commands
    }

    #[test]
    fn a_click_starts_a_quick_countdown() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        // The first of the large ones, and then one of the small ones.
        bench.click(60.0, 70.0, |ui| draw(ui, AREA, &state, &mut panel));
        let first = Command::Add {
            name: String::new(),
            length: 60_000,
        };
        assert_eq!(obey(&mut state, &mut panel), [first]);
        bench.click(100.0, 156.0, |ui| draw(ui, AREA, &state, &mut panel));
        obey(&mut state, &mut panel);
        let lengths: Vec<_> = state.timers.countdowns.iter().map(|c| c.length).collect();
        assert_eq!(lengths, [180_000, 60_000]);
    }

    #[test]
    fn a_typed_countdown_starts_with_enter() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        let mut page = |ui: &mut Ui| draw(ui, AREA, &state, &mut panel);
        bench.click(400.0, 13.0, &mut page);
        bench.send(Event::Typed("Tea 4 min".into()), &mut page);
        let enter = Event::Key {
            key: Key::Enter,
            held: Modifiers::default(),
        };
        bench.send(enter, &mut page);
        let tea = Command::Add {
            name: "Tea".into(),
            length: 240_000,
        };
        assert_eq!(obey(&mut state, &mut panel), [tea]);
        assert_eq!(panel.local.timer_text, "");
    }

    #[test]
    fn a_running_ring_moves_until_it_is_paused() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        let name = String::new();
        let length = 300_000;
        panel.actions = vec![Action::Timer(Command::Add { name, length })];
        obey(&mut state, &mut panel);
        for _ in 0..2 {
            bench.now += 5.0;
            bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        }
        let next = bench.memory.wakes.iter().map(|(time, _)| time - bench.now);
        let next = next.fold(f64::MAX, f64::min);
        assert!((0.1..1.0).contains(&next), "{next}");
        // The first button of a card that is alone is at its right.
        bench.click(388.0, 86.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert!(matches!(
            obey(&mut state, &mut panel)[..],
            [Command::Toggle(_)]
        ));
        for _ in 0..2 {
            bench.now += 5.0;
            bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        }
        assert!(bench.memory.wakes.is_empty());
    }

    #[test]
    fn seconds_are_counted_to_the_end() {
        assert_eq!(remaining(5000), "0:05");
        assert_eq!(remaining(4001), "0:05");
        assert_eq!(remaining(1), "0:01");
        assert_eq!(remaining(0), "0:00");
        assert!((next_second(4001) - 0.002).abs() < 1e-9);
        assert!((next_second(4000) - 1.001).abs() < 1e-9);
        assert_eq!(precise(62_345), "1:02.3");
    }

    #[test]
    fn every_kind_of_timer_fits_in_a_narrow_panel() {
        let (mut state, mut panel) = fresh();
        for (name, length) in [("One with a long name", 60_000), ("", 90_000), ("", 1)] {
            let name = name.into();
            panel
                .actions
                .push(Action::Timer(Command::Add { name, length }));
        }
        let more = [
            Command::ToggleStopwatch,
            Command::Lap,
            Command::ToggleRounds,
        ];
        panel.actions.extend(more.map(Action::Timer));
        obey(&mut state, &mut panel);
        for (mode, _) in MODES {
            panel.local.timers = mode;
            let area = Rect { w: 364.0, ..AREA };
            let mut bench = Bench::new(500, 168);
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            bench.now += 1.0;
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            let clean = |y| bench.target.row(y)[364..].iter().all(|p| *p == 0);
            assert!((0..168).all(clean), "{mode:?}");
        }
    }
}
