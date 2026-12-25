//! Things that are counted, such as glasses of water, and the days until something.

use crate::calendar::month_name;
use jiff::{Span, civil};
use serde::{Deserialize, Serialize};

/// The largest number that is counted.
const MOST: u32 = 1_000_000;
/// Up to this goal, everything is counted one by one.
const FEW: u32 = 50;

/// Something that is counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counter {
    pub id: u64,
    /// What it is called. For a date it may be empty.
    pub name: String,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Tally(Tally),
    Date(Date),
}

/// A number that a person counts up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    pub count: u32,
    /// How much there should be. There is no goal if it is 0.
    #[serde(default)]
    pub goal: u32,
    /// What is counted, such as `glasses`. It may be empty.
    #[serde(default)]
    pub unit: String,
    /// How much is added at once.
    pub step: u32,
    /// Whether it begins with 0 every day.
    #[serde(default)]
    pub daily: bool,
    /// On how many days in a row there was enough, without this one.
    #[serde(default)]
    pub streak: u32,
    /// The day of the count.
    #[serde(default)]
    day: civil::Date,
}

/// A date that is waited for, or that something goes on since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Date {
    Once(civil::Date),
    /// A month and a day of it, in every year.
    Yearly(i8, i8),
}

impl Tally {
    /// Whether the goal is reached.
    pub fn is_enough(&self) -> bool {
        self.goal > 0 && self.count >= self.goal
    }

    /// The part of the goal that is reached, from 0 to 1.
    pub fn share(&self) -> f32 {
        if self.goal == 0 {
            return 0.0;
        }
        (self.count as f32 / self.goal as f32).min(1.0)
    }

    /// How much was counted, such as `3 of 8 glasses`.
    pub fn progress(&self) -> String {
        let of = match self.goal {
            0 => String::new(),
            goal => format!(" of {goal}"),
        };
        let text = format!("{}{of} {}", self.count, self.unit);
        text.trim_end().into()
    }

    /// On how many days in a row there was enough.
    pub fn days_in_a_row(&self) -> u32 {
        if self.daily && self.goal > 0 {
            self.streak + u32::from(self.is_enough())
        } else {
            0
        }
    }

    /// Begins with 0 if it is another day. Returns whether anything changed.
    fn begin(&mut self, today: civil::Date) -> bool {
        let passed = (today - self.day).get_days();
        // On a journey to the west, a day can begin twice.
        if !self.daily || passed == 0 || passed == -1 {
            return false;
        }
        self.streak = if passed == 1 { self.days_in_a_row() } else { 0 };
        self.count = 0;
        self.day = today;
        true
    }
}

impl Date {
    /// The day it is about: the next one, for what happens every year.
    pub fn day(self, today: civil::Date) -> civil::Date {
        match self {
            Self::Once(day) => day,
            Self::Yearly(month, day) => {
                let in_year = |year| {
                    let exact = civil::Date::new(year, month, day);
                    // Not every year has a 29 February.
                    let before = |_| civil::Date::new(year, month, day.saturating_sub(1));
                    exact.or_else(before).ok()
                };
                let this = in_year(today.year()).filter(|day| *day >= today);
                this.or_else(|| in_year(today.year() + 1)).unwrap_or(today)
            }
        }
    }

    /// How many days are left. It is less than 0 for what is over.
    pub fn days(self, today: civil::Date) -> i32 {
        (self.day(today) - today).get_days()
    }
}

/// What people do with counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Add {
        name: String,
        what: What,
    },
    /// Make something else of one. What was counted stays.
    Change {
        id: u64,
        name: String,
        what: What,
    },
    /// Count one step further, or back.
    Step {
        id: u64,
        back: bool,
    },
    /// Begin with 0 again.
    Reset(u64),
    /// Move one by some places in the list.
    Move(u64, isize),
    Remove(u64),
}

/// Everything that is counted, in the order that the person gave it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counters {
    pub list: Vec<Counter>,
    next_id: u64,
}

impl Counters {
    pub fn obey(&mut self, command: Command, today: civil::Date) {
        self.begin(today);
        match command {
            Command::Add { name, what } => {
                self.next_id += 1;
                let id = self.next_id;
                self.list.push(Counter { id, name, what });
                self.begin(today);
            }
            Command::Change { id, name, what } => {
                if let Some(at) = self.place(id) {
                    let mut new = Counter { id, name, what };
                    let old = &self.list[at].what;
                    if let (What::Tally(new), What::Tally(old)) = (&mut new.what, old) {
                        (new.count, new.streak) = (old.count, old.streak);
                        new.day = if old.daily { old.day } else { today };
                    }
                    self.list[at] = new;
                    self.begin(today);
                }
            }
            Command::Step { id, back } => {
                if let Some(tally) = self.tally(id) {
                    tally.count = if back {
                        tally.count.saturating_sub(tally.step)
                    } else {
                        (tally.count + tally.step).min(MOST)
                    };
                }
            }
            Command::Reset(id) => {
                if let Some(tally) = self.tally(id) {
                    (tally.count, tally.streak) = (0, 0);
                }
            }
            Command::Move(id, by) => {
                if let Some(at) = self.place(id) {
                    let to = at.saturating_add_signed(by).min(self.list.len() - 1);
                    let counter = self.list.remove(at);
                    self.list.insert(to, counter);
                }
            }
            Command::Remove(id) => self.list.retain(|counter| counter.id != id),
        }
    }

    /// Begins with 0 what is counted every day, if it is another one. Returns
    /// whether anything changed.
    pub fn begin(&mut self, today: civil::Date) -> bool {
        let mut changed = false;
        for counter in &mut self.list {
            if let What::Tally(tally) = &mut counter.what {
                changed |= tally.begin(today);
            }
        }
        changed
    }

    /// The first goal of this day that is not reached.
    pub fn behind(&self) -> Option<(&Counter, &Tally)> {
        self.list.iter().find_map(|counter| match &counter.what {
            What::Tally(tally) if tally.daily && tally.goal > 0 && !tally.is_enough() => {
                Some((counter, tally))
            }
            _ => None,
        })
    }

    fn place(&self, id: u64) -> Option<usize> {
        self.list.iter().position(|counter| counter.id == id)
    }

    fn tally(&mut self, id: u64) -> Option<&mut Tally> {
        let counter = self.list.iter_mut().find(|counter| counter.id == id)?;
        match &mut counter.what {
            What::Tally(tally) => Some(tally),
            What::Date(_) => None,
        }
    }
}

/// Reads what people type for a counter. All of these are fine:
///
/// - `Water 8 glasses` is a goal for every day, `Books 12 in total` only one
/// - `Water 2000 ml by 250` goes in steps, `Push-ups` has no goal
/// - `Trip 14 Feb 2027` is a date, `Birthday 14 Feb` one in every year
/// - `Exam in 30 days`
pub fn read(text: &str, today: civil::Date) -> Option<(String, What)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if let Some((name, date)) = read_date(&words, today) {
        return Some((name, What::Date(date)));
    }
    read_tally(words).map(|(name, tally)| (name, What::Tally(tally)))
}

/// Writes a counter in a way that [`read`] understands.
pub fn write(counter: &Counter) -> String {
    let mut words = vec![counter.name.clone()];
    match &counter.what {
        What::Tally(tally) => {
            if tally.goal > 0 {
                words.push(tally.goal.to_string());
                words.push(tally.unit.clone());
            }
            if tally.step != usual_step(tally.goal, &tally.unit) {
                words.push(format!("by {}", tally.step));
            }
            words.push(
                match (tally.daily, tally.goal) {
                    (true, 0) => "a day",
                    (false, 1..) => "in total",
                    _ => "",
                }
                .into(),
            );
        }
        What::Date(Date::Once(day)) => {
            let month = month_name(day.month());
            words.push(format!("{} {month} {}", day.day(), day.year()));
        }
        What::Date(Date::Yearly(month, day)) => {
            words.push(format!("{day} {}", month_name(*month)));
        }
    }
    words.retain(|word| !word.is_empty());
    words.join(" ")
}

fn read_tally(mut words: Vec<&str>) -> Option<(String, Tally)> {
    const DAILY: [&[&str]; 5] = [
        &["a", "day"],
        &["per", "day"],
        &["every", "day"],
        &["each", "day"],
        &["daily"],
    ];
    const TOTAL: [&[&str]; 2] = [&["in", "total"], &["total"]];
    let mut ends_with = |endings: &[&[&str]]| {
        let ending = endings.iter().find(|ending| {
            let start = words.len().checked_sub(ending.len());
            // Something has to be left that is counted.
            start.filter(|start| *start > 0).is_some_and(|start| {
                let same = |(word, end): (&&str, &&str)| word.eq_ignore_ascii_case(end);
                words[start..].iter().zip(ending.iter()).all(same)
            })
        });
        if let Some(ending) = ending {
            words.truncate(words.len() - ending.len());
        }
        ending.is_some()
    };
    let daily = ends_with(&DAILY);
    let total = !daily && ends_with(&TOTAL);
    let mut step = None;
    if let [.., by, count] = words[..]
        && by.eq_ignore_ascii_case("by")
        && let Some(count) = number(count)
    {
        step = Some(count);
        words.truncate(words.len() - 2);
    }
    let at = words.iter().rposition(|word| number(word).is_some());
    let goal = at.and_then(|at| number(words[at])).unwrap_or(0);
    let (name, unit) = match at {
        // `8 glasses of water`
        Some(0) => (&words[1..], &[][..]),
        Some(at) => (&words[..at], &words[at + 1..]),
        None => (&words[..], &[][..]),
    };
    let (name, unit) = (name.join(" "), unit.join(" "));
    let tally = Tally {
        count: 0,
        goal,
        step: step.unwrap_or_else(|| usual_step(goal, &unit)),
        unit,
        daily: daily || (goal > 0 && !total),
        streak: 0,
        day: civil::Date::default(),
    };
    (!name.is_empty()).then_some((name, tally))
}

fn number(word: &str) -> Option<u32> {
    let plain = word.chars().all(|digit| digit.is_ascii_digit());
    let number = plain.then(|| word.parse().ok()).flatten();
    number.filter(|number| (1..=MOST).contains(number))
}

/// How much is added at once, if nobody says it. Nobody wants to count 2000 ml
/// one by one.
fn usual_step(goal: u32, unit: &str) -> u32 {
    if goal <= FEW {
        return 1;
    }
    let is_drink = ["ml", "cl", "oz"]
        .iter()
        .any(|u| u.eq_ignore_ascii_case(unit));
    // People drink out of glasses, and eight of them are what is recommended.
    let parts: &[u32] = if is_drink {
        &[8, 10, 5, 4, 2]
    } else {
        &[10, 8, 5, 4, 2]
    };
    let steps = parts.iter().filter(|parts| goal.is_multiple_of(**parts));
    let mut steps = steps.map(|parts| goal / parts);
    steps.find(|step| *step < 10 || step % 5 == 0).unwrap_or(1)
}

fn read_date(words: &[&str], today: civil::Date) -> Option<(String, Date)> {
    let (at, count, date) = (0..words.len()).find_map(|at| {
        let (count, date) = date_at(&words[at..], today)?;
        Some((at, count, date))
    })?;
    let mut name: Vec<&str> = words[..at].to_vec();
    if name
        .last()
        .is_some_and(|word| ["on", "until", "till"].contains(&&*word.to_lowercase()))
    {
        name.pop();
    }
    name.extend(&words[at + count..]);
    Some((name.join(" "), date))
}

/// Reads a date at the start of some words. Returns how many belong to it.
fn date_at(words: &[&str], today: civil::Date) -> Option<(usize, Date)> {
    let word = |at: usize| words.get(at).copied();
    // in 30 days
    if let (Some(first), Some(count), Some(unit)) = (word(0), word(1).and_then(number), word(2))
        && first.eq_ignore_ascii_case("in")
    {
        let days = match unit.to_lowercase().as_str() {
            "day" | "days" => 1,
            "week" | "weeks" => 7,
            _ => return None,
        };
        let day = today.checked_add(Span::new().try_days(count * days).ok()?);
        return Some((3, Date::Once(day.ok()?)));
    }
    // 2027-02-14
    let parts: Vec<&str> = word(0)?.split('-').collect();
    if let [year, month, day] = parts[..]
        && year.len() == 4
    {
        return Some((1, whole(part(day)?, part(month)?, Some(year), today)?));
    }
    // 14.2.2027, 14.2.27 and 14.2.
    let parts: Vec<&str> = word(0)?.split('.').collect();
    if let [day, month, year] = parts[..] {
        let year = (!year.is_empty()).then_some(year);
        return Some((1, whole(part(day)?, part(month)?, year, today)?));
    }
    // 14 Feb and Feb 14, both with a year or without one
    let (first, second) = (word(0)?, word(1)?);
    let (day, month) = match (ordinal(first), ordinal(second)) {
        (Some(day), None) => (day, month(second)?),
        (None, Some(day)) => (day, month(first)?),
        _ => return None,
    };
    let year = word(2).filter(|year| year.len() == 4 && number(year).is_some());
    let date = whole(day, month, year, today)?;
    Some((if year.is_some() { 3 } else { 2 }, date))
}

fn whole(day: i8, month: i8, year: Option<&str>, today: civil::Date) -> Option<Date> {
    // Without a year, it is any day that is there in some year.
    let known = year.map_or(Some(2028), |word| in_full(word, today))?;
    let date = civil::Date::new(known, month, day).ok()?;
    Some(if year.is_some() {
        Date::Once(date)
    } else {
        Date::Yearly(month, day)
    })
}

/// The year that is meant. With two digits, it is the closest one that ends with them.
fn in_full(word: &str, today: civil::Date) -> Option<i16> {
    let is_plain = word.chars().all(|digit| digit.is_ascii_digit());
    let year: i16 = word.parse().ok().filter(|_| is_plain)?;
    match word.len() {
        4 => Some(year),
        2 => (today.year() - 49..=today.year() + 50).find(|near| near % 100 == year),
        _ => None,
    }
}

/// A day or a month as a number.
fn part(word: &str) -> Option<i8> {
    number(word)?.try_into().ok()
}

/// A day of a month, such as `14`, `14.`, `14,` or `14th`.
fn ordinal(word: &str) -> Option<i8> {
    let end = word
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(word.len());
    let (digits, rest) = word.split_at(end);
    let rest = rest.trim_end_matches(['.', ',']).to_lowercase();
    let is_day = ["", "st", "nd", "rd", "th"].contains(&rest.as_str());
    part(digits).filter(|day| is_day && *day <= 31)
}

/// The number of a month, by its name or the beginning of it.
fn month(word: &str) -> Option<i8> {
    let word = word.trim_end_matches(['.', ',']).to_lowercase();
    let is_it = |month: &i8| month_name(*month).to_lowercase().starts_with(&word);
    (1..=12).find(is_it).filter(|_| word.len() >= 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::{ToSpan, civil::date as day};

    fn today() -> civil::Date {
        day(2026, 12, 25)
    }

    fn tally(text: &str) -> (String, Tally) {
        match read(text, today()) {
            Some((name, What::Tally(tally))) => (name, tally),
            other => panic!("{text}: {other:?}"),
        }
    }

    fn date(text: &str) -> (String, Date) {
        match read(text, today()) {
            Some((name, What::Date(date))) => (name, date),
            other => panic!("{text}: {other:?}"),
        }
    }

    fn with(text: &str) -> (Counters, u64) {
        let mut counters = Counters::default();
        let (name, what) = read(text, today()).unwrap();
        counters.obey(Command::Add { name, what }, today());
        let id = counters.list[0].id;
        (counters, id)
    }

    fn first(counters: &Counters) -> &Tally {
        match &counters.list[0].what {
            What::Tally(tally) => tally,
            What::Date(date) => panic!("{date:?}"),
        }
    }

    #[test]
    fn goals_are_read() {
        let (name, water) = tally("Water 8 glasses");
        assert_eq!((name.as_str(), water.goal, water.step), ("Water", 8, 1));
        assert!(water.unit == "glasses" && water.daily);
        assert_eq!(water.progress(), "0 of 8 glasses");
        let (name, water) = tally("8 glasses of water");
        assert_eq!((name.as_str(), water.goal), ("glasses of water", 8));
        let (name, books) = tally("Books 12 in total");
        assert_eq!(
            (name.as_str(), books.goal, books.daily),
            ("Books", 12, false)
        );
        let (name, coffee) = tally("Coffee a day");
        assert_eq!(
            (name.as_str(), coffee.goal, coffee.daily),
            ("Coffee", 0, true)
        );
        let (name, laps) = tally("Laps");
        assert_eq!((name.as_str(), laps.goal, laps.daily), ("Laps", 0, false));
        assert_eq!(tally("Room 101 cleaned 3").0, "Room 101 cleaned");
        assert_eq!(tally("Daily").0, "Daily", "something has to be counted");
        assert!(read("  ", today()).is_none() && read("8", today()).is_none());
    }

    #[test]
    fn large_goals_go_in_steps() {
        let step = |text| tally(text).1.step;
        assert_eq!(step("Water 2000 ml"), 250);
        assert_eq!(step("Water 64 oz"), 8);
        assert_eq!(step("Walk 10000 steps"), 1000);
        assert_eq!(step("Read 120 min"), 15);
        assert_eq!(step("Read 97 pages"), 1);
        assert_eq!(step("Water 2000 ml by 330 a day"), 330);
        assert_eq!(step("Stand by me"), 1);
    }

    #[test]
    fn dates_are_read() {
        let trip = |date| (String::from("Trip"), date);
        let once = Date::Once(day(2027, 2, 14));
        for text in [
            "Trip 14 Feb 2027",
            "Trip on February 14, 2027",
            "Trip 2027-02-14",
            "14.2.2027 Trip",
            "Trip 14.2.27",
            "trip 14th feb 2027",
        ] {
            let (name, date) = date(text);
            assert_eq!((name.to_lowercase(), date), (String::from("trip"), once));
        }
        assert_eq!(date("Trip 14 feb"), trip(Date::Yearly(2, 14)));
        assert_eq!(date("Trip 14.2."), trip(Date::Yearly(2, 14)));
        assert_eq!(date("Trip in 2 weeks"), trip(Date::Once(day(2027, 1, 8))));
        assert_eq!(date("29 Feb").1, Date::Yearly(2, 29));
        assert_eq!(date("Born 3.5.98").1, Date::Once(day(1998, 5, 3)));
        assert_eq!(date("Born 1.1.00").1, Date::Once(day(2000, 1, 1)));
        for text in [
            "Trip 31 Feb",
            "Marathon 14",
            "Level 3.5",
            "Version 1.2.3",
            "In 3 rooms",
        ] {
            assert!(
                !matches!(read(text, today()), Some((_, What::Date(_)))),
                "{text}"
            );
        }
    }

    #[test]
    fn days_are_left_or_over() {
        let birthday = Date::Yearly(12, 24);
        assert_eq!(birthday.days(today()), 364);
        assert_eq!(birthday.days(day(2026, 12, 24)), 0);
        assert_eq!(Date::Once(day(2026, 12, 20)).days(today()), -5);
        let leap = Date::Yearly(2, 29);
        assert_eq!(leap.day(today()), day(2027, 2, 28));
        assert_eq!(leap.day(day(2027, 3, 1)), day(2028, 2, 29));
    }

    #[test]
    fn what_is_written_is_read_the_same_way() {
        for text in [
            "Water 8 glasses",
            "Water 2000 ml by 330",
            "Books 12 in total",
            "Coffee a day",
            "Laps",
            "Laps by 5",
            "Trip 14 February 2027",
            "Birthday 29 February",
            "1 May",
        ] {
            let (name, what) = read(text, today()).unwrap();
            assert_eq!(write(&Counter { id: 1, name, what }), text);
        }
    }

    #[test]
    fn counting_stops_at_nothing() {
        let (mut counters, id) = with("Walk 100 steps");
        let mut step = |back| {
            counters.obey(Command::Step { id, back }, today());
            first(&counters).count
        };
        assert_eq!([step(false), step(false), step(true)], [10, 20, 10]);
        assert_eq!([step(true), step(true)], [0, 0]);
        let mut counted = first(&with("Laps").0).clone();
        counted.count = MOST;
        counters.list[0].what = What::Tally(counted);
        counters.obey(Command::Step { id, back: false }, today());
        assert_eq!(first(&counters).count, MOST);
    }

    #[test]
    fn a_day_with_enough_goes_on_with_the_row() {
        let (mut counters, id) = with("Water 2");
        let mut now = today();
        let mut next = |counters: &mut Counters, days: i32| {
            now += days.days();
            assert_eq!(counters.begin(now), days > 0);
            assert!(!counters.begin(now), "it is the same day now");
            now
        };
        let drink = |counters: &mut Counters, count: usize, now| {
            for _ in 0..count {
                counters.obey(Command::Step { id, back: false }, now);
            }
            first(counters).days_in_a_row()
        };
        let now = next(&mut counters, 0);
        assert_eq!(drink(&mut counters, 1, now), 0);
        assert!(counters.behind().is_some());
        assert_eq!(drink(&mut counters, 2, now), 1);
        assert!(counters.behind().is_none() && first(&counters).share() == 1.0);
        let now = next(&mut counters, 1);
        assert_eq!(
            (first(&counters).count, first(&counters).days_in_a_row()),
            (0, 1)
        );
        assert_eq!(drink(&mut counters, 2, now), 2);
        next(&mut counters, 2);
        assert_eq!(first(&counters).days_in_a_row(), 0, "a day was left out");
    }

    #[test]
    fn a_journey_to_the_west_does_not_start_over() {
        let (mut counters, id) = with("Water 8");
        counters.obey(Command::Step { id, back: false }, today());
        assert!(!counters.begin(today() - 1.day()));
        assert_eq!(first(&counters).count, 1);
        assert!(counters.begin(today() - 400.days()), "a clock was wrong");
    }

    #[test]
    fn what_was_counted_stays_when_it_is_changed() {
        let (mut counters, id) = with("Water 8");
        counters.obey(Command::Step { id, back: false }, today());
        let mut change = |text| {
            let (name, what) = read(text, today()).unwrap();
            counters.obey(Command::Change { id, name, what }, today());
            counters.list[0].clone()
        };
        let water = change("Green tea 5 cups");
        assert_eq!((water.id, water.name.as_str()), (id, "Green tea"));
        assert!(matches!(&water.what, What::Tally(tally) if tally.count == 1 && tally.goal == 5));
        change("Tea 5 in total");
        let tea = change("Tea 5");
        assert!(
            matches!(&tea.what, What::Tally(tally) if tally.count == 1),
            "it is still today"
        );
        assert!(matches!(change("Trip 14 Feb").what, What::Date(_)));
        assert!(matches!(&change("Tea 5").what, What::Tally(tally) if tally.count == 0));
    }

    #[test]
    fn counters_can_be_moved_and_removed() {
        let mut counters = Counters::default();
        for text in ["A", "B", "C"] {
            let (name, what) = read(text, today()).unwrap();
            counters.obey(Command::Add { name, what }, today());
        }
        let names = |counters: &Counters| -> String {
            counters
                .list
                .iter()
                .map(|counter| counter.name.as_str())
                .collect()
        };
        counters.obey(Command::Move(1, 1), today());
        assert_eq!(names(&counters), "BAC");
        counters.obey(Command::Move(3, -9), today());
        assert_eq!(names(&counters), "CBA");
        counters.obey(Command::Remove(2), today());
        assert_eq!(names(&counters), "CA");
        let text = serde_json::to_string(&counters).unwrap();
        assert_eq!(serde_json::from_str::<Counters>(&text).unwrap(), counters);
    }
}
