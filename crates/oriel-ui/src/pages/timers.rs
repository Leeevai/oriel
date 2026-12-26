//! Countdowns, a stopwatch, and work in rounds.

use super::entry::{self, Entry, line_scale, word_button};
use crate::{Action, Id, State, Ui, motion::FRAME, panel::Panel, widgets::Tone};
use oriel_core::{
    format,
    region::Region,
    timers::{Command, Countdown, Phase, Plan},
    when::{self, End, Wanted},
};
use oriel_draw::{Align, Color, Icon, Rect, Shape, Size, TextStyle};
use std::f32::consts::PI;

pub(crate) const HEIGHT: f32 = 168.0;
const GAP: f32 = 8.0;
const RADIUS: f32 = 14.0;
/// The least width of a countdown, and of one whose buttons are beside its name.
const CARD: f32 = 204.0;
const LOW_CARD: f32 = 232.0;
/// From this width on, its buttons are large and beside its name.
const WIDE: f32 = 340.0;
/// The least size of a quick countdown while there is nothing else.
const QUICK: (f32, f32) = (46.0, 40.0);
const FIELD: &str = "timer-field";
/// How long it takes something new to come into sight, in seconds.
const APPEAR: f32 = 0.22;
/// How long a countdown takes to its new place, in seconds.
const MOVE: f32 = 0.3;
/// How long all of them keep their places after a click, in seconds.
const HOLD: f64 = 3.0;

/// What the page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    #[default]
    Countdowns,
    Stopwatch,
    Rounds,
}

/// How they are called, also where there is little room.
const MODES: [(Mode, &str, &str); 3] = [
    (Mode::Countdowns, "Countdown", "Timer"),
    (Mode::Stopwatch, "Stopwatch", "Watch"),
    (Mode::Rounds, "Rounds", "Rounds"),
];

/// The least width for their short names.
const LEAST_MODES: f32 = 136.0;

/// The countdowns as they were shown last.
#[derive(Default)]
pub(crate) struct Shown {
    /// Which ones there were, and whether they were over.
    known: Vec<(u64, bool)>,
    /// Until when they keep that order.
    held: f64,
    /// The one that the keyboard acts on.
    keyed: Option<u64>,
}

impl Shown {
    /// Takes in how they are shown now. Returns the place of one that has to be seen:
    /// it is new or over since then, or was moved while the keyboard acts on it.
    fn update(&mut self, list: &[&Countdown]) -> Option<usize> {
        let now = list.iter().map(|countdown| (countdown.id, countdown.over));
        let known = std::mem::replace(&mut self.known, now.collect());
        if known.is_empty() {
            return None;
        }
        let new = self.known.iter().position(|one| !known.contains(one));
        let place = |list: &[(u64, bool)]| {
            let mut list = list.iter();
            list.position(|(id, _)| Some(*id) == self.keyed)
        };
        let moved = place(&self.known).filter(|at| place(&known) != Some(*at));
        new.or(moved)
    }
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let whole = area;
    let top = area.cut_top(26.0);
    area.cut_top(10.0);
    let mode = panel.local.timers;
    let shown = ui.ease_from(Id::new(("timers", mode)), 0.0, 1.0, APPEAR, whole);
    let usual = (top.w * 0.54).clamp(238.0 * ui.look.room, 280.0 * ui.look.room);
    let widths = (usual, LEAST_MODES * ui.look.type_scale);
    match mode {
        Mode::Countdowns => entry(ui, top, (widths, shown), state, panel),
        _ => {
            let w = entry::width_beside(ui, top, widths);
            modes(ui, Rect { w, ..top }, panel);
        }
    }
    ui.faded(shown, |ui| match mode {
        Mode::Countdowns => countdowns(ui, area, state, panel),
        Mode::Stopwatch => stopwatch(ui, area, state, panel),
        Mode::Rounds => rounds(ui, area, state, panel),
    });
}

/// What the page can show.
fn modes(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let style = ui.look.text(11.5).weight(550);
    let least = ui.look.type_scale.recip().clamp(0.75, 1.0);
    let mut fits = |name| {
        let width = ui.canvas.measure(name, &style, f32::MAX).w;
        width * least <= area.w / MODES.len() as f32 - 10.0
    };
    let all_fit = MODES.iter().all(|(_, name, _)| fits(name));
    let names = MODES.map(|(_, name, short)| if all_fit { name } else { short });
    let mode = panel.local.timers as usize;
    let chosen = ui.named("What to do", "", |ui| {
        ui.segments("timers", area, &names, mode)
    });
    if let Some(chosen) = chosen {
        panel.local.timers = MODES[chosen].0;
        ui.redraw_everything();
    }
}

/// The field to type a countdown into, beside what the page can show.
fn entry(
    ui: &mut Ui,
    top: Rect,
    (widths, shown): ((f32, f32), f32),
    state: &State,
    panel: &mut Panel,
) {
    let entry = Entry {
        id: FIELD,
        icon: Icon::Plus,
        hints: &["Tea 4 min, or lunch at 12:30", "Tea 4 min", "New"],
        name: "New countdown",
        verb: ("Start", Icon::Play),
    };
    let text = panel.local.timer_text.clone();
    let row = entry.share(ui, top, widths, &text);
    row.beside(ui, |ui, place| modes(ui, place, panel));
    let read = when::read(&text, state.here());
    let reading = read.as_ref().map_err(|missing| *missing).map(|wanted| {
        let [length, until] = state.promise(wanted.end);
        let both = format!("{length}, {until}");
        let short = match wanted.end {
            End::After(_) => length,
            End::At(_) => until,
        };
        vec![both, short]
    });
    let reading = (!text.trim().is_empty()).then_some(reading);
    if reading.is_some() {
        // The end moves on with every minute.
        ui.redraw_at(ui.now() + state.next_minute(), top);
    }
    let typed = ui.faded(shown, |ui| entry.show(ui, &row, &text, reading));
    if let Some(text) = typed.text {
        panel.local.timer_text = text;
    }
    if let Ok(wanted) = read
        && typed.done
    {
        panel.actions.push(Action::Timer(state.count_down(wanted)));
        panel.local.timer_text.clear();
        ui.redraw_everything();
    }
}

/// The countdowns that start with a click, as the settings have them.
fn quick(state: &State) -> impl Iterator<Item = (String, u64)> {
    let texts = state.settings.timers.quick.iter();
    texts.filter_map(|text| match when::read(text, state.here()) {
        Ok(Wanted {
            name,
            end: End::After(length),
        }) => Some((name, length)),
        _ => None,
    })
}

fn countdowns(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    if state.timers.countdowns.is_empty() {
        panel.local.countdowns = Shown::default();
        quick_tiles(ui, area, state, panel);
        return;
    }
    quick_row(ui, area.cut_bottom(24.0), state, panel);
    area.cut_bottom(GAP);
    let list = in_order(ui, area, state, &panel.local.countdowns);
    let count = list.len() as f32;
    let least = if is_low(ui, area.h) { LOW_CARD } else { CARD };
    let shared = (area.w + GAP) / count - GAP;
    let width = if count < 2.0 || shared >= least * 0.84 {
        shared
    } else {
        // The last one that fits is cut, so that one sees that there are more.
        least.min(area.w - 28.0)
    };
    let all = (width + GAP) * count - GAP;
    if let Some(at) = panel.local.countdowns.update(&list) {
        let left = (width + GAP) * at as f32;
        ui.scroll_across_to("countdowns", area, left, left + width);
    }
    ui.scroll_across("countdowns", area, all, |ui, whole| {
        let places = list.iter().enumerate().map(|(index, countdown)| {
            // They make room for a new one, and close the gap of an old one.
            let id = Id::new(("countdown", countdown.id));
            let to = (width + GAP) * index as f32;
            let left = ui.ease_from(id.part("left"), to, to, MOVE, whole);
            let width = ui.ease_from(id.part("width"), width, width, APPEAR, whole);
            let place = Rect::new(whole.x + left, whole.y, width, whole.h);
            ((to - left).abs(), id, place, *countdown)
        });
        let mut places: Vec<_> = places.collect();
        if ui.is_painting() {
            // The one that goes furthest passes in front of the others.
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let mut keyed = None;
        for (index, (_, id, place, countdown)) in places.iter().copied().enumerate() {
            let shown = ui.ease_from(id.part("shown"), 0.0, 1.0, APPEAR, place);
            if !ui.sees(place) {
                continue;
            }
            let behind = places[..index].iter();
            let covered = behind.map(|(.., other, _)| place.intersect(*other).w);
            let covered = covered.fold(0.0, f32::max);
            let content = |ui: &mut Ui| {
                if covered > 0.0 {
                    let (look, solid) = (ui.look, (covered / 24.0).min(1.0));
                    let shape = Shape::Rounded(place, RADIUS.into());
                    ui.canvas.fill(shape, look.background.faded(solid));
                    ui.canvas.outline(shape, 1.0, look.line.faded(solid));
                }
                ui.thing(&called(countdown), place, |ui| {
                    card(ui, id, place, countdown, state, panel);
                });
            };
            let ((), has_keys) = ui.with_keys(|ui| ui.exactly(|ui| ui.faded(shown, content)));
            keyed = keyed.or(has_keys.then_some(countdown.id));
        }
        if !ui.is_painting() {
            panel.local.countdowns.keyed = keyed;
        }
    });
}

/// The countdowns in the order in which they matter. After a click, all of them stay
/// where they are for a moment, so that the next click is for the same one.
fn in_order<'a>(ui: &mut Ui, area: Rect, state: &'a State, shown: &Shown) -> Vec<&'a Countdown> {
    let mut list = state.timers.in_order();
    let pointer = ui.memory.pointer;
    let on_it = ui.memory.tabbed().is_some() || pointer.is_some_and(|at| area.contains(at));
    if on_it && ui.now() < shown.held {
        list.sort_by_key(|countdown| shown.known.iter().position(|(id, _)| *id == countdown.id));
        ui.redraw_at(shown.held, area);
    }
    list
}

/// The name of a countdown, or what is there in place of one.
fn called(countdown: &Countdown) -> String {
    match (countdown.name.as_str(), countdown.over) {
        ("", true) => "Time is up".into(),
        ("", false) => format::length(countdown.length),
        (name, _) => name.into(),
    }
}

/// Whether a card is too low for a name, a note and buttons below each other.
fn is_low(ui: &Ui, height: f32) -> bool {
    height < 34.0 * line_scale(ui) + 24.0 + 18.0
}

/// One countdown: a ring with what is left, its name, and what can be done.
fn card(ui: &mut Ui, id: Id, area: Rect, countdown: &Countdown, state: &State, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let (scale, low) = (line_scale(ui), is_low(ui, area.h));
    let mut inside = area.inset_xy(11.0, 9.0);
    // Its name needs some room beside the ring.
    let needed = 13.0 + 72.0 * scale + if low { 64.0 } else { 0.0 };
    let side = (inside.w - needed).clamp(52.0, 82.0).min(inside.h);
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
    let (side, gap) = if wide && !low {
        (36.0, 8.0)
    } else if low {
        (24.0, 3.0)
    } else {
        // They stand closer where there is little room.
        let side = ((inside.w + 8.0) / 3.0).min(24.0);
        (side, ((inside.w + 8.0) / 3.0 - side).min(3.0))
    };
    let row = side * 3.0 + gap * 2.0;
    let beside = wide || low;
    let height = 34.0 * scale + if beside { 2.0 } else { 30.0 };
    let mut rows = inside.centered(inside.w, height);
    let mut buttons = if beside {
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
    let name = called(countdown);
    let line = rows.cut_top(19.0 * scale);
    let style = look.bold(if wide { 15.0 } else { 13.5 });
    ui.running_text(id.part("name"), line, &name, &style, true);
    let note = if countdown.over {
        format!("after {length}")
    } else if running {
        format!("until {}", state.clock_in(left))
    } else {
        String::from("paused")
    };
    ui.text(rows.cut_top(15.0 * scale), &note, &look.dim(11.0).digits());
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
        let large = side > 30.0;
        if large {
            ui.canvas.rounded(place, side * 0.36, look.fill);
        }
        let size = if large { 16.0 } else { 14.0 };
        let response = ui.icon_button(id.part(tip), place, icon, size, false);
        ui.tip(&response, place, tip);
        if response.clicked {
            panel.actions.push(Action::Timer(command));
            panel.local.countdowns.held = ui.now() + HOLD;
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
    let style = look.bold(area.w * 0.24).digits().align(Align::Center);
    // Hours need more room than minutes, and nothing may touch the ring.
    let width = ui.canvas.measure(&text, &style, f32::MAX).w;
    let size = style.size * (area.w * 0.74 / width).min(1.0);
    let style = TextStyle { size, ..style };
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
    let seconds = left.div_ceil(1000);
    if seconds >= 100 * 3600 {
        return format!("{} d {} h", seconds / 86_400, seconds % 86_400 / 3600);
    }
    format::duration(seconds as f64)
}

/// How long it takes until [`remaining`] says something else, in seconds.
pub(crate) fn next_second(left: u64) -> f64 {
    let part = left % 1000;
    (if part == 0 { 1000 } else { part }) as f64 / 1000.0 + 0.001
}

/// A length as a number with its unit.
fn parts(length: u64) -> (String, &'static str) {
    match length / 1000 {
        seconds if seconds < 60 => (seconds.to_string(), "s"),
        seconds if seconds < 3600 && seconds % 60 == 0 => ((seconds / 60).to_string(), "min"),
        seconds if seconds < 3600 => (format::duration(seconds as f64), "min"),
        seconds if seconds > 86_400 && seconds % 86_400 == 0 => {
            ((seconds / 86_400).to_string(), "d")
        }
        seconds if seconds % 3600 == 0 => ((seconds / 3600).to_string(), "h"),
        seconds => (
            format!("{}:{:02}", seconds / 3600, seconds % 3600 / 60),
            "h",
        ),
    }
}

/// How a number and its unit are put into a small space.
#[derive(Clone, Copy)]
struct Amount {
    /// The size of the number. The unit is about half as large.
    size: f32,
    /// Whether the unit is below the number.
    stacked: bool,
}

impl Amount {
    /// The largest way to put all of these into the same space.
    fn fitting(ui: &mut Ui, lengths: impl Iterator<Item = u64>, space: Size) -> Self {
        const LARGEST: f32 = 22.0;
        let look = ui.look;
        let (large, small) = (look.bold(LARGEST).digits(), look.dim(LARGEST * 0.55));
        let mut widest = [1.0_f32; 2];
        for length in lengths {
            let (number, unit) = parts(length);
            let number = ui.canvas.measure(&number, &large, f32::MAX).w;
            let unit = ui.canvas.measure(unit, &small, f32::MAX).w;
            widest[0] = widest[0].max(number + 4.0 + unit);
            widest[1] = widest[1].max(number.max(unit));
        }
        let heights = [large.size * 1.2, large.size * 1.75];
        let share = |way: usize| (space.w / widest[way]).min(space.h / heights[way]).min(1.0);
        let stacked = share(0) < 0.8 && share(1) > share(0);
        let size = LARGEST * share(usize::from(stacked));
        Self { size, stacked }
    }

    /// Writes one into the middle of `area`, a bit smaller while it is pressed.
    fn draw(self, ui: &mut Ui, area: Rect, length: u64, scale: f32) {
        let (look, size) = (ui.look, self.size * scale);
        let (number, unit) = parts(length);
        let (large, small) = (look.bold(size).digits(), look.dim(size * 0.55));
        if self.stacked {
            let mut rows = area.centered(area.w, large.size * 1.75);
            let place = rows.cut_top(large.size * 1.1);
            ui.text(place, &number, &large.align(Align::Center));
            ui.text(rows, unit, &small.align(Align::Center));
            return;
        }
        let number_width = ui.canvas.measure(&number, &large, f32::MAX).w;
        let unit_width = ui.canvas.measure(unit, &small, f32::MAX).w;
        let mut row = area.centered(number_width + 4.0 + unit_width, large.size * 1.3);
        ui.text(row.cut_left(number_width + 1.0), &number, &large);
        row.cut_left(3.0);
        // Both stand on the same line.
        row.cut_top(large.size * 0.36);
        row.w += 2.0;
        ui.text(row, unit, &small);
    }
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
    let name_height = if quick.iter().any(|(name, _)| !name.is_empty()) {
        14.0 * line_scale(ui)
    } else {
        0.0
    };
    let space = Size {
        w: (area.w + GAP) / columns as f32 - GAP - 12.0,
        h: height - 8.0 - name_height,
    };
    let amount = Amount::fitting(ui, quick.iter().map(|(_, length)| *length), space);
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
                    let height = name_height + amount.size * look.type_scale * 1.2;
                    inside = place.centered(place.w - 12.0, height);
                    let style = look.dim(11.0).align(Align::Center);
                    ui.text(inside.cut_top(name_height), name, &style);
                }
                ui.silent(|ui| amount.draw(ui, inside, *length, 1.0 - 0.06 * give));
                let said = format::length(*length);
                ui.about(id, |part| {
                    part.name = format!("{name} {said}").trim().into()
                });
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

/// What a button says that starts something, or holds it.
fn toggle(running: bool, elapsed: u64) -> ((&'static str, Icon), Tone) {
    match (running, elapsed) {
        (true, _) => (("Pause", Icon::Pause), Tone::Plain),
        (false, 0) => (("Start", Icon::Play), Tone::Accent),
        (false, _) => (("Go on", Icon::Play), Tone::Accent),
    }
}

fn stopwatch(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let stopwatch = &state.timers.stopwatch;
    let elapsed = stopwatch.watch.elapsed(state.unix);
    let running = stopwatch.watch.is_running();
    if area.w >= 320.0 * look.type_scale {
        let side = area.cut_right((area.w * 0.38).clamp(120.0, 210.0));
        area.cut_right(GAP);
        laps(ui, side, 12.0, state);
    } else if !stopwatch.laps.is_empty() {
        // There is no room for laps that are not there yet.
        let side = area.cut_right(area.w * 0.45);
        area.cut_right(GAP);
        laps(ui, side, 9.0, state);
    }
    ui.canvas.rounded(area, RADIUS, look.card);

    let inside = area.inset_xy(9.0, 10.0);
    let time_height = (54.0 * line_scale(ui)).min(inside.h - 28.0 - 4.0);
    let gap = (inside.h - 28.0 - time_height).min(14.0);
    let mut rows = inside.centered(inside.w, time_height + gap + 28.0);
    let time = rows.cut_top(time_height);
    let seconds = format::duration((elapsed / 1000) as f64);
    let tenth = state.region().plain(&format!(".{}", elapsed / 100 % 10));
    let mut widths = |size: f32| {
        let (large, small) = (look.bold(size).digits(), look.dim(size * 0.55).digits());
        let width = ui.canvas.measure(&seconds, &large, f32::MAX).w;
        let small_width = ui.canvas.measure(&tenth, &small, f32::MAX).w;
        (large, small, width, small_width)
    };
    let (large, _, width, small_width) = widths(44.0);
    let share = (time.w / (width + small_width + 4.0)).min(time.h / (large.size * 1.2));
    let (large, small, width, small_width) = widths(44.0 * share.min(1.0));
    let mut line = time.centered(width + small_width + 4.0, time.h);
    ui.says(
        time,
        || seconds.clone(),
        |ui| {
            ui.text(line.cut_left(width + 1.0), &seconds, &large);
            // Both stand on the same line.
            let line = line.shifted(0.0, (large.size - small.size) * 0.42);
            ui.text(line, &tenth, &small);
        },
    );
    if running {
        let next = 100 - elapsed % 100;
        ui.redraw_at(ui.now() + next as f64 / 1000.0 + 0.001, time);
    }

    let row = rows.cut_bottom(28.0);
    let mut row = row.centered(176.0_f32.min(row.w), 28.0).columns(2, GAP);
    let (left, right) = (row.next().unwrap_or(area), row.next().unwrap_or(area));
    let (words, tone) = toggle(running, elapsed);
    if word_button(ui, "stopwatch-toggle", right, words, tone) {
        panel.actions.push(Action::Timer(Command::ToggleStopwatch));
    }
    let (words, command) = if running || elapsed == 0 {
        (("Lap", Icon::Flag), Command::Lap)
    } else {
        let again = Icon::ArrowCounterClockwise;
        (("Reset", again), Command::ResetStopwatch)
    };
    let usable = elapsed > 0;
    let shown = ui.ease_bool(Id::new("stopwatch-usable"), usable, left);
    ui.faded(0.4 + 0.6 * shown, |ui| {
        if word_button(ui, "stopwatch-other", left, words, Tone::Plain) && usable {
            panel.actions.push(Action::Timer(command));
        }
    });
}

/// Every lap, with the one that goes on at the top.
fn laps(ui: &mut Ui, area: Rect, edge: f32, state: &State) {
    let row_height = 21.0 * line_scale(ui);
    let (look, region) = (ui.look, state.region());
    ui.canvas.rounded(area, RADIUS, look.card);
    let stopwatch = &state.timers.stopwatch;
    let elapsed = stopwatch.watch.elapsed(state.unix);
    let inside = area.inset_xy(edge, 7.0);
    if stopwatch.laps.is_empty() {
        let style = look.dim(11.5).align(Align::Center);
        ui.text(inside, "Laps go here", &style);
        return;
    }
    let times: Vec<u64> = stopwatch.lap_times().collect();
    let last = times.len() + 1;
    let current = elapsed - stopwatch.laps.last().copied().unwrap_or(0);
    let mut style = look.text(12.0).digits();
    let small = look.dim(10.5);
    let mut width = |text: &str, style: &TextStyle| ui.canvas.measure(text, style, f32::MAX).w;
    let longest = times
        .iter()
        .chain([&current])
        .max()
        .map(|time| precise(*time, region));
    let longest = longest.unwrap_or_default();
    // The number, the sign and the time always fit beside each other.
    let needed = width(&last.to_string(), &style) + width(&longest, &style) + 2.0;
    style.size *= ((inside.w - 24.0) / needed).min(1.0);
    let time_width = width(&longest, &style).ceil();
    // Where there is little room, a sign says the same as the word.
    let room = inside.w - time_width - 14.0;
    let word_width = MARKS.map(|(word, ..)| width(word, &small)).into_iter();
    let word_width = word_width.fold(0.0, f32::max).ceil();
    let name = format!("Lap {last}");
    let has_words = width(&last.to_string(), &style) + word_width <= room;
    let mark_width = if has_words { word_width } else { 10.0 };
    let is_named = width(&name, &style) + mark_width <= room;
    let height = row_height * last as f32;
    ui.scroll("laps", inside, height, |ui, whole| {
        for (index, time) in std::iter::once(&current).chain(&times).enumerate() {
            let top = whole.y + row_height * index as f32;
            let mut row = Rect::new(whole.x, top, whole.w, row_height);
            if !ui.sees(row) {
                continue;
            }
            let mark = if index == 0 {
                None
            } else {
                mark(*time, &times)
            };
            let color = match (index, mark) {
                (0, _) => look.dim,
                (_, Some(Mark::Fastest)) => look.good,
                (_, Some(Mark::Slowest)) => look.bad,
                _ => look.text,
            };
            let style = TextStyle { color, ..style };
            let number = (last - index).to_string();
            let said = || {
                let said = format!("Lap {number}, {}", precise(*time, region));
                match mark {
                    Some(mark) => said + ", " + MARKS[mark as usize].0,
                    None => said,
                }
            };
            ui.says(row, said, |ui| {
                let place = row.cut_right(time_width);
                ui.text(place, &precise(*time, region), &style.align(Align::Right));
                if index == 0 && stopwatch.watch.is_running() {
                    ui.redraw_at(ui.now() + 0.1, place);
                }
                row.cut_right(7.0);
                if let Some(mark) = mark {
                    let (word, icon) = MARKS[mark as usize];
                    let place = row.cut_right(mark_width);
                    if has_words {
                        let style = TextStyle { color, ..small };
                        ui.text(place, word, &style.align(Align::Right));
                    } else {
                        let place = place.centered(10.0, 10.0);
                        ui.canvas.icon(place, icon, look.icons, color);
                    }
                }
                let lap = if is_named { "Lap " } else { "" };
                ui.text(row, &format!("{lap}{number}"), &style);
            });
        }
    });
}

/// What is to say about a lap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Fastest,
    Slowest,
}

/// How these are called, and a sign for each.
const MARKS: [(&str, Icon); 2] = [("fastest", Icon::CaretUp), ("slowest", Icon::CaretDown)];

/// Whether a lap is the fastest or the slowest one of some that are not all the same.
fn mark(time: u64, times: &[u64]) -> Option<Mark> {
    let (best, worst) = (times.iter().min()?, times.iter().max()?);
    match time {
        _ if best == worst => None,
        time if time == *best => Some(Mark::Fastest),
        time if time == *worst => Some(Mark::Slowest),
        _ => None,
    }
}

/// A length with tenths of seconds, such as `1:02.3`.
fn precise(length: u64, region: Region) -> String {
    let seconds = format::duration((length / 1000) as f64);
    region.plain(&format!("{seconds}.{}", length / 100 % 10))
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
    let scale = line_scale(ui);
    let is_narrow = area.w < 330.0 * scale;
    let edge = (area.h * 0.09).clamp(8.0, 11.0);
    let mut inside = area.inset_xy(if is_narrow { 11.0 } else { 14.0 }, edge);
    // The words need about as much room as the ring.
    let side = if is_narrow { inside.w * 0.42 } else { inside.h };
    let side = side.min(inside.h);
    let place = inside.cut_left(side).centered(side, side);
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
    inside.cut_left(if is_narrow { 12.0 } else { 20.0 });

    let button = if inside.h < 90.0 { 26.0 } else { 28.0 };
    let heights = [22.0 * scale, 16.0 * scale, 5.0, button];
    let needed: f32 = heights.iter().sum();
    let gaps = (inside.h - needed).clamp(0.0, 23.0);
    let mut rows = inside.centered(inside.w, needed + gaps);
    let mut line = rows.cut_top(heights[0]);
    let next = rounds.next(&plan);
    let then = format!(
        "then {}, {}",
        phase_name(next).to_lowercase(),
        format::length(plan.length(next))
    );
    let name = phase_name(rounds.phase);
    let style = look.bold(17.0);
    let width = ui.canvas.measure(name, &style, f32::MAX).w;
    let size = style.size * (line.w / width).min(1.0);
    let style = TextStyle { size, ..style };
    ui.text(line.cut_left(width + 1.0), name, &style);
    line.cut_left(13.0);
    let dim = look.dim(11.0);
    if ui.canvas.measure(&then, &dim, f32::MAX).w <= line.w {
        ui.text(line, &then, &dim.align(Align::Right));
    }
    let count = plan.rounds.max(1);
    let round = (rounds.done + u32::from(rounds.phase == Phase::Work)).clamp(1, count);
    let short = format!("Round {round} of {count}");
    let long = format!("{short}, until {}", state.clock_in(left));
    let notes = if running {
        &[&*long, &*short][..]
    } else {
        &[&*short]
    };
    let dim = dim.digits();
    let note = ui.fitting(notes, &dim, rows.w);
    ui.text(rows.cut_top(heights[1]), note, &dim);

    // A bar for every round, which fills while it lasts.
    rows.cut_top(gaps * 0.4);
    let bars = rows.cut_top(heights[2]);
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

    let mut row = rows.cut_bottom(heights[3]);
    let (words, tone) = toggle(running, rounds.watch.elapsed(state.unix));
    // The other two buttons need the rest.
    let place = row.cut_left((row.w - 64.0).min(84.0 * scale));
    if word_button(ui, "rounds-toggle", place, words, tone) {
        panel.actions.push(Action::Timer(Command::ToggleRounds));
    }
    row.cut_left(if is_narrow { 4.0 } else { GAP });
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
    use oriel_core::settings::{Numbers, Settings};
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
    fn what_cannot_be_read_does_not_start() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        let mut page = |ui: &mut Ui| draw(ui, AREA, &state, &mut panel);
        bench.click(400.0, 13.0, &mut page);
        bench.send(Event::Typed("Tea at 25:00".into()), &mut page);
        let held = Modifiers::default();
        let key = Key::Enter;
        bench.send(Event::Key { key, held }, &mut page);
        // Where the button would be
        bench.click(480.0, 13.0, &mut page);
        assert!(panel.actions.is_empty());
        assert_eq!(panel.local.timer_text, "Tea at 25:00");
    }

    #[test]
    fn the_field_grows_over_the_tabs_while_somebody_types() {
        let (state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        let rest = |bench: &mut Bench, panel: &mut Panel| {
            for _ in 0..10 {
                bench.paint(|ui| draw(ui, AREA, &state, panel));
                bench.now += 0.1;
            }
        };
        bench.click(400.0, 13.0, |ui| draw(ui, AREA, &state, &mut panel));
        let text = Event::Typed("Tea 4".into());
        bench.send(text, |ui| draw(ui, AREA, &state, &mut panel));
        rest(&mut bench, &mut panel);
        // The stopwatch would be here.
        bench.click(130.0, 13.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.local.timers, Mode::Countdowns);
        // A click somewhere else brings the tabs back, and leaves the text.
        bench.click(250.0, 100.0, |ui| draw(ui, AREA, &state, &mut panel));
        rest(&mut bench, &mut panel);
        bench.click(130.0, 13.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.local.timers, Mode::Stopwatch);
        assert_eq!(panel.local.timer_text, "Tea 4");
    }

    #[test]
    fn the_fastest_and_the_slowest_lap_are_named() {
        let times = [50, 40, 60, 40];
        let marks = times.map(|time| mark(time, &times));
        let fastest = Some(Mark::Fastest);
        assert_eq!(marks, [None, fastest, Some(Mark::Slowest), fastest]);
        assert_eq!(mark(50, &[50]), None, "there is nothing to compare it to");
        assert_eq!(mark(50, &[50, 50]), None);
    }

    #[test]
    fn tenths_have_the_sign_of_the_region() {
        let (mut state, mut panel) = fresh();
        state.settings.general.numbers = Numbers::Comma;
        panel.local.timers = Mode::Stopwatch;
        panel.actions = vec![Action::Timer(Command::ToggleStopwatch)];
        obey(&mut state, &mut panel);
        state.unix += 51_900;
        panel.actions = vec![Action::Timer(Command::Lap)];
        obey(&mut state, &mut panel);
        let mut bench = Bench::new(500, 168);
        let spoken = bench.describe(|ui| draw(ui, AREA, &state, &mut panel));
        let spoken = spoken.to_string();
        assert!(spoken.contains("Lap 1, 0:51,9"), "{spoken}");
    }

    #[test]
    fn a_long_time_is_shown_in_days() {
        assert_eq!(remaining(99 * 3_600_000), "99:00:00");
        assert_eq!(remaining(100 * 3_600_000), "4 d 4 h");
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

    /// Paints until everything has come to rest, and returns the order of the countdowns.
    fn rest(bench: &mut Bench, state: &State, panel: &mut Panel) -> Vec<u64> {
        for _ in 0..80 {
            bench.paint(|ui| draw(ui, AREA, state, panel));
            bench.now += 0.01;
        }
        panel.local.countdowns.known.iter().map(|c| c.0).collect()
    }

    #[test]
    fn what_is_over_comes_first_and_into_sight() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        for (id, seconds) in [2, 2700, 3000, 1200].into_iter().enumerate() {
            let (name, length) = (format!("{}", id + 1), seconds * 1000);
            let add = Command::Add { name, length };
            panel.actions.push(Action::Timer(add));
            obey(&mut state, &mut panel);
            rest(&mut bench, &state, &mut panel);
        }
        let left = |bench: &mut Bench, panel: &mut Panel, state: &State| {
            bench.paint(|ui| {
                let mut first = 0.0;
                ui.scroll_across("countdowns", AREA, 900.0, |_, whole| first = whole.x);
                draw(ui, AREA, state, panel);
                first
            })
        };
        panel.actions.push(Action::Timer(Command::Remove(1)));
        obey(&mut state, &mut panel);
        let name = "Long".into();
        let add = Command::Add {
            name,
            length: 9_000_000,
        };
        panel.actions.push(Action::Timer(add));
        obey(&mut state, &mut panel);
        assert_eq!(rest(&mut bench, &state, &mut panel), [4, 2, 3, 5]);
        let far = left(&mut bench, &mut panel, &state);
        assert!(far < -200.0, "the new one is the last one: {far}");
        state.unix += 2_700_000;
        let plan = Plan::new(&state.settings.timers);
        assert_eq!(state.timers.tick(state.unix, &plan).len(), 2);
        assert_eq!(rest(&mut bench, &state, &mut panel)[2..], [3, 5]);
        assert_eq!(left(&mut bench, &mut panel, &state), 0.0);
    }

    #[test]
    fn countdowns_stay_under_the_pointer_after_a_click() {
        let (mut state, mut panel) = fresh();
        let mut bench = Bench::new(500, 168);
        for length in [600_000, 300_000] {
            let name = String::new();
            panel
                .actions
                .push(Action::Timer(Command::Add { name, length }));
        }
        obey(&mut state, &mut panel);
        assert_eq!(rest(&mut bench, &state, &mut panel), [2, 1]);
        // The first button of the first one.
        bench.click(112.0, 106.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(obey(&mut state, &mut panel), [Command::Toggle(2)]);
        assert_eq!(rest(&mut bench, &state, &mut panel), [2, 1]);
        bench.now += HOLD;
        assert_eq!(rest(&mut bench, &state, &mut panel), [1, 2]);
        // Going on with it brings it back as soon as the pointer is gone.
        bench.click(362.0, 106.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(obey(&mut state, &mut panel), [Command::Toggle(2)]);
        assert_eq!(rest(&mut bench, &state, &mut panel), [1, 2]);
        bench.send(Event::Left, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(rest(&mut bench, &state, &mut panel), [2, 1]);
    }

    #[test]
    fn seconds_are_counted_to_the_end() {
        assert_eq!(remaining(5000), "0:05");
        assert_eq!(remaining(4001), "0:05");
        assert_eq!(remaining(1), "0:01");
        assert_eq!(remaining(0), "0:00");
        assert!((next_second(4001) - 0.002).abs() < 1e-9);
        assert!((next_second(4000) - 1.001).abs() < 1e-9);
        assert_eq!(precise(62_345, Region::USUAL), "1:02.3");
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
        let sizes = [(364.0, HEIGHT), (248.0, HEIGHT), (248.0, HEIGHT * 0.8)];
        for ((mode, ..), (w, h)) in MODES
            .iter()
            .flat_map(|mode| sizes.map(|size| (*mode, size)))
        {
            panel.local.timers = mode;
            let area = Rect::new(0.0, 0.0, w, h);
            let mut bench = Bench::new(500, 168);
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            bench.now += 1.0;
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            let (w, h) = (w as usize, h.ceil() as usize);
            let clean = |y| {
                let from = if y < h { w } else { 0 };
                bench.target.row(y)[from..].iter().all(|p| *p == 0)
            };
            assert!((0..168).all(clean), "{mode:?} at {w} x {h}");
        }
    }

    #[test]
    fn countdowns_fill_a_wide_panel() {
        let (mut state, mut panel) = fresh();
        for length in [60_000, 120_000, 180_000, 240_000] {
            let name = String::new();
            let add = Command::Add { name, length };
            panel.actions.push(Action::Timer(add));
        }
        obey(&mut state, &mut panel);
        let area = Rect { w: 884.0, ..AREA };
        let mut bench = Bench::new(884, 168);
        for _ in 0..2 {
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            bench.now += 1.0;
        }
        // The last one ends where the page does.
        assert!(bench.target.row(86)[870..880].iter().all(|p| *p != 0));
    }

    #[test]
    fn a_small_field_opens_without_leaving_anything_behind() {
        let (state, mut panel) = fresh();
        let area = Rect::new(0.0, 0.0, 248.0, HEIGHT);
        let mut bench = Bench::new(300, 168);
        bench.click(235.0, 13.0, |ui| draw(ui, area, &state, &mut panel));
        bench.settle(|ui| draw(ui, area, &state, &mut panel));
        let typed = Event::Typed("Tea 4 min".into());
        bench.send(typed, |ui| draw(ui, area, &state, &mut panel));
        assert_eq!(panel.local.timer_text, "Tea 4 min");
        for _ in 0..12 {
            bench.now += 0.02;
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
        }
        let clean = |y| bench.target.row(y)[248..].iter().all(|p| *p == 0);
        assert!((0..168).all(clean));
    }

    #[test]
    fn the_buttons_of_the_rounds_do_not_cover_each_other() {
        let (state, mut panel) = fresh();
        panel.local.timers = Mode::Rounds;
        for (w, y) in [(248.0, 135.0), (500.0, 135.0)] {
            let area = Rect { w, ..AREA };
            let mut found = Vec::new();
            for x in (100..w as i32).step_by(3) {
                let mut bench = Bench::new(500, 168);
                bench.click(x as f32, y, |ui| draw(ui, area, &state, &mut panel));
                let clicked = panel.actions.drain(..);
                found.extend(clicked.filter_map(|action| match action {
                    Action::Timer(command) => Some(command),
                    _ => None,
                }));
            }
            found.dedup();
            let all = [Command::ToggleRounds, Command::Skip, Command::ResetRounds];
            assert_eq!(found, all, "{w}");
        }
    }
}
