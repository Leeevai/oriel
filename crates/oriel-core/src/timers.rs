//! Countdowns, a stopwatch, and work in rounds with breaks in between.
//!
//! Nothing here counts by itself. Every timer remembers when it started, and what
//! has passed follows from the time it is now. Times are in milliseconds since 1970,
//! and lengths are in milliseconds.

use crate::settings;
use serde::{Deserialize, Serialize};

/// Time that passes while it runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    /// Since when it runs, if it does.
    since: Option<u64>,
    /// What had passed before that.
    before: u64,
}

impl Watch {
    pub fn is_running(&self) -> bool {
        self.since.is_some()
    }

    pub fn elapsed(&self, now: u64) -> u64 {
        let running = self.since.map_or(0, |since| now.saturating_sub(since));
        self.before + running
    }

    pub fn start(&mut self, now: u64) {
        self.since.get_or_insert(now);
    }

    pub fn pause(&mut self, now: u64) {
        self.before = self.elapsed(now);
        self.since = None;
    }

    fn toggle(&mut self, now: u64) {
        if self.is_running() {
            self.pause(now);
        } else {
            self.start(now);
        }
    }

    /// When `length` will have passed, if it runs.
    fn reaches(&self, length: u64) -> Option<u64> {
        let since = self.since?;
        Some(since + length.saturating_sub(self.before))
    }
}

/// Counts down from a length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub id: u64,
    /// What it is for. It may be empty.
    pub name: String,
    pub length: u64,
    pub watch: Watch,
    /// Whether it got to its end.
    #[serde(default)]
    pub over: bool,
}

impl Countdown {
    pub fn left(&self, now: u64) -> u64 {
        if self.over {
            return 0;
        }
        self.length.saturating_sub(self.watch.elapsed(now))
    }
}

/// Counts up, and remembers times on the way.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    pub watch: Watch,
    /// What had passed at the end of every lap, the first one first.
    pub laps: Vec<u64>,
}

impl Stopwatch {
    /// How long every lap took, the last one first.
    pub fn lap_times(&self) -> impl Iterator<Item = u64> {
        let starts = std::iter::once(0).chain(self.laps.iter().copied());
        let times: Vec<u64> = self
            .laps
            .iter()
            .zip(starts)
            .map(|(end, start)| end - start)
            .collect();
        times.into_iter().rev()
    }
}

/// What a round consists of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Work,
    Pause,
    LongPause,
}

/// How long the phases are, and how they follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub work: u64,
    pub pause: u64,
    pub long_pause: u64,
    /// The rounds of work until a long break.
    pub rounds: u32,
    /// Whether the next phase starts by itself.
    pub goes_on: bool,
}

impl Plan {
    pub fn new(settings: &settings::Timers) -> Self {
        let minutes = |count: u32| u64::from(count) * 60_000;
        Self {
            work: minutes(settings.work),
            pause: minutes(settings.pause),
            long_pause: minutes(settings.long_pause),
            rounds: settings.rounds,
            goes_on: settings.goes_on,
        }
    }

    pub fn length(&self, phase: Phase) -> u64 {
        match phase {
            Phase::Work => self.work,
            Phase::Pause => self.pause,
            Phase::LongPause => self.long_pause,
        }
    }
}

/// Work in rounds, with a short break after each and a long one after some.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rounds {
    pub phase: Phase,
    pub watch: Watch,
    /// The rounds that are finished since the last long break.
    pub done: u32,
}

impl Rounds {
    pub fn left(&self, now: u64, plan: &Plan) -> u64 {
        let length = plan.length(self.phase);
        length.saturating_sub(self.watch.elapsed(now))
    }

    /// Whether anything happened yet.
    pub fn is_new(&self) -> bool {
        *self == Self::default()
    }

    /// The phase after this one.
    pub fn next(&self, plan: &Plan) -> Phase {
        match self.phase {
            Phase::Work if self.done + 1 >= plan.rounds => Phase::LongPause,
            Phase::Work => Phase::Pause,
            Phase::Pause | Phase::LongPause => Phase::Work,
        }
    }

    fn go_on(&mut self, plan: &Plan) {
        let next = self.next(plan);
        self.done = match self.phase {
            Phase::Work => self.done + 1,
            Phase::Pause => self.done,
            Phase::LongPause => 0,
        };
        self.phase = next;
        self.watch = Watch::default();
    }
}

/// Something that came to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Over {
    /// A countdown, with its name and its length.
    Countdown { name: String, length: u64 },
    /// A phase, and the one that comes now.
    Phase { over: Phase, next: Phase },
}

/// What people do with the timers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Count down from a length.
    Add {
        name: String,
        length: u64,
    },
    /// Pause a countdown or go on with it. One that is over starts again.
    Toggle(u64),
    /// Give a countdown more time.
    Extend(u64, u64),
    Remove(u64),
    ToggleStopwatch,
    Lap,
    ResetStopwatch,
    ToggleRounds,
    /// Go to the next phase.
    Skip,
    ResetRounds,
}

/// How late a phase can end so that the next one still starts by itself. After
/// that, nobody was there.
const LATE: u64 = 5 * 60_000;

/// All timers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timers {
    /// The newest one comes first, before it whatever is over since. See [`Self::in_order`].
    pub countdowns: Vec<Countdown>,
    pub stopwatch: Stopwatch,
    pub rounds: Rounds,
    next_id: u64,
}

/// The timer that matters most right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current {
    /// A countdown is over, and nobody has seen to it yet.
    Over,
    /// The one that is over first.
    Left(Left),
    /// What the stopwatch shows, if nothing counts down.
    Elapsed(u64),
}

/// What a timer that runs has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    pub time: u64,
    pub length: u64,
}

impl Left {
    /// The part that is left, from 0 to 1.
    pub fn share(&self) -> f32 {
        if self.length == 0 {
            return 0.0;
        }
        (self.time as f64 / self.length as f64).min(1.0) as f32
    }
}

impl Timers {
    pub fn obey(&mut self, command: Command, now: u64, plan: &Plan) {
        match command {
            Command::Add { name, length } => {
                let mut watch = Watch::default();
                watch.start(now);
                self.next_id += 1;
                let countdown = Countdown {
                    id: self.next_id,
                    name,
                    length,
                    watch,
                    over: false,
                };
                self.countdowns.insert(0, countdown);
            }
            Command::Toggle(id) => {
                if let Some(countdown) = self.countdown(id) {
                    if countdown.over {
                        countdown.over = false;
                        countdown.watch = Watch::default();
                    }
                    countdown.watch.toggle(now);
                }
            }
            Command::Extend(id, by) => {
                if let Some(countdown) = self.countdown(id) {
                    if countdown.over {
                        // It goes on from its end.
                        countdown.over = false;
                        countdown.watch = Watch {
                            since: Some(now),
                            before: countdown.length,
                        };
                    }
                    countdown.length += by;
                }
            }
            Command::Remove(id) => self.countdowns.retain(|countdown| countdown.id != id),
            Command::ToggleStopwatch => self.stopwatch.watch.toggle(now),
            Command::Lap => {
                if self.stopwatch.watch.is_running() {
                    let elapsed = self.stopwatch.watch.elapsed(now);
                    self.stopwatch.laps.push(elapsed);
                }
            }
            Command::ResetStopwatch => self.stopwatch = Stopwatch::default(),
            Command::ToggleRounds => self.rounds.watch.toggle(now),
            Command::Skip => {
                let running = self.rounds.watch.is_running();
                self.rounds.go_on(plan);
                if running {
                    self.rounds.watch.start(now);
                }
            }
            Command::ResetRounds => self.rounds = Rounds::default(),
        }
    }

    fn countdown(&mut self, id: u64) -> Option<&mut Countdown> {
        let mut countdowns = self.countdowns.iter_mut();
        countdowns.find(|countdown| countdown.id == id)
    }

    /// The countdowns in the order in which they matter: what is over, the last one
    /// first, then what ends next, and what is paused.
    pub fn in_order(&self) -> Vec<&Countdown> {
        let mut list: Vec<_> = self.countdowns.iter().collect();
        list.sort_by_key(
            |countdown| match countdown.watch.reaches(countdown.length) {
                _ if countdown.over => (0, 0),
                Some(end) => (1, end),
                None => (2, countdown.left(0)),
            },
        );
        list
    }

    /// Ends what is over by now.
    pub fn tick(&mut self, now: u64, plan: &Plan) -> Vec<Over> {
        let (mut over, mut ended) = (Vec::new(), Vec::new());
        for countdown in &mut self.countdowns {
            if countdown.watch.is_running() && countdown.left(now) == 0 {
                countdown.over = true;
                countdown.watch = Watch::default();
                ended.push(countdown.id);
                over.push(Over::Countdown {
                    name: countdown.name.clone(),
                    length: countdown.length,
                });
            }
        }
        self.countdowns
            .sort_by_key(|countdown| !ended.contains(&countdown.id));
        let rounds = &mut self.rounds;
        let end = rounds.watch.reaches(plan.length(rounds.phase));
        if let Some(end) = end.filter(|end| *end <= now) {
            let phase = rounds.phase;
            rounds.go_on(plan);
            if plan.goes_on && now - end < LATE {
                rounds.watch.start(now);
            }
            over.push(Over::Phase {
                over: phase,
                next: rounds.phase,
            });
        }
        over
    }

    /// When something is over next.
    pub fn next_end(&self, plan: &Plan) -> Option<u64> {
        let countdowns = self.countdowns.iter();
        let ends = countdowns.filter_map(|countdown| countdown.watch.reaches(countdown.length));
        let phase = self.rounds.watch.reaches(plan.length(self.rounds.phase));
        ends.chain(phase).min()
    }

    /// The timer that is over first, of those that run.
    pub fn nearest(&self, now: u64, plan: &Plan) -> Option<Left> {
        let running = self.countdowns.iter().filter(|c| c.watch.is_running());
        let countdowns = running.map(|countdown| Left {
            time: countdown.left(now),
            length: countdown.length,
        });
        let rounds = self.rounds.watch.is_running().then(|| Left {
            time: self.rounds.left(now, plan),
            length: plan.length(self.rounds.phase),
        });
        countdowns.chain(rounds).min_by_key(|left| left.time)
    }

    /// The one to show where there is room for only one.
    pub fn current(&self, now: u64, plan: &Plan) -> Option<Current> {
        if self.countdowns.iter().any(|countdown| countdown.over) {
            return Some(Current::Over);
        }
        let watch = &self.stopwatch.watch;
        let elapsed = watch.is_running().then(|| watch.elapsed(now));
        let left = self.nearest(now, plan).map(Current::Left);
        left.or(elapsed.map(Current::Elapsed))
    }

    /// Whether there is nothing worth keeping.
    pub fn is_empty(&self) -> bool {
        self.countdowns.is_empty() && self.stopwatch == Stopwatch::default() && self.rounds.is_new()
    }
}

/// The longest countdown.
const LONGEST: f64 = 100.0 * 3600.0;

/// Reads what people type for a countdown: a length, and what it is for, in any
/// order. `tea 4 min`, `1h 20m`, `4:30` and `25` are all fine.
pub fn read(text: &str) -> Option<(String, u64)> {
    read_as(text, true)
}

/// Reads a countdown like [`read`], but only where the length has a unit. There
/// it cannot be mistaken for something else.
pub fn read_exact(text: &str) -> Option<(String, u64)> {
    read_as(text, false)
}

fn read_as(text: &str, minutes: bool) -> Option<(String, u64)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (mut seconds, mut names, mut at) = (0.0, Vec::new(), 0);
    while let Some(word) = words.get(at) {
        at += 1;
        let next = words.get(at).and_then(|word| unit(word));
        if let Some(length) = compact(word) {
            seconds += length;
        } else if let (Some(count), Some(unit)) = (number(word), next) {
            seconds += count * unit;
            at += 1;
        } else {
            names.push(*word);
        }
    }
    if seconds == 0.0 && minutes {
        // A number alone counts minutes.
        let at = names.iter().rposition(|word| number(word).is_some())?;
        seconds = number(names.remove(at))? * 60.0;
    }
    let fits = (1.0..=LONGEST).contains(&seconds);
    fits.then(|| (names.join(" "), (seconds * 1000.0).round() as u64))
}

/// A length in one word, such as `1h20m`, `1h20`, `90s` or `4:30`, in seconds.
fn compact(word: &str) -> Option<f64> {
    if word.contains(':') {
        let parts: Option<Vec<f64>> = word
            .split(':')
            .map(|part| part.parse::<u32>().ok().map(f64::from))
            .collect();
        return match parts?.as_slice() {
            [minutes, seconds] => Some(minutes * 60.0 + seconds),
            [hours, minutes, seconds] => Some(hours * 3600.0 + minutes * 60.0 + seconds),
            _ => None,
        };
    }
    let (mut rest, mut seconds, mut last) = (word, 0.0, None);
    while !rest.is_empty() {
        let end = rest.find(|c: char| c.is_alphabetic()).unwrap_or(rest.len());
        let (count, after) = rest.split_at(end);
        let end = after
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(after.len());
        let (name, after) = after.split_at(end);
        let scale = match (name, last) {
            // What follows `1h` counts minutes, and what follows `1m` seconds.
            ("", Some(last)) => last / 60.0,
            _ => unit(name)?,
        };
        seconds += number(count)? * scale;
        (rest, last) = (after, Some(scale));
    }
    last.map(|_| seconds)
}

/// A number without a sign. Some people write a comma in it.
fn number(word: &str) -> Option<f64> {
    let plain = word.chars().all(|c| c.is_ascii_digit() || ".,".contains(c));
    let number = plain.then(|| word.replace(',', ".").parse().ok()).flatten();
    number.filter(|number| *number > 0.0)
}

/// How many seconds a unit has.
fn unit(name: &str) -> Option<f64> {
    match name.to_lowercase().as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1.0),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(60.0),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u64 = 60_000;
    const PLAN: Plan = Plan {
        work: 25 * MINUTE,
        pause: 5 * MINUTE,
        long_pause: 15 * MINUTE,
        rounds: 2,
        goes_on: true,
    };

    fn with(length: u64) -> (Timers, u64) {
        let mut timers = Timers::default();
        let name = "Tea".into();
        timers.obey(Command::Add { name, length }, 1000, &PLAN);
        let id = timers.countdowns[0].id;
        (timers, id)
    }

    #[test]
    fn a_watch_only_counts_while_it_runs() {
        let mut watch = Watch::default();
        assert_eq!(watch.elapsed(500), 0);
        watch.start(1000);
        watch.start(1500);
        assert_eq!(watch.elapsed(3000), 2000, "it was already running");
        watch.pause(3000);
        assert_eq!(watch.elapsed(9000), 2000);
        watch.start(9000);
        assert_eq!(watch.elapsed(9500), 2500);
        assert_eq!(watch.reaches(3000), Some(10_000));
        assert_eq!(watch.elapsed(100), 2000, "clocks can be set back");
    }

    #[test]
    fn a_countdown_ends_once() {
        let (mut timers, id) = with(3 * MINUTE);
        assert_eq!(timers.next_end(&PLAN), Some(1000 + 3 * MINUTE));
        assert_eq!(timers.tick(1000 + 2 * MINUTE, &PLAN), []);
        let over = timers.tick(1000 + 3 * MINUTE, &PLAN);
        let expected = Over::Countdown {
            name: "Tea".into(),
            length: 3 * MINUTE,
        };
        assert_eq!(over, [expected]);
        assert_eq!(timers.tick(1000 + 4 * MINUTE, &PLAN), []);
        assert_eq!(timers.next_end(&PLAN), None);
        assert_eq!(timers.countdowns[0].left(0), 0);
        // It can start again.
        timers.obey(Command::Toggle(id), 10 * MINUTE, &PLAN);
        assert_eq!(timers.next_end(&PLAN), Some(13 * MINUTE));
    }

    #[test]
    fn a_countdown_can_pause_and_get_more_time() {
        let (mut timers, id) = with(MINUTE);
        timers.obey(Command::Toggle(id), 31_000, &PLAN);
        assert_eq!(timers.nearest(90_000, &PLAN), None, "it is paused");
        assert_eq!(timers.countdowns[0].left(90_000), 30_000);
        timers.obey(Command::Extend(id, MINUTE), 90_000, &PLAN);
        timers.obey(Command::Toggle(id), 100_000, &PLAN);
        assert_eq!(timers.next_end(&PLAN), Some(190_000));
        timers.tick(190_000, &PLAN);
        timers.obey(Command::Extend(id, MINUTE), 200_000, &PLAN);
        assert_eq!(timers.next_end(&PLAN), Some(260_000), "a minute from now");
        timers.obey(Command::Remove(id), 0, &PLAN);
        assert!(timers.countdowns.is_empty());
    }

    #[test]
    fn what_is_over_comes_first_and_then_what_ends_next() {
        let mut timers = Timers::default();
        let mut now = 0;
        for (name, seconds) in [
            ("Eggs", 2),
            ("Bread", 2700),
            ("Laundry", 3000),
            ("Nap", 1200),
        ] {
            let (name, length) = (name.into(), seconds * 1000);
            now += 1;
            timers.obey(Command::Add { name, length }, now, &PLAN);
        }
        let names = |timers: &Timers| {
            let list = timers.in_order();
            list.iter().map(|c| c.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(&timers), ["Eggs", "Nap", "Bread", "Laundry"]);
        timers.tick(3000, &PLAN);
        assert_eq!(names(&timers), ["Eggs", "Nap", "Bread", "Laundry"]);
        // What is paused waits for nobody, however little is left of it.
        timers.obey(Command::Toggle(4), 1_190_000, &PLAN);
        assert_eq!(names(&timers), ["Eggs", "Bread", "Laundry", "Nap"]);
        timers.tick(2_800_000, &PLAN);
        assert_eq!(names(&timers), ["Bread", "Eggs", "Laundry", "Nap"]);
        // One more minute, and it runs again.
        timers.obey(Command::Extend(1, MINUTE), 2_800_000, &PLAN);
        assert_eq!(names(&timers), ["Bread", "Eggs", "Laundry", "Nap"]);
        timers.obey(Command::Remove(2), 2_800_000, &PLAN);
        assert_eq!(names(&timers), ["Eggs", "Laundry", "Nap"]);
    }

    #[test]
    fn work_and_breaks_follow_each_other() {
        let mut timers = Timers::default();
        timers.obey(Command::ToggleRounds, 0, &PLAN);
        let (mut now, mut phases) = (0, Vec::new());
        for _ in 0..5 {
            now = timers.next_end(&PLAN).unwrap();
            for over in timers.tick(now, &PLAN) {
                let Over::Phase { next, .. } = over else {
                    unreachable!()
                };
                phases.push(next);
            }
        }
        use Phase::{LongPause, Pause, Work};
        assert_eq!(phases, [Pause, Work, LongPause, Work, Pause]);
        assert_eq!(now, (25 + 5 + 25 + 15 + 25) * MINUTE);
    }

    #[test]
    fn the_next_phase_waits_if_nobody_was_there() {
        let mut timers = Timers::default();
        timers.obey(Command::ToggleRounds, 0, &PLAN);
        assert_eq!(timers.tick(5 * 60 * MINUTE, &PLAN).len(), 1);
        assert_eq!(timers.rounds.phase, Phase::Pause);
        assert!(!timers.rounds.watch.is_running());
    }

    #[test]
    fn the_next_phase_can_wait_for_a_click() {
        let mut timers = Timers::default();
        timers.obey(Command::ToggleRounds, 0, &PLAN);
        let plan = Plan {
            goes_on: false,
            ..PLAN
        };
        assert_eq!(timers.tick(25 * MINUTE, &plan).len(), 1);
        assert!(!timers.rounds.watch.is_running());
        assert_eq!(timers.rounds.left(26 * MINUTE, &plan), PLAN.pause);
    }

    #[test]
    fn skipping_keeps_it_running_or_not() {
        let mut timers = Timers::default();
        timers.obey(Command::Skip, 0, &PLAN);
        assert_eq!(timers.rounds.phase, Phase::Pause);
        assert!(!timers.rounds.watch.is_running());
        timers.obey(Command::ToggleRounds, 0, &PLAN);
        timers.obey(Command::Skip, 10, &PLAN);
        assert_eq!(timers.next_end(&PLAN), Some(10 + PLAN.work));
        timers.obey(Command::ResetRounds, 0, &PLAN);
        assert!(timers.is_empty());
    }

    #[test]
    fn laps_are_counted_from_the_one_before() {
        let mut timers = Timers::default();
        timers.obey(Command::Lap, 500, &PLAN);
        assert!(timers.stopwatch.laps.is_empty(), "it does not run");
        timers.obey(Command::ToggleStopwatch, 1000, &PLAN);
        for now in [4000, 9000, 10_000] {
            timers.obey(Command::Lap, now, &PLAN);
        }
        let times: Vec<_> = timers.stopwatch.lap_times().collect();
        assert_eq!(times, [1000, 5000, 3000]);
    }

    #[test]
    fn the_nearest_end_is_shown() {
        let (mut timers, _) = with(30 * MINUTE);
        timers.obey(Command::ToggleRounds, 1000, &PLAN);
        let left = timers.nearest(1000 + 5 * MINUTE, &PLAN).unwrap();
        assert_eq!((left.time, left.length), (20 * MINUTE, 25 * MINUTE));
        assert_eq!(left.share(), 0.8);
    }

    #[test]
    fn lengths_are_read_the_way_people_type_them() {
        for (text, name, seconds) in [
            ("25", "", 25 * 60),
            ("5 min", "", 5 * 60),
            ("90s", "", 90),
            ("1h20", "", 80 * 60),
            ("1h 20m", "", 80 * 60),
            ("1.5 hours", "", 90 * 60),
            ("1,5h", "", 90 * 60),
            ("4:30", "", 270),
            ("1:00:05", "", 3605),
            ("tea 4 min", "tea", 240),
            ("10m Call Sam", "Call Sam", 600),
            ("Laundry 2 45", "Laundry 2", 45 * 60),
            ("Laundry 2 45m", "Laundry 2", 45 * 60),
        ] {
            assert_eq!(read(text), Some((name.into(), seconds * 1000)), "{text}");
        }
    }

    #[test]
    fn some_places_need_a_length_with_a_unit() {
        for text in ["iphone 17", "25", "tea", "", "2 many cooks"] {
            assert_eq!(read_exact(text), None, "{text}");
        }
        assert_eq!(read_exact("tea 4 min"), Some(("tea".into(), 240_000)));
        assert_eq!(read_exact("4:30"), Some((String::new(), 270_000)));
    }

    #[test]
    fn quick_countdowns_can_be_read() {
        let settings = settings::Timers::default();
        assert!(settings.quick.iter().all(|text| read(text).is_some()));
        assert_eq!(Plan::new(&settings).work, 25 * MINUTE);
    }

    #[test]
    fn what_has_no_length_is_not_read() {
        for text in [
            "", "tea", "0", "0 min", "-5", "5x", "1:2:3:4", "nan", "inf h", "101h", "m",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn what_is_over_matters_most() {
        let (mut timers, id) = with(MINUTE);
        assert_eq!(Timers::default().current(0, &PLAN), None);
        timers.obey(Command::ToggleStopwatch, 1000, &PLAN);
        let left = Left {
            time: 30_000,
            length: MINUTE,
        };
        assert_eq!(timers.current(31_000, &PLAN), Some(Current::Left(left)));
        timers.tick(61_000, &PLAN);
        assert_eq!(timers.current(62_000, &PLAN), Some(Current::Over));
        timers.obey(Command::Remove(id), 62_000, &PLAN);
        let elapsed = Some(Current::Elapsed(61_000));
        assert_eq!(timers.current(62_000, &PLAN), elapsed);
    }

    #[test]
    fn timers_survive_a_restart() {
        let (mut timers, _) = with(MINUTE);
        timers.obey(Command::ToggleStopwatch, 5, &PLAN);
        let text = serde_json::to_string(&timers).unwrap();
        assert_eq!(serde_json::from_str::<Timers>(&text).unwrap(), timers);
        let nothing: Timers = serde_json::from_str("{}").unwrap();
        assert!(nothing.is_empty());
    }
}
