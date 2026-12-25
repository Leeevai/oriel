//! Things that are counted, such as glasses of water, and the days until something.

use crate::{calendar::month_name, dates, numbers, region::Region, units, when::Here};
use jiff::civil;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The largest number that is counted.
const MOST: Amount = Amount::whole(1_000_000);
/// Up to this goal, everything is counted one by one.
const FEW: Amount = Amount::whole(50);

/// How much there is of something. It is kept in thousandths, so that adding ten times 0.1
/// makes exactly one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Amount(u64);

impl Amount {
    const ONE: u64 = 1000;

    pub const fn whole(number: u32) -> Self {
        Self(number as u64 * Self::ONE)
    }

    /// The closest amount to a number, but nothing beyond [`MOST`].
    fn near(number: f64) -> Self {
        Self((number * Self::ONE as f64).round() as u64).min(MOST)
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// What is missing until it is as much as another one.
    pub fn until(self, other: Self) -> Self {
        Self(other.0.saturating_sub(self.0))
    }

    fn is_multiple_of(self, step: u64) -> bool {
        self.0.is_multiple_of(step)
    }

    /// Writes it the way people do in a region: `10,000` or `1.5`.
    pub fn written(self, region: Region) -> String {
        // Four digits can be read without help.
        if self.0 < 10_000 * Self::ONE {
            region.plain(&self.digits())
        } else {
            region.number(&self.digits())
        }
    }

    /// Writes it as programs do.
    fn digits(self) -> String {
        let (whole, part) = (self.0 / Self::ONE, self.0 % Self::ONE);
        if part == 0 {
            return whole.to_string();
        }
        let part = format!("{part:03}");
        format!("{whole}.{}", part.trim_end_matches('0'))
    }
}

impl Serialize for Amount {
    /// A whole number stays one, so that older versions can read it.
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if self.is_multiple_of(Self::ONE) {
            to.serialize_u64(self.0 / Self::ONE)
        } else {
            to.serialize_f64(self.0 as f64 / Self::ONE as f64)
        }
    }
}

impl<'de> Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        f64::deserialize(from).map(Self::near)
    }
}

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
    pub count: Amount,
    /// How much there should be. There is no goal if it is 0.
    #[serde(default)]
    pub goal: Amount,
    /// What is counted, such as `glasses`. It may be empty.
    #[serde(default)]
    pub unit: String,
    /// How much is added at once.
    pub step: Amount,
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
    pub fn has_goal(&self) -> bool {
        !self.goal.is_zero()
    }

    /// Whether the goal is reached.
    pub fn is_enough(&self) -> bool {
        self.has_goal() && self.count >= self.goal
    }

    /// The part of the goal that is reached, from 0 to 1.
    pub fn share(&self) -> f32 {
        if !self.has_goal() {
            return 0.0;
        }
        (self.count.0 as f32 / self.goal.0 as f32).min(1.0)
    }

    /// How much was counted, such as `3 of 8 glasses`.
    pub fn progress(&self, region: Region) -> String {
        let of = if self.has_goal() {
            format!(" of {}", self.goal.written(region))
        } else {
            String::new()
        };
        let text = format!("{}{of} {}", self.count.written(region), self.unit);
        text.trim_end().into()
    }

    /// On how many days in a row there was enough.
    pub fn days_in_a_row(&self) -> u32 {
        if self.daily && self.has_goal() {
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
        self.count = Amount::default();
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
                    let Amount(count) = tally.count;
                    let count = if back {
                        count.saturating_sub(tally.step.0)
                    } else {
                        count + tally.step.0
                    };
                    tally.count = Amount(count).min(MOST);
                }
            }
            Command::Reset(id) => {
                if let Some(tally) = self.tally(id) {
                    (tally.count, tally.streak) = (Amount::default(), 0);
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
            What::Tally(tally) if tally.daily && tally.has_goal() && !tally.is_enough() => {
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
/// - `Water 1.5 l by 0.25` goes in steps, `Push-ups` has no goal
/// - `Trip 14 Feb 2027` is a date, `Birthday 14 Feb` one in every year
/// - `Exam in 30 days`, `Trip next friday`
///
/// Otherwise, it says what is wrong.
pub fn read(text: &str, here: Here) -> Result<(String, What), &'static str> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if let Some((range, date)) = dates::find(&words, here)? {
        let rest = [&words[..range.start], &words[range.end..]].concat();
        return Ok((name(&rest), What::Date(date)));
    }
    read_tally(words, here.region).map(|(name, tally)| (name, What::Tally(tally)))
}

/// Writes a counter in a way that [`read`] understands.
pub fn write(counter: &Counter, region: Region) -> String {
    let mut words = vec![counter.name.clone()];
    match &counter.what {
        What::Tally(tally) => {
            if tally.has_goal() {
                words.push(region.plain(&tally.goal.digits()));
                words.push(tally.unit.clone());
            }
            if tally.step != usual_step(tally.goal, &tally.unit) {
                words.push(format!("by {}", region.plain(&tally.step.digits())));
            }
            words.push(
                match (tally.daily, tally.has_goal()) {
                    (true, false) => "a day",
                    (false, true) => "in total",
                    _ => "",
                }
                .into(),
            );
        }
        What::Date(Date::Once(day)) => {
            words.push(region.date(day.day(), month_name(day.month()), day.year()));
        }
        What::Date(Date::Yearly(month, day)) => {
            words.push(region.day(*day, month_name(*month)));
        }
    }
    words.retain(|word| !word.is_empty());
    words.join(" ")
}

/// Joins the words of a name, without what stood between it and the rest.
fn name(words: &[&str]) -> String {
    let is_mark = |c: char| c.is_whitespace() || ",;:-–—".contains(c);
    words.join(" ").trim_matches(is_mark).into()
}

fn read_tally(mut words: Vec<&str>, region: Region) -> Result<(String, Tally), &'static str> {
    const DAILY: [&[&str]; 5] = [
        &["a", "day"],
        &["per", "day"],
        &["every", "day"],
        &["each", "day"],
        &["daily"],
    ];
    const TOTAL: [&[&str]; 2] = [&["in", "total"], &["total"]];
    const OTHERS: [&[&str]; 9] = [
        &["a", "week"],
        &["per", "week"],
        &["every", "week"],
        &["weekly"],
        &["a", "month"],
        &["per", "month"],
        &["every", "month"],
        &["monthly"],
        &["an", "hour"],
    ];
    let mut step = cut_step(&mut words, region.decimal);
    if cut_ending(&mut words, &OTHERS) {
        return Err("Only every day, or in total");
    }
    let daily = cut_ending(&mut words, &DAILY);
    let total = !daily && cut_ending(&mut words, &TOTAL);
    step = step.or_else(|| cut_step(&mut words, region.decimal));

    let (mut last, mut at) = (None, 0);
    while at < words.len() {
        // The last number is the goal: `Room 101 cleaned 3`
        at = match Count::read(&words, at, region.decimal) {
            Some(count) => {
                let end = count.end;
                last = Some((at, count));
                end
            }
            None => at + 1,
        };
    }
    let goal = last.as_ref().map_or(0.0, |(_, count)| count.number);
    if goal > MOST.0 as f64 / Amount::ONE as f64 {
        return Err("A million at most");
    }
    let goal = Amount::near(goal);
    let (name, unit) = match last {
        None => (name(&words), String::new()),
        Some((0, count)) => {
            let rest = &words[count.end..];
            // `10000 steps` counts steps, but nobody counts litres of nothing.
            if let [unit] = rest
                && units::convert(&format!("1 {unit}"), Region::USUAL).is_some()
            {
                return Err("Count what?");
            }
            let of = rest.iter().position(|word| word.eq_ignore_ascii_case("of"));
            let (unit, rest) = match (of, rest) {
                // 8 glasses of water
                (Some(of), _) if of > 0 || !count.unit.is_empty() => (&rest[..of], &rest[of + 1..]),
                // 2 l water
                (_, [unit, _, ..]) if count.unit.is_empty() && is_unit(unit) => rest.split_at(1),
                _ => rest.split_at(0),
            };
            (name(rest), join_unit(count.unit, unit))
        }
        Some((at, count)) => (
            name(&words[..at]),
            join_unit(count.unit, &words[count.end..]),
        ),
    };
    if name.is_empty() {
        return Err("Count what?");
    }
    let step = match step {
        Some((number, from)) => {
            let number = in_unit(number, from, &unit).ok_or("Steps need the same unit")?;
            Some(Amount::near(number)).filter(|step| !step.is_zero())
        }
        None => None,
    };
    let tally = Tally {
        count: Amount::default(),
        goal,
        step: step.unwrap_or_else(|| usual_step(goal, &unit)),
        unit,
        daily: daily || (!goal.is_zero() && !total),
        streak: 0,
        day: civil::Date::default(),
    };
    Ok((name, tally))
}

/// Takes one of some endings away. Something has to be left that is counted.
fn cut_ending(words: &mut Vec<&str>, endings: &[&[&str]]) -> bool {
    let is_there = |ending: &&&[&str]| {
        let start = words.len().checked_sub(ending.len());
        start.filter(|start| *start > 0).is_some_and(|start| {
            let same = |(word, end): (&&str, &&str)| word.eq_ignore_ascii_case(end);
            words[start..].iter().zip(ending.iter()).all(same)
        })
    };
    let Some(ending) = endings.iter().find(is_there) else {
        return false;
    };
    words.truncate(words.len() - ending.len());
    true
}

/// Takes the end away that says how much is added at once, such as `by 250 ml`. Returns the
/// number and its unit.
fn cut_step<'a>(words: &mut Vec<&'a str>, decimal: char) -> Option<(f64, &'a str)> {
    let by = words
        .iter()
        .rposition(|word| word.eq_ignore_ascii_case("by"))
        .filter(|by| *by > 0)?;
    let count = Count::read(words, by + 1, decimal)?;
    let unit = match words[count.end..] {
        [] => count.unit,
        [unit] if count.unit.is_empty() => unit,
        _ => return None,
    };
    words.truncate(by);
    Some((count.number, unit))
}

/// Turns a number of one unit into that of another one. Without a unit, it has the same.
fn in_unit(number: f64, from: &str, to: &str) -> Option<f64> {
    if from.is_empty() || from.eq_ignore_ascii_case(to) {
        return Some(number);
    }
    // One glass, and eight glasses
    if to.len() > from.len() && to.to_lowercase().starts_with(&from.to_lowercase()) {
        return Some(number);
    }
    let text = format!("{number} {from} to {to}");
    let converted = units::convert(&text, Region::USUAL)?;
    Some(converted.value)
}

/// A number among some words.
struct Count<'a> {
    /// The place of the first word behind it.
    end: usize,
    number: f64,
    /// The unit, if there was no space before it.
    unit: &'a str,
}

impl<'a> Count<'a> {
    /// Reads a number at some word: `8`, `10 000`, `10k`, `2000ml`, `50x` or `1½`.
    fn read(words: &[&'a str], at: usize, decimal: char) -> Option<Self> {
        let trim = |word: &&'a str| word.trim_end_matches([',', ';']);
        let plain: Vec<&'a str> = words.get(at..)?.iter().map(trim).collect();
        let first = *plain.first()?;
        let known = numbers::read_words(&plain, decimal);
        let count = if let Some((used, number)) = known {
            let next = plain.get(used).copied().unwrap_or("");
            let (used, number) = match numbers::fraction(next).filter(|part| *part < 1.0) {
                _ if next.eq_ignore_ascii_case("k") => (used + 1, number * 1000.0),
                Some(part) => (used + 1, number + part),
                None => (used, number),
            };
            (at + used, number, "")
        } else if let Some(number) = numbers::fraction(first) {
            (at + 1, number, "")
        } else {
            let word = match first.strip_prefix(['x', '×']) {
                Some(rest) if numbers::read(rest, decimal).is_some() => rest,
                _ => first,
            };
            let end = word.find(|c: char| c.is_alphabetic() || c == '×' || c == '%');
            let (digits, unit) = word.split_at(end.unwrap_or(word.len()));
            let number = numbers::read(digits, decimal)?;
            match unit {
                "k" | "K" => (at + 1, number * 1000.0, ""),
                "" | "x" | "×" => (at + 1, number, ""),
                unit if is_unit(unit) => (at + 1, number, unit),
                _ => return None,
            }
        };
        let (end, number, unit) = count;
        // Less than that is nothing.
        (number >= 0.001).then_some(Self { end, number, unit })
    }
}

fn join_unit(first: &str, rest: &[&str]) -> String {
    let rest = rest.iter().copied();
    let words = std::iter::once(first).chain(rest);
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    name(&words)
}

/// Whether many people count that. A unit that is not here can be one too, but may as well
/// be a part of the name.
pub(crate) fn is_unit(word: &str) -> bool {
    const KNOWN: [&str; 48] = [
        "ml", "cl", "dl", "l", "litre", "litres", "liter", "liters", "oz", "mg", "g", "kg", "lb",
        "lbs", "m", "km", "mi", "mile", "miles", "s", "sec", "min", "mins", "minute", "minutes",
        "h", "hour", "hours", "cal", "kcal", "kj", "%", "x", "×", "time", "times", "glass",
        "glasses", "cup", "cups", "bottle", "bottles", "page", "pages", "chapter", "chapters",
        "step", "steps",
    ];
    KNOWN.iter().any(|unit| unit.eq_ignore_ascii_case(word))
}

/// How much is added at once, if nobody says it. Nobody wants to count 2000 ml
/// one by one.
fn usual_step(goal: Amount, unit: &str) -> Amount {
    let is_one_of = |units: &[&str]| units.iter().any(|one| one.eq_ignore_ascii_case(unit));
    let is_litres = is_one_of(&["l", "litre", "litres", "liter", "liters"]);
    let is_whole = goal.is_multiple_of(Amount::ONE);
    if !goal.is_zero() && (is_litres || !is_whole) && goal <= FEW {
        // A large glass is a quarter of a litre.
        let steps: &[u64] = if is_litres {
            &[250, 100, 50, 10]
        } else {
            &[500, 250, 100, 50, 10]
        };
        let step = steps.iter().find(|step| goal.is_multiple_of(**step));
        return Amount(step.copied().unwrap_or(Amount::ONE.min(goal.0)));
    }
    if goal <= FEW || !is_whole {
        return Amount::whole(1);
    }
    // People drink out of glasses, and eight of them are what is recommended.
    let parts: &[u64] = if is_one_of(&["ml", "cl", "oz"]) {
        &[8, 10, 5, 4, 2]
    } else {
        &[10, 8, 5, 4, 2]
    };
    let whole = goal.0 / Amount::ONE;
    let steps = parts.iter().filter(|parts| whole.is_multiple_of(**parts));
    let mut steps = steps.map(|parts| whole / parts);
    let step = steps.find(|step| *step < 10 || step % 5 == 0).unwrap_or(1);
    Amount(step * Amount::ONE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::{ToSpan, civil::date as day};

    fn today() -> civil::Date {
        day(2026, 12, 25)
    }

    fn here() -> Here {
        Here {
            time: today().at(12, 0, 0, 0),
            ..Here::default()
        }
    }

    fn read(text: &str) -> Result<(String, What), &'static str> {
        super::read(text, here())
    }

    fn tally(text: &str) -> (String, Tally) {
        match read(text) {
            Ok((name, What::Tally(tally))) => (name, tally),
            other => panic!("{text}: {other:?}"),
        }
    }

    fn with(text: &str) -> (Counters, u64) {
        let mut counters = Counters::default();
        let (name, what) = read(text).unwrap();
        counters.obey(Command::Add { name, what }, today());
        let id = counters.list[0].id;
        (counters, id)
    }

    fn whole(number: u32) -> Amount {
        Amount::whole(number)
    }

    fn first(counters: &Counters) -> &Tally {
        match &counters.list[0].what {
            What::Tally(tally) => tally,
            What::Date(date) => panic!("{date:?}"),
        }
    }

    /// Reads a goal, and writes what came of it: the name, the goal with its unit, and how
    /// much is added at once.
    fn goal(text: &str) -> [String; 3] {
        let (name, tally) = tally(text);
        let every = if tally.daily { " a day" } else { "" };
        let goal = format!("{} {}", tally.goal.digits(), tally.unit);
        let goal = format!("{}{every}", goal.trim_end());
        [name, goal, tally.step.digits()]
    }

    #[test]
    fn goals_are_read_the_way_people_type_them() {
        for (text, name, amount, step) in [
            ("Water 8 glasses", "Water", "8 glasses a day", "1"),
            ("Water: 8 glasses", "Water", "8 glasses a day", "1"),
            ("Books 12 in total", "Books", "12", "1"),
            ("Coffee a day", "Coffee", "0 a day", "1"),
            ("Laps", "Laps", "0", "1"),
            ("Room 101 cleaned 3", "Room 101 cleaned", "3 a day", "1"),
            ("Daily", "Daily", "0", "1"),
            // Large numbers
            ("Steps 10000", "Steps", "10000 a day", "1000"),
            ("Steps 10 000", "Steps", "10000 a day", "1000"),
            ("Steps 10,000", "Steps", "10000 a day", "1000"),
            ("Steps 10.000", "Steps", "10000 a day", "1000"),
            ("Steps 10'000", "Steps", "10000 a day", "1000"),
            ("Steps 10k", "Steps", "10000 a day", "1000"),
            ("Steps 10 K", "Steps", "10000 a day", "1000"),
            ("Steps 7.5k", "Steps", "7500 a day", "750"),
            ("Walk 10 000 steps", "Walk", "10000 steps a day", "1000"),
            // Parts
            ("Water 1.5 l", "Water", "1.5 l a day", "0.25"),
            ("Water 1,5 l", "Water", "1.5 l a day", "0.25"),
            ("Water 1.5l", "Water", "1.5 l a day", "0.25"),
            ("Water 1 1/2 l", "Water", "1.5 l a day", "0.25"),
            ("Water 1½ l", "Water", "1.5 l a day", "0.25"),
            ("Water 2 l", "Water", "2 l a day", "0.25"),
            ("Juice 0.3 l", "Juice", "0.3 l a day", "0.1"),
            ("Pills 2.5", "Pills", "2.5 a day", "0.5"),
            ("Run 42.195 km in total", "Run", "42.195 km", "1"),
            // Units and names in another order
            ("8 glasses of water", "water", "8 glasses a day", "1"),
            ("2 l water", "water", "2 l a day", "0.25"),
            ("2l of water a day", "water", "2 l a day", "0.25"),
            ("10000 steps", "steps", "10000 a day", "1000"),
            ("50 push-ups", "push-ups", "50 a day", "1"),
            ("Drink 8 cups of tea", "Drink", "8 cups of tea a day", "1"),
            ("Push-ups 50x", "Push-ups", "50 a day", "1"),
            ("Push-ups x50", "Push-ups", "50 a day", "1"),
            // These are no numbers.
            ("Films in 3D", "Films in 3D", "0", "1"),
            ("The 3rd", "The 3rd", "0", "1"),
            ("Mac-10", "Mac-10", "0", "1"),
            ("Water 0", "Water 0", "0", "1"),
        ] {
            assert_eq!(goal(text), [name, amount, step], "{text}");
        }
        assert_eq!(
            tally("Water 8 glasses").1.progress(here().region),
            "0 of 8 glasses"
        );
    }

    #[test]
    fn large_goals_go_in_steps() {
        for (text, step) in [
            ("Water 2000 ml", "250"),
            ("Water 2000ml", "250"),
            ("Water 64 oz", "8"),
            ("Read 120 min", "15"),
            ("Read 97 pages", "1"),
            ("Water 2000 ml by 330 a day", "330"),
            ("Water 2000 ml a day by 330", "330"),
            ("Water 2 l by 0.25", "0.25"),
            ("Water 2 l by 0,2", "0.2"),
            ("Water 2 l by 250 ml", "0.25"),
            ("Water 2 l by 330ml", "0.33"),
            ("Water 8 glasses by 1 glass", "1"),
            ("Laps by 5", "5"),
            ("Stand by me", "1"),
        ] {
            assert_eq!(goal(text)[2], step, "{text}");
        }
        assert_eq!(goal("Stand by me")[0], "Stand by me");
    }

    #[test]
    fn dates_are_read() {
        for (text, name, date) in [
            ("Trip 14 Feb 2027", "Trip", Date::Once(day(2027, 2, 14))),
            ("Trip: 14 Feb 2027", "Trip", Date::Once(day(2027, 2, 14))),
            ("Trip tomorrow", "Trip", Date::Once(day(2026, 12, 26))),
            ("Trip 14 Feb", "Trip", Date::Yearly(2, 14)),
            ("Born 3.5.98", "Born", Date::Once(day(1998, 5, 3))),
            ("Born 1.1.00", "Born", Date::Once(day(2000, 1, 1))),
            ("29 Feb", "", Date::Yearly(2, 29)),
            (
                "Run 5 km tomorrow",
                "Run 5 km",
                Date::Once(day(2026, 12, 26)),
            ),
        ] {
            assert_eq!(read(text), Ok((name.into(), What::Date(date))), "{text}");
        }
    }

    #[test]
    fn what_is_wrong_is_said() {
        for (text, wrong) in [
            ("  ", "Count what?"),
            ("8", "Count what?"),
            ("2 l", "Count what?"),
            ("Bad 31 Feb", "There is no such day"),
            ("Run 3 times a week", "Only every day, or in total"),
            ("Rent monthly", "Only every day, or in total"),
            ("Water 2 l by 3 pages", "Steps need the same unit"),
            ("Steps 10 000 000", "A million at most"),
        ] {
            assert_eq!(read(text), Err(wrong), "{text}");
        }
    }

    #[test]
    fn amounts_are_written_as_in_the_region() {
        let german = Region::new(false, ",", ".");
        let written = |number: f64, region| Amount::near(number).written(region);
        for (number, british, other) in [
            (0.0, "0", "0"),
            (8.0, "8", "8"),
            (1.5, "1.5", "1,5"),
            (2000.0, "2000", "2000"),
            (10_000.0, "10,000", "10.000"),
            (12_345.25, "12,345.25", "12.345,25"),
            (1_000_000.0, "1,000,000", "1.000.000"),
        ] {
            assert_eq!(written(number, Region::default()), british);
            assert_eq!(written(number, german), other);
        }
        let ten: u64 = (0..10).map(|_| Amount::near(0.1).0).sum();
        assert_eq!(Amount(ten), whole(1));
    }

    #[test]
    fn counters_of_older_versions_can_be_read() {
        let old = r#"{"list":[{"id":3,"name":"Water","what":{"tally":{"count":3,"goal":8,
            "unit":"glasses","step":1,"daily":true,"streak":2,"day":"2026-12-25"}}},
            {"id":4,"name":"Laps","what":{"tally":{"count":7,"step":1}}}],"next_id":4}"#;
        let counters: Counters = serde_json::from_str(old).unwrap();
        let water = first(&counters);
        assert_eq!((water.count, water.goal), (whole(3), whole(8)));
        // Whole numbers stay as they were in the file.
        let new = serde_json::to_string(&counters).unwrap();
        assert!(new.contains(r#""count":3,"goal":8,"#), "{new}");
        let (parts, _) = with("Water 1.5 l");
        let text = serde_json::to_string(&parts).unwrap();
        assert!(text.contains(r#""goal":1.5,"#), "{text}");
        assert_eq!(serde_json::from_str::<Counters>(&text).unwrap(), parts);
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
            "Water 1.5 l",
            "Water 1.5 l by 0.33",
            "Steps 10000",
            "Trip 14 February 2027",
            "Birthday 29 February",
            "1 May",
        ] {
            let (name, what) = read(text).unwrap();
            let counter = Counter { id: 1, name, what };
            assert_eq!(write(&counter, here().region), text);
            for month_first in [false, true] {
                let region = Region::new(month_first, ",", ".");
                let here = Here { region, ..here() };
                let again = super::read(&write(&counter, region), here).unwrap();
                assert_eq!(again, (counter.name.clone(), counter.what.clone()));
            }
        }
    }

    #[test]
    fn counting_stops_at_nothing() {
        let (mut counters, id) = with("Walk 100 steps");
        let mut step = |back| {
            counters.obey(Command::Step { id, back }, today());
            first(&counters).count
        };
        let steps = [step(false), step(false), step(true)];
        assert_eq!(steps, [10, 20, 10].map(whole));
        assert_eq!([step(true), step(true)], [0, 0].map(whole));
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
            (whole(0), 1)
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
        assert_eq!(first(&counters).count, whole(1));
        assert!(counters.begin(today() - 400.days()), "a clock was wrong");
    }

    #[test]
    fn what_was_counted_stays_when_it_is_changed() {
        let (mut counters, id) = with("Water 8");
        counters.obey(Command::Step { id, back: false }, today());
        let mut change = |text| {
            let (name, what) = read(text).unwrap();
            counters.obey(Command::Change { id, name, what }, today());
            counters.list[0].clone()
        };
        let water = change("Green tea 5 cups");
        assert_eq!((water.id, water.name.as_str()), (id, "Green tea"));
        assert!(
            matches!(&water.what, What::Tally(tally) if tally.count == whole(1) && tally.goal == whole(5))
        );
        change("Tea 5 in total");
        let tea = change("Tea 5");
        assert!(
            matches!(&tea.what, What::Tally(tally) if tally.count == whole(1)),
            "it is still today"
        );
        assert!(matches!(change("Trip 14 Feb").what, What::Date(_)));
        assert!(matches!(&change("Tea 5").what, What::Tally(tally) if tally.count.is_zero()));
    }

    #[test]
    fn counters_can_be_moved_and_removed() {
        let mut counters = Counters::default();
        for text in ["A", "B", "C"] {
            let (name, what) = read(text).unwrap();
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
