//! Things to count, and the days until something.

use super::entry::{Entry, line_scale};
use crate::{
    Action, Event, Id, Key, Modifiers, State, Ui, look::Look, panel::Panel, widgets::each,
};
use jiff::civil::Date;
use oriel_core::{
    calendar,
    counters::{self, Command, Counter, Tally, What},
    region::Region,
};
use oriel_draw::{Align, Color, Icon, Paint, Path, Point, Rect, Shape, TextStyle};
use std::f32::consts::TAU;

pub(crate) const HEIGHT: f32 = 168.0;
const GAP: f32 = 8.0;
const RADIUS: f32 = 14.0;
/// The least width of a card.
const CARD: f32 = 138.0;
const FIELD: &str = "counter-field";
/// How long it takes something new to come into sight, in seconds.
const APPEAR: f32 = 0.22;
/// How long the level takes to rise, in seconds.
const RISE: f32 = 0.7;
/// What is offered while there is nothing to count.
const IDEAS: [&str; 4] = [
    "Water 8 glasses",
    "Coffee a day",
    "Push-ups 50",
    "New Year 1 January",
];

/// The words that are being typed.
#[derive(Default)]
pub(crate) struct Draft {
    text: String,
    /// The counter that they change. Otherwise, they make a new one.
    id: Option<u64>,
    /// How many counters there were in the last pass.
    known: usize,
}

/// What can be done with a counter.
enum Task {
    Rewrite,
    Obey(Command),
}

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let top = area.cut_top(26.0);
    area.cut_top(10.0);
    entry(ui, top, state, panel);
    if state.counters.list.is_empty() {
        ideas(ui, area, state, panel);
    } else {
        cards(ui, area, state, panel);
    }
}

/// How many goals are reached, in a word and in more of them.
fn summary(state: &State) -> (&'static str, String) {
    let goals = state.counters.list.iter().filter_map(|counter| {
        let What::Tally(tally) = &counter.what else {
            return None;
        };
        (tally.has_goal() && tally.daily).then(|| tally.is_enough())
    });
    let (mut all, mut reached) = (0, 0);
    for enough in goals {
        all += 1;
        reached += usize::from(enough);
    }
    match (all, reached) {
        _ if state.counters.list.is_empty() => ("Count something", String::new()),
        (0, _) => ("Counters", String::new()),
        (all, reached) if all == reached => ("All done", String::from("for today")),
        (1, _) => ("Today", String::from("1 goal")),
        (all, reached) => ("Today", format!("{reached} of {all} goals")),
    }
}

/// The field to type a counter into, beside how far the others are.
fn entry(ui: &mut Ui, top: Rect, state: &State, panel: &mut Panel) {
    let text = panel.local.counter.text.clone();
    let changes = panel.local.counter.id.is_some();
    let example = example(state.region());
    let entry = Entry {
        id: FIELD,
        icon: if changes {
            Icon::PencilSimple
        } else {
            Icon::Plus
        },
        hints: &[example, "Water 8 glasses", "Water 8", "New"],
        name: if changes {
            "Change the counter"
        } else {
            "New counter"
        },
        verb: (if changes { "Change" } else { "Add" }, Icon::Check),
    };
    let (title, more) = summary(state);
    let style = ui.look.bold(13.5);
    let title_width = ui.canvas.measure(title, &style, f32::MAX).w + 9.0;
    let least = title_width.max(92.0 * ui.look.type_scale);
    let usual = top.w - (top.w * 0.5).max(210.0) - GAP;
    let row = entry.share(ui, top, (usual.max(least), least), &text);
    row.beside(ui, |ui, mut place| {
        place.cut_left(2.0);
        ui.text(place.cut_left(title_width - 2.0), title, &style);
        let style = ui.look.dim(12.0).digits();
        let short = more.trim_end_matches(" goals");
        let more = ui.fitting(&[&more, short, ""], &style, place.w);
        ui.text(place, more, &style);
    });
    let read = counters::read(&text, state.here());
    let reading = read.as_ref().map_err(|wrong| *wrong);
    let reading = reading.map(|(_, what)| promise(what, state));
    let reading = (!text.trim().is_empty()).then_some(reading);
    let typed = entry.show(ui, &row, &text, reading);
    let draft = &mut panel.local.counter;
    if let Some(text) = typed.text {
        draft.text = text;
    }
    if draft.text.is_empty() {
        draft.id = None;
        return;
    }
    if let Ok((name, what)) = read
        && typed.done
    {
        let command = match draft.id.take() {
            Some(id) => Command::Change { id, name, what },
            None => Command::Add { name, what },
        };
        draft.text.clear();
        panel.actions.push(Action::Counter(command));
        ui.redraw_everything();
    }
}

/// What can be typed here.
fn example(region: Region) -> &'static str {
    if region.month_first {
        "Water 8 glasses, or Trip Feb 14"
    } else {
        "Water 8 glasses, or Trip 14 Feb"
    }
}

/// What comes of something that was typed, in many words and in a few.
fn promise(what: &What, state: &State) -> Vec<String> {
    let (region, today) = (state.region(), state.time.date());
    match what {
        What::Tally(tally) if tally.has_goal() => {
            let every = if tally.daily { "a day" } else { "in total" };
            let goal = format!("{} {}", tally.goal.written(region), tally.unit);
            let short = format!("{} {every}", goal.trim_end());
            let step = tally.step.written(region);
            let shortest = format!("{} {every}", tally.goal.written(region));
            vec![format!("{short}, {step} at a time"), short, shortest]
        }
        What::Tally(tally) if tally.daily => {
            vec!["No goal, from 0 every day".into(), "No goal".into()]
        }
        What::Tally(_) => vec!["No goal".into()],
        What::Date(date) => {
            let left = days_left(date.days(today), region);
            match date {
                counters::Date::Once(day) => {
                    let [long, short] = written(*day, today, region);
                    vec![format!("{long}, {left}"), short, left]
                }
                counters::Date::Yearly(month, day) => {
                    let month = calendar::month_name(*month);
                    let every = |month| format!("every {}", region.day(*day, month));
                    vec![
                        format!("{}, {left}", every(month)),
                        every(&month[..3]),
                        left,
                    ]
                }
            }
        }
    }
}

/// When something is, seen from today.
fn days_left(days: i32, region: Region) -> String {
    let count = region.short(&days.unsigned_abs().to_string());
    match days {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        2.. => format!("in {count} days"),
        _ => format!("{count} days ago"),
    }
}

/// Things that many people count, to start with.
fn ideas(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let columns = if area.w / IDEAS.len() as f32 > 88.0 * line_scale(ui) {
        IDEAS.len()
    } else {
        2
    };
    let rows = area.rows(IDEAS.len() / columns, GAP);
    let places = rows.flat_map(|row| row.columns(columns, GAP));
    for (place, text) in places.zip(IDEAS) {
        if let Ok((name, what)) = counters::read(text, state.here()) {
            let counter = Counter { id: 0, name, what };
            if idea(ui, place, &counter, state) {
                let Counter { name, what, .. } = counter;
                let command = Command::Add { name, what };
                panel.actions.push(Action::Counter(command));
            }
        }
    }
}

/// Shows something to count. Returns whether somebody wants to.
fn idea(ui: &mut Ui, place: Rect, counter: &Counter, state: &State) -> bool {
    let (look, scale, region) = (ui.look, line_scale(ui), state.region());
    ui.canvas.rounded(place, RADIUS, look.card);
    let id = Id::new(("idea", &counter.name));
    let response = ui.tile(id, place, RADIUS);
    let give = ui.pressed(id, &response, place);
    let icon = icon(counter);
    let notes = match &counter.what {
        What::Tally(tally) if !tally.has_goal() => vec![String::from("every day")],
        What::Tally(tally) => {
            let goal = tally.goal.written(region);
            let short = format!("{goal} a day");
            vec![
                format!("{goal} {} a day", tally.unit).replace("  ", " "),
                short,
            ]
        }
        What::Date(date) => vec![days_left(date.days(state.time.date()), state.region())],
    };
    let (title, note) = (look.bold(12.5), look.dim(11.0));
    let lines = 34.0 * scale;
    let is_high = place.h >= lines + 38.0;
    let size = if is_high { 24.0 } else { 20.0 } * (1.0 - 0.08 * give);
    let (mut rows, align) = if is_high {
        let mut rows = place.centered(place.w - 12.0, lines + 38.0);
        let mark = rows.cut_top(30.0).centered(size, size);
        ui.canvas.icon(mark, icon, look.icons, color(icon, look));
        rows.cut_top(8.0);
        (rows, Align::Center)
    } else {
        let mut rows = place.inset_xy(10.0, 0.0);
        let width = ui.canvas.measure(&counter.name, &title, f32::MAX).w;
        // The name is worth more than the picture.
        if width + 28.0 <= rows.w {
            let mark = rows.cut_left(20.0).centered(size, size);
            ui.canvas.icon(mark, icon, look.icons, color(icon, look));
            rows.cut_left(8.0);
        }
        (rows.centered(rows.w, lines), Align::Left)
    };
    ui.text(
        rows.cut_top(18.0 * scale),
        &counter.name,
        &title.align(align),
    );
    let notes: Vec<&str> = notes.iter().map(String::as_str).collect();
    let text = ui.fitting(&notes, &note, rows.w);
    ui.text(rows, text, &note.align(align));
    response.clicked
}

fn cards(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let list = &state.counters.list;
    // Larger text needs more room, but one has to see that there are more.
    let least = (CARD * line_scale(ui)).min(area.w - 28.0);
    let width = each(list.len(), area.w, GAP, (least, f32::MAX));
    let all = (width + GAP) * list.len() as f32 - GAP;
    let known = std::mem::replace(&mut panel.local.counter.known, list.len());
    if list.len() > known && known > 0 {
        // A new one is at the end.
        ui.scroll_across_to("counters", area, all - width, all);
    }
    ui.scroll_across("counters", area, all, |ui, whole| {
        for (index, counter) in list.iter().enumerate() {
            // The others make room for a new one, and close the gap of an old one.
            let id = Id::new(("counter", counter.id));
            let left = (width + GAP) * index as f32;
            let left = ui.ease_from(id.part("left"), left, left, APPEAR, whole);
            let width = ui.ease_from(id.part("width"), width, width, APPEAR, whole);
            let place = Rect::new(whole.x + left, whole.y, width, whole.h);
            let shown = ui.ease_from(id.part("shown"), 0.0, 1.0, APPEAR, place);
            if ui.sees(place) {
                ui.exactly(|ui| {
                    ui.faded(shown, |ui| {
                        ui.named(&counter.name, "", |ui| {
                            card(ui, id, place, counter, state, panel);
                        });
                    });
                });
            }
        }
    });
}

fn card(ui: &mut Ui, id: Id, area: Rect, counter: &Counter, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let icon = icon(counter);
    let color = color(icon, look);
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut response = match &counter.what {
        What::Tally(tally) => {
            water(ui, id, area, tally.share(), color);
            let response = ui.tile(id, area, RADIUS);
            if response.clicked {
                // Everywhere on it, a click counts one more.
                step(panel, counter.id, false);
            }
            response
        }
        What::Date(_) => {
            let mut response = ui.interact(id, area);
            ui.focusable(id, area, &mut response);
            ui.focus_ring(&response, area, RADIUS);
            if response.focused && response.clicked {
                // There is nothing to count, so Enter opens what can be done with it.
                let (key, held) = (Key::Menu, Modifiers::default());
                ui.event = Some(Event::Key { key, held });
            }
            response
        }
    };
    let edge = (area.h * 0.09).clamp(8.0, 11.0);
    let mut inside = area.inset_xy(13.0, edge);

    let mut top = inside.cut_top(18.0 * line_scale(ui));
    let mark = top.cut_left(15.0).centered(15.0, 15.0);
    ui.canvas.icon(mark, icon, look.icons, color);
    top.cut_left(7.0);
    let more = area.right() - 31.0;
    let more = Rect::new(more, top.y + top.h / 2.0 - 13.0, 24.0, 24.0);
    let seen = ui.ease_bool(id.part("more seen"), response.hovered, more);
    top.w -= 14.0 * seen;
    let name = if counter.name.is_empty() {
        "Without a name"
    } else {
        &counter.name
    };
    ui.running_text(id.part("name"), top, name, &look.bold(13.0), true);
    if seen > 0.0 {
        ui.faded(seen, |ui| {
            let dots = ui.icon_button(id.part("more"), more, Icon::DotsThree, 15.0, false);
            ui.label(&dots, "What can be done");
            // The same list as for the second button.
            response.secondary |= dots.clicked;
        });
    }

    let row = inside.cut_bottom(24.0);
    let middle = inside.inset_xy(0.0, 1.0);
    let large = number_size(ui, middle.h);
    match &counter.what {
        What::Tally(tally) => {
            let beside = amount(ui, id, (middle, large), (tally, color), state.region());
            controls(
                ui,
                (id, row),
                (counter.id, tally),
                (beside, color),
                state,
                panel,
            );
        }
        What::Date(date) => {
            let today = state.time.date();
            let end = days(
                ui,
                (middle, large),
                (date.days(today), color),
                state.region(),
            );
            // The picture once more, large and hardly to be seen, where nothing else is.
            let side = (area.right() - 11.0 - end - 6.0)
                .min(area.h - 68.0)
                .min(90.0);
            if side >= 24.0 {
                let mark = Rect::new(area.right() - side - 11.0, middle.y, side, middle.h);
                ui.canvas.icon(mark, icon, look.icons, color.faded(0.13));
            }
            let style = look.dim(11.0).digits();
            let [long, short] = written(date.day(today), today, state.region());
            let fits = ui.canvas.measure(&long, &style, f32::MAX).w <= row.w;
            ui.text(row, if fits { &long } else { &short }, &style);
        }
    }

    let place = state.counters.list.iter().position(|c| c.id == counter.id);
    let place = place.unwrap_or(0);
    let task = ui.actions(id, area, &response, || {
        let is_last = place + 1 == state.counters.list.len();
        things_to_do(counter, place == 0, is_last)
    });
    match task {
        Some(Task::Rewrite) => {
            let text = counters::write(counter, state.region());
            ui.edit(FIELD, &text);
            panel.local.counter.text = text;
            panel.local.counter.id = Some(counter.id);
            ui.redraw_everything();
        }
        Some(Task::Obey(command)) => panel.actions.push(Action::Counter(command)),
        None => {}
    }
}

fn step(panel: &mut Panel, id: u64, back: bool) {
    let command = Command::Step { id, back };
    panel.actions.push(Action::Counter(command));
}

fn things_to_do(
    counter: &Counter,
    is_first: bool,
    is_last: bool,
) -> Vec<(Icon, &'static str, Task)> {
    let id = counter.id;
    let obey = |icon, label, command| (icon, label, Task::Obey(command));
    let mut list = vec![(Icon::PencilSimple, "Change", Task::Rewrite)];
    if matches!(counter.what, What::Tally(_)) {
        let again = Icon::ArrowCounterClockwise;
        list.push(obey(again, "Start over", Command::Reset(id)));
    }
    if !is_first {
        let to = Command::Move(id, -1);
        list.push(obey(Icon::CaretLeft, "Move to the left", to));
    }
    if !is_last {
        let to = Command::Move(id, 1);
        list.push(obey(Icon::CaretRight, "Move to the right", to));
    }
    list.push(obey(Icon::Trash, "Remove", Command::Remove(id)));
    list
}

/// Fills a card up to a level, with waves that rest once it is reached.
fn water(ui: &mut Ui, id: Id, area: Rect, share: f32, color: Color) {
    let level = ui.ease_from(id.part("level"), share, share, RISE, area);
    if level <= 0.0 {
        return;
    }
    // Nothing moves where it is empty or full.
    let height = 3.2 * (4.0 * level * (1.0 - level)).max(0.0).sqrt();
    let surface = area.bottom() - level * area.h;
    let shape = Shape::Rounded(area, RADIUS.into());
    for (behind, strength) in [(0.4, 0.2), (0.0, 0.3)] {
        let turns = level * 2.0 + behind;
        let points: Vec<Point> = (0..=(area.w / 8.0).ceil() as usize)
            .map(|step| {
                let x = step as f32 * 8.0;
                let y = surface + height * (TAU * (x / 104.0 + turns)).sin();
                Point::new(area.x + x, y)
            })
            .collect();
        let mut path = Path::new();
        path.smooth_through(&points)
            .line_to(Point::new(area.right() + 8.0, area.bottom()))
            .line_to(Point::new(area.x, area.bottom()))
            .close();
        let full = Rect::new(area.x, surface - height, area.w, area.bottom() - surface);
        let colors = [color.faded(strength), color.faded(strength * 0.55)];
        ui.canvas
            .fill_path_within(&path, shape, Paint::vertical(full, &colors));
    }
}

/// A day as people write it, in full and as short as it can be.
fn written(day: Date, today: Date, region: Region) -> [String; 2] {
    let (weekday, month) = (
        calendar::day_name(day.weekday()),
        calendar::month_name(day.month()),
    );
    [month, &month[..3]].map(|month| {
        let date = if day.year() == today.year() {
            region.day(day.day(), month)
        } else {
            region.date(day.day(), month, day.year())
        };
        format!("{}, {date}", &weekday[..3])
    })
}

/// How far a small text has to go down to stand on the same line as a large one.
fn same_line(look: &Look, large: f32, small: f32) -> f32 {
    (large - small) * 0.36 * look.type_scale
}

/// The size of a number that fits into some height.
fn number_size(ui: &Ui, height: f32) -> f32 {
    // Digits are lower than letters can be.
    (height / (ui.look.type_scale * 1.1)).min(36.0)
}

/// Writes how much was counted. Returns whether there was room for the goal.
fn amount(
    ui: &mut Ui,
    id: Id,
    (area, mut size): (Rect, f32),
    (tally, color): (&Tally, Color),
    region: Region,
) -> bool {
    let look = ui.look;
    let count = tally.count.written(region);
    let goal = goal(tally, region);
    let small = look.dim(12.5).digits();
    let width = |ui: &mut Ui, text: &str, style: &TextStyle| {
        ui.canvas.measure(text, style, f32::MAX).w.ceil() + 1.0
    };
    let mut needed = width(ui, &count, &look.bold(size).digits());
    if needed > area.w {
        size *= area.w / needed;
        needed = width(ui, &count, &look.bold(size).digits());
    }
    let mut rest = area;
    let place = rest.cut_left(needed);
    let large = look.bold(size).digits();
    ui.changing_text(id.part("count"), place, &count, &large, false);
    rest.cut_left(6.0);
    let done = ui.ease_bool(id.part("done"), tally.is_enough(), area);
    let fits = width(ui, &goal, &small) + 20.0 * done <= rest.w;
    if fits && !goal.is_empty() {
        let line = rest.shifted(0.0, same_line(look, size, 12.5));
        let end = ui.text(line, &goal, &small);
        rest.cut_left(end.w + 6.0);
    }
    if done > 0.0 && rest.w >= 16.0 {
        let side = 16.0 * (0.6 + 0.4 * done);
        let mark = rest.shifted(0.0, same_line(look, size, 12.5));
        let mark = Rect { w: 16.0, ..mark }.centered(side, side);
        ui.canvas
            .icon(mark, Icon::CheckCircle, look.icons, color.faded(done));
    }
    fits
}

/// The goal after the number, such as `of 8 glasses`.
fn goal(tally: &Tally, region: Region) -> String {
    if !tally.has_goal() {
        return String::new();
    }
    let goal = format!("of {} {}", tally.goal.written(region), tally.unit);
    goal.trim_end().into()
}

/// What is to say about a count, and the buttons to change it.
fn controls(
    ui: &mut Ui,
    (id, mut row): (Id, Rect),
    (counter, tally): (u64, &Tally),
    (says_goal, color): (bool, Color),
    state: &State,
    panel: &mut Panel,
) {
    let look = ui.look;
    let place = row.cut_right(24.0);
    ui.canvas.rounded(place, 8.6, color.faded(0.28));
    let more = ui.icon_button(id.part("plus"), place, Icon::Plus, 13.0, true);
    ui.label(&more, "One more");
    row.cut_right(4.0);
    let place = row.cut_right(24.0);
    let less = ui.icon_button(id.part("minus"), place, Icon::Minus, 13.0, false);
    ui.label(&less, "One less");
    if more.clicked || less.clicked && !tally.count.is_zero() {
        step(panel, counter, less.clicked);
    }
    row.cut_right(4.0);
    let days = tally.days_in_a_row();
    let mut mark = |ui: &mut Ui, icon: Icon, color: Color| {
        let mark = row.cut_left(12.0).centered(12.0, 12.0);
        ui.canvas.icon(mark, icon, look.icons, color);
        row.cut_left(4.0);
    };
    let note = if !says_goal {
        if tally.is_enough() {
            mark(ui, Icon::CheckCircle, color);
        }
        goal(tally, state.region())
    } else if days > 1 {
        mark(ui, Icon::Flame, look.warning);
        format!("{days} days")
    } else if tally.is_enough() {
        "Done".into()
    } else if tally.has_goal() {
        let left = tally.count.until(tally.goal);
        format!("{} to go", left.written(state.region()))
    } else if tally.daily {
        "today".into()
    } else {
        "in total".into()
    };
    ui.text(row, &note, &look.dim(11.0).digits());
}

/// Writes how many days are left, or have passed. Returns where that ends.
fn days(
    ui: &mut Ui,
    (area, mut size): (Rect, f32),
    (days, color): (i32, Color),
    region: Region,
) -> f32 {
    let look = ui.look;
    let word = match days {
        0 => "Today",
        1 => "Tomorrow",
        -1 => "Yesterday",
        _ => "",
    };
    if !word.is_empty() {
        let style = look.bold(size.min(24.0));
        let width = ui.canvas.measure(word, &style, f32::MAX).w;
        let style = TextStyle {
            color: if days < 0 { look.text } else { color },
            size: style.size * (area.w / width).min(1.0),
            ..style
        };
        ui.text(area, word, &style);
        return area.x + width;
    }
    let number = region.short(&days.unsigned_abs().to_string());
    let unit = if days < 0 { "days ago" } else { "days" };
    let small = look.dim(12.5);
    let unit_width = ui.canvas.measure(unit, &small, f32::MAX).w.ceil() + 7.0;
    let mut width = |size: f32| {
        let large = look.bold(size).digits();
        ui.canvas.measure(&number, &large, f32::MAX).w.ceil()
    };
    let room = (area.w - unit_width).max(1.0);
    size *= (room / width(size)).min(1.0);
    let width = width(size);
    let mut rest = area;
    let large = look.bold(size).digits();
    ui.text(rest.cut_left(width + 1.0), &number, &large);
    rest.cut_left(6.0);
    let line = rest.shifted(0.0, same_line(look, size, 12.5));
    ui.text(line, unit, &small);
    line.x + unit_width
}

/// A picture for what a counter is about, by the words in its name.
fn icon(counter: &Counter) -> Icon {
    const KNOWN: [(Icon, &[&str]); 16] = [
        (Icon::Drop, &["water", "drink", "glass"]),
        (Icon::Coffee, &["coffee", "tea", "espresso", "cup"]),
        (
            Icon::Barbell,
            &[
                "push", "pull", "sit-up", "squat", "gym", "train", "workout", "plank",
            ],
        ),
        (
            Icon::PersonSimpleRun,
            &["run", "walk", "step", "sport", "marathon", "lap", "race"],
        ),
        (Icon::BookOpen, &["book", "read", "page", "chapter"]),
        (
            Icon::GraduationCap,
            &[
                "exam",
                "stud",
                "school",
                "university",
                "thesis",
                "learn",
                "graduat",
            ],
        ),
        (Icon::Pill, &["pill", "vitamin", "medic", "tablet"]),
        (
            Icon::Heart,
            &["wedding", "married", "annivers", "valentine", "together"],
        ),
        (Icon::Cake, &["birthday", "born"]),
        (
            Icon::Confetti,
            &["party", "new year", "festival", "concert"],
        ),
        (Icon::Gift, &["christmas", "gift", "present"]),
        (
            Icon::AirplaneTilt,
            &["trip", "flight", "holiday", "vacation", "travel", "journey"],
        ),
        (Icon::RocketLaunch, &["launch", "release", "ship"]),
        (Icon::Briefcase, &["work", "job", "meeting", "deadline"]),
        (
            Icon::Leaf,
            &["fruit", "vegetable", "plant", "salad", "apple"],
        ),
        (Icon::Moon, &["sleep", "nap", "meditat"]),
    ];
    let name = counter.name.to_lowercase();
    // A word can begin with one of these, so that `studies` is found but
    // `watercolour` is all the same.
    let begins = |start: &&str| {
        name.match_indices(*start)
            .any(|(at, _)| at == 0 || !name.as_bytes()[at - 1].is_ascii_alphanumeric())
    };
    let known = KNOWN.iter().find(|(_, starts)| starts.iter().any(begins));
    let other = match counter.what {
        What::Tally(_) => Icon::Hash,
        What::Date(_) => Icon::CalendarBlank,
    };
    known.map_or(other, |(icon, _)| *icon)
}

/// The colour that goes with a picture.
fn color(icon: Icon, look: &Look) -> Color {
    let color = match icon {
        Icon::Drop => Color::rgb(64, 156, 255),
        Icon::Coffee => Color::rgb(214, 153, 104),
        Icon::Barbell | Icon::PersonSimpleRun => Color::rgb(255, 122, 89),
        Icon::BookOpen | Icon::GraduationCap | Icon::Moon => Color::rgb(168, 138, 255),
        Icon::Pill | Icon::Heart | Icon::Cake | Icon::Gift => Color::rgb(255, 105, 151),
        Icon::Confetti | Icon::RocketLaunch => Color::rgb(255, 184, 56),
        Icon::AirplaneTilt | Icon::Briefcase => Color::rgb(56, 196, 204),
        Icon::Leaf => Color::rgb(82, 206, 116),
        _ => return look.accent,
    };
    look.visible(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Screen, bench::Bench};
    use jiff::civil::date as day;
    use oriel_core::settings::{Dates, Numbers, Settings};
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 508.0, HEIGHT);

    fn with(texts: &[&str]) -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 508.0, h: 400.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.time = day(2026, 12, 25).at(12, 0, 0, 0);
        for text in texts {
            let (name, what) = counters::read(text, state.here()).unwrap();
            state
                .counters
                .obey(Command::Add { name, what }, state.time.date());
        }
        let panel = Panel::new(&state);
        (state, panel)
    }

    fn click(state: &State, panel: &mut Panel, x: f32, y: f32) -> Vec<Action> {
        let mut bench = Bench::new(508, 400);
        bench.click(x, y, |ui| draw(ui, AREA, state, panel));
        std::mem::take(&mut panel.actions)
    }

    fn counted(id: u64, back: bool) -> Vec<Action> {
        vec![Action::Counter(Command::Step { id, back })]
    }

    #[test]
    fn a_click_anywhere_on_a_card_counts() {
        let (mut state, mut panel) = with(&["Water 8 glasses", "Trip 14 Feb"]);
        let id = state.counters.list[0].id;
        assert_eq!(click(&state, &mut panel, 120.0, 90.0), counted(id, false));
        let (plus, minus) = (250.0 - 25.0, 250.0 - 53.0);
        let row = HEIGHT - 11.0 - 12.0;
        assert_eq!(click(&state, &mut panel, plus, row), counted(id, false));
        assert_eq!(
            click(&state, &mut panel, minus, row),
            [],
            "there is nothing yet"
        );
        let today = state.time.date();
        state
            .counters
            .obey(Command::Step { id, back: false }, today);
        assert_eq!(click(&state, &mut panel, minus, row), counted(id, true));
        assert_eq!(
            click(&state, &mut panel, 400.0, 90.0),
            [],
            "days pass alone"
        );
    }

    #[test]
    fn what_is_typed_becomes_a_counter() {
        let (state, mut panel) = with(&[]);
        panel.local.counter.text = "Water 8 glasses".into();
        let actions = click(&state, &mut panel, 508.0 - 20.0, 13.0);
        let (name, what) = counters::read("Water 8 glasses", state.here()).unwrap();
        assert_eq!(actions, [Action::Counter(Command::Add { name, what })]);
        assert!(panel.local.counter.text.is_empty());
        // One of the ideas does the same.
        let actions = click(&state, &mut panel, 60.0, 90.0);
        assert!(matches!(
            &actions[..],
            [Action::Counter(Command::Add { .. })]
        ));
    }

    #[test]
    fn the_field_says_what_comes_of_a_text() {
        let (state, _) = with(&[]);
        let said = |text: &str| {
            let (_, what) = counters::read(text, state.here()).unwrap();
            promise(&what, &state)
        };
        for (text, long) in [
            ("Steps 10 000", "10,000 a day, 1000 at a time"),
            ("Walk 10k steps", "10,000 steps a day, 1000 at a time"),
            ("Books 12 in total", "12 in total, 1 at a time"),
            ("Water 1.5 l", "1.5 l a day, 0.25 at a time"),
            ("Coffee a day", "No goal, from 0 every day"),
            ("Trip 14 Feb 2027", "Sun, 14 February 2027, in 51 days"),
            ("Trip tomorrow", "Sat, 26 December, tomorrow"),
            ("Birthday 14 Feb", "every 14 February, in 51 days"),
        ] {
            assert_eq!(said(text)[0], long, "{text}");
        }
        assert_eq!(said("Walk 10k steps")[1], "10,000 steps a day");
    }

    #[test]
    fn numbers_and_dates_are_as_in_the_region() {
        let (mut state, mut panel) = with(&["Water 1.5 l", "Steps 12500", "Moved in 2 Sep 1980"]);
        state.settings.general.numbers = Numbers::Comma;
        state.settings.general.dates = Dates::MonthFirst;
        let area = Rect { w: 900.0, ..AREA };
        let mut bench = Bench::new(900, 400);
        let spoken = bench.describe(|ui| draw(ui, area, &state, &mut panel));
        let spoken = spoken.to_string();
        for text in ["1,5 l", "12.500", "16.915", "Tue, September 2, 1980"] {
            assert!(spoken.contains(text), "{text} in {spoken}");
        }
        assert_eq!(days_left(-16_915, state.region()), "16.915 days ago");
        assert_eq!(example(state.region()), "Water 8 glasses, or Trip Feb 14");
        // What is typed means the same as what is shown.
        let read = |text: &str| counters::read(text, state.here()).unwrap().1;
        assert_eq!(read("Steps 12.500"), read("Steps 12500"));
        assert_eq!(read("Water 1,5 l"), read("Water 1.5 l"));
        assert_eq!(read("Trip 2/3/2027"), read("Trip February 3, 2027"));
    }

    #[test]
    fn a_counter_is_changed_in_the_field() {
        let (state, mut panel) = with(&["Water 8 glasses"]);
        let mut bench = Bench::new(508, 400);
        let mut page = |ui: &mut Ui| {
            draw(ui, AREA, &state, &mut panel);
            ui.overlays(Rect::new(0.0, 0.0, 508.0, 400.0));
        };
        bench.send(Event::Moved(Point::new(200.0, 60.0)), &mut page);
        let press = Event::Pressed {
            button: Button::Secondary,
            clicks: 1,
            held: Modifiers::default(),
        };
        bench.send(press, &mut page);
        bench.paint(&mut page);
        bench.click(230.0, 60.0 + 21.0, &mut page);
        bench.send(Event::Left, &mut page);
        assert_eq!(panel.local.counter.text, "Water 8 glasses");
        let id = state.counters.list[0].id;
        assert_eq!(panel.local.counter.id, Some(id));
        let actions = click(&state, &mut panel, 508.0 - 20.0, 13.0);
        assert!(
            matches!(&actions[..], [Action::Counter(Command::Change { id: changed, .. })] if *changed == id)
        );
    }

    #[test]
    fn enter_counts_and_opens_what_can_be_done_with_a_date() {
        let (state, mut panel) = with(&["Water 8 glasses", "Trip 3 May"]);
        let [water, trip] = [0, 1].map(|at| state.counters.list[at].id);
        let mut bench = Bench::new(508, 400);
        let mut enter = |id: u64| {
            for _ in 0..20 {
                let held = Modifiers::default();
                let there = bench.memory.focus == Some(Id::new(("counter", id)));
                let key = if there { Key::Enter } else { Key::Tab };
                bench.send(Event::Key { key, held }, |ui| {
                    draw(ui, AREA, &state, &mut panel)
                });
                if there {
                    break;
                }
            }
            let menu = bench.memory.menu.take().is_some();
            (std::mem::take(&mut panel.actions), menu)
        };
        assert_eq!(enter(water), (counted(water, false), false));
        assert_eq!(enter(trip), (vec![], true));
    }

    #[test]
    fn a_new_counter_comes_into_sight() {
        let (mut state, mut panel) = with(&["A", "B", "C"]);
        let mut bench = Bench::new(508, 400);
        bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
        let today = state.time.date();
        let (name, what) = counters::read("D", state.here()).unwrap();
        state.counters.obey(Command::Add { name, what }, today);
        for _ in 0..60 {
            bench.paint(|ui| draw(ui, AREA, &state, &mut panel));
            bench.now += 0.05;
        }
        // The last card ends where the page does.
        bench.click(508.0 - 60.0, 90.0, |ui| draw(ui, AREA, &state, &mut panel));
        let id = state.counters.list[3].id;
        assert_eq!(panel.actions, counted(id, false));
    }

    #[test]
    fn dates_can_be_written_short() {
        let today = day(2026, 12, 25);
        let region = Region::default();
        assert_eq!(
            written(day(2027, 2, 14), today, region),
            ["Sun, 14 February 2027", "Sun, 14 Feb 2027"]
        );
        assert_eq!(written(today, today, region)[1], "Fri, 25 Dec");
        let american = Region::new(true, ".", ",");
        assert_eq!(
            written(day(2027, 2, 14), today, american)[1],
            "Sun, Feb 14, 2027"
        );
    }

    #[test]
    fn names_have_pictures() {
        let (state, _) = with(&[
            "Water 8",
            "Green tea 3",
            "Steak 2",
            "Dad's birthday 3 May",
            "Something 1 May",
        ]);
        let icons: Vec<Icon> = state.counters.list.iter().map(icon).collect();
        let expected = [
            Icon::Drop,
            Icon::Coffee,
            Icon::Hash,
            Icon::Cake,
            Icon::CalendarBlank,
        ];
        assert_eq!(icons, expected);
    }

    #[test]
    fn everything_fits_in_a_small_panel() {
        let lists: [&[&str]; 3] = [
            &[],
            &["Steps 900 000 in total"],
            &["Water 8 glasses", "Exam tomorrow", "Moved in 2 Sep 1950"],
        ];
        for (texts, h) in lists.iter().flat_map(|list| [(list, 1.0), (list, 0.8)]) {
            let (state, mut panel) = with(texts);
            let area = Rect::new(0.0, 0.0, 248.0, HEIGHT * h);
            let mut bench = Bench::new(300, 168);
            // The bar below the cards can only be seen in the beginning.
            for _ in 0..3 {
                bench.target.reset(300, 168);
                bench.paint(|ui| draw(ui, area, &state, &mut panel));
                bench.now += 1.0;
            }
            let rows = area.h.ceil() as usize;
            let clean = |y| {
                let from = if y < rows { 248 } else { 0 };
                bench.target.row(y)[from..].iter().all(|p| *p == 0)
            };
            assert!((0..168).all(clean), "{texts:?} at {rows}");
        }
    }
}
