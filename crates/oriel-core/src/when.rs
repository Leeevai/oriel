//! How long something takes, or until when: what people type for a countdown.

use crate::{calendar, numbers, region::Region};
use jiff::{
    ToSpan,
    civil::{Date, DateTime, Time, Weekday},
};

const MINUTE: f64 = 60.0;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;
const WEEK: f64 = 7.0 * DAY;
/// The longest countdown, in seconds.
const LONGEST: f64 = 30.0 * DAY;

/// What time it is where somebody types, and how people write there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    pub time: DateTime,
    /// Whether times are written like 3:05 PM.
    pub twelve_hours: bool,
    pub region: Region,
}

/// When a countdown ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// After so many milliseconds.
    After(u64),
    /// When clocks show this.
    At(DateTime),
}

impl End {
    /// How long it takes until then, in milliseconds.
    pub fn length(self, now: DateTime) -> u64 {
        match self {
            Self::After(length) => length,
            Self::At(time) => time.duration_since(now).as_millis().max(0) as u64,
        }
    }
}

/// A countdown that somebody typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// What it is for. It may be empty.
    pub name: String,
    pub end: End,
}

/// Reads what people type for a countdown: how long it takes or until when, and what it
/// is for, in any order. `tea 4 min`, `1h 20m`, `half an hour`, `4:30`, `25` and `lunch at
/// 12:30` are all fine. Otherwise, it says what is missing.
pub fn read(text: &str, here: Here) -> Result<Wanted, &'static str> {
    read_as(text, here, false)
}

/// Reads a countdown like [`read`], but only where nothing else can be meant: a number
/// alone needs a unit, or somebody who asks for a timer.
pub fn read_exact(text: &str, here: Here) -> Option<Wanted> {
    read_as(text, here, true).ok()
}

fn read_as(text: &str, here: Here, exact: bool) -> Result<Wanted, &'static str> {
    const NOTHING: &str = "How long?";
    let words = Words::new(text, here.region.decimal);
    let count = words.typed.len();
    let time = (0..count).find_map(|at| Some((at, words.time(at, here, exact)?)));
    if let Some((start, (end, time))) = time {
        let name = words.name(start, end);
        let end = End::At(time.ok_or("That is over")?);
        return Ok(Wanted { name, end });
    }
    let (mut found, mut at) = (None, 0);
    while at < count {
        // The last one counts: in `25 min of work 5 min`, the first belongs to the name.
        // `at 25:00` is neither a length nor a time.
        let length = words.length(at);
        let length = length.filter(|_| !(words.at(at).contains(':') && words.is_marked(at)));
        at = match length {
            Some((end, seconds)) => {
                found = Some((at, end, seconds));
                end
            }
            None => at + 1,
        };
    }
    let is_asked_for = words.plain.iter().any(|word| is_timer(word));
    let alone = || words.number_alone().filter(|_| !exact || is_asked_for);
    let (start, end, seconds) = found.or_else(alone).ok_or(NOTHING)?;
    if seconds > LONGEST {
        return Err("30 days at most");
    }
    if seconds < 1.0 {
        return Err(NOTHING);
    }
    Ok(Wanted {
        name: words.name(start, end),
        end: End::After((seconds * 1000.0).round() as u64),
    })
}

fn is_timer(word: &str) -> bool {
    ["timer", "countdown"].contains(&word)
}

/// What stands between a name and a length or a time, and belongs to neither.
const JOINTS: [&str; 7] = ["in", "for", "at", "by", "after", "of", "on"];
/// What stands before a time.
const UNTIL: [&str; 14] = [
    "at", "@", "until", "till", "til", "'til", "by", "um", "bis", "à", "jusqu'à", "às", "om", "tot",
];

/// What somebody typed, word by word.
struct Words<'a> {
    typed: Vec<&'a str>,
    /// The same in small letters, and without what stands at the ends of words.
    plain: Vec<String>,
    /// What people put between whole numbers and parts.
    decimal: char,
}

impl<'a> Words<'a> {
    fn new(text: &'a str, decimal: char) -> Self {
        let mut typed = Vec::new();
        for word in text.split_whitespace() {
            let parts = match word.split_once('-') {
                // `5-minute` and `half-hour`
                Some((count, name)) if is_count(count) && unit(&plain(name)).is_some() => {
                    [count, name]
                }
                _ => match word.strip_prefix('@') {
                    Some(time) => [&word[..1], time],
                    None => [word, ""],
                },
            };
            typed.extend(parts.into_iter().filter(|part| !part.is_empty()));
        }
        let plain = typed.iter().map(|word| plain(word)).collect();
        Self {
            typed,
            plain,
            decimal,
        }
    }

    /// The word at some place, or an empty one behind the last.
    fn at(&self, at: usize) -> &str {
        self.plain.get(at).map_or("", String::as_str)
    }

    /// Whether a time has to follow the word before.
    fn is_marked(&self, at: usize) -> bool {
        at > 0 && self.is(at - 1, &UNTIL)
    }

    fn is(&self, at: usize, words: &[&str]) -> bool {
        words.contains(&self.at(at))
    }

    /// Reads a length at some word, such as `1h 20m` or `an hour and a half`. Returns
    /// where it ends, and its seconds.
    fn length(&self, start: usize) -> Option<(usize, f64)> {
        let (mut at, mut seconds, mut last) = (start, 0.0, None);
        loop {
            let joined = last.is_some() && self.is(at, &["and", "&", "+", "und"]);
            let from = at + usize::from(joined);
            let part = self.part(from);
            let part = part.or_else(|| self.rest(from, last?));
            let Some((end, more, unit)) = part else {
                break;
            };
            (at, last) = (end, Some(unit));
            seconds += more;
        }
        last.map(|_| (at, seconds))
    }

    /// Reads one length with its unit. Returns where it ends, its seconds, and those of
    /// the unit.
    fn part(&self, at: usize) -> Option<(usize, f64, f64)> {
        if let Some((first, second, third)) = with_colons(self.at(at)) {
            let (end, unit) = match unit(self.at(at + 1)) {
                Some(unit) if unit == HOUR || unit == MINUTE => (at + 2, unit),
                _ => (at + 1, MINUTE),
            };
            let seconds = match third {
                Some(third) => first * HOUR + second * MINUTE + third,
                None => (first + second / 60.0) * unit,
            };
            return Some((end, seconds, 1.0));
        }
        if let Some((seconds, unit)) = compact(self.at(at), self.decimal) {
            return Some((at + 1, seconds, unit));
        }
        let (mut end, mut count) = self.count(at)?;
        // Nobody means a unit of one letter after `a`.
        let is_word = self.at(end).chars().count() > 2;
        let unit = unit(self.at(end)).filter(|_| is_word || !self.is(end - 1, &["a", "an"]))?;
        end += 1;
        if let Some(more) = self.and_a_part(end) {
            (end, count) = (end + 3, count + more);
        }
        Some((end, count * unit, unit))
    }

    /// Reads a number without a unit after a length with one: in `4 min 30`, it counts
    /// seconds.
    fn rest(&self, at: usize, last: f64) -> Option<(usize, f64, f64)> {
        let word = self.at(at);
        // `10 min 2 eggs` is about two eggs.
        let is_rest = word.len() == 2 || self.at(at + 1).is_empty();
        let (unit, most) = smaller(last)?;
        let count = digits(word).filter(|count| is_rest && *count < most)?;
        Some((at + 1, count * unit, unit))
    }

    /// Reads how many there are of something: digits, or words such as `a quarter of an`.
    fn count(&self, at: usize) -> Option<(usize, f64)> {
        let of_a = |mut at: usize| {
            at += usize::from(self.is(at, &["of"]));
            at + usize::from(self.is(at, &["a", "an"]))
        };
        match (self.at(at), self.at(at + 1)) {
            ("a" | "an", "half" | "quarter" | "couple") => return self.count(at + 1),
            ("a" | "an" | "one", next) if unit(next).is_some() => return Some((at + 1, 1.0)),
            ("half", _) => return Some((of_a(at + 1), 0.5)),
            ("quarter", _) => return Some((of_a(at + 1), 0.25)),
            ("three" | "3", "quarters") => return Some((of_a(at + 2), 0.75)),
            ("couple", _) => return Some((of_a(at + 1), 2.0)),
            _ => {}
        }
        let words = self.plain.get(at..)?;
        let (used, mut count) = numbers::read_words(words, self.decimal)
            .or_else(|| numbers::spoken(words))
            .or_else(|| Some((1, numbers::fraction(words.first()?)?)))?;
        let mut end = at + used;
        if let Some(part) = numbers::fraction(self.at(end)).filter(|part| *part < 1.0) {
            (end, count) = (end + 1, count + part);
        } else if let Some(part) = self.and_a_part(end) {
            (end, count) = (end + 3, count + part);
        }
        Some((end, count))
    }

    /// Reads `and a half` or `and a quarter`.
    fn and_a_part(&self, at: usize) -> Option<f64> {
        let is_there = self.is(at, &["and"]) && self.is(at + 1, &["a"]);
        match self.at(at + 2) {
            "half" if is_there => Some(0.5),
            "quarter" if is_there => Some(0.25),
            _ => None,
        }
    }

    /// Finds a number that nothing says the unit of, at the end or at the start. It counts
    /// minutes. In the middle, it is part of a name, such as `room 5 cleaning`.
    fn number_alone(&self) -> Option<(usize, usize, f64)> {
        let count = self.plain.len();
        let read = |at: usize| {
            let (used, number) = numbers::read_words(&self.plain[at..], self.decimal)?;
            let end = at + used;
            let is_time = self.is_marked(at) || half_of_day(self.at(end)).is_some();
            (!is_time).then_some((at, end, number * MINUTE))
        };
        let mut all = (0..count).filter_map(read);
        all.find(|(_, end, _)| *end == count).or_else(|| read(0))
    }

    /// Reads a time of the day at some word, such as `at 15:00`, `3pm` or `tomorrow at
    /// noon`. Returns where it ends, and when it is, unless it is over.
    fn time(&self, start: usize, here: Here, exact: bool) -> Option<(usize, Option<DateTime>)> {
        let mut day = self.day(start);
        let mut at = day.map_or(start, |(end, _)| end);
        let is_marked = self.is(at, &UNTIL);
        let is_deadline = self.is(at, &["by"]);
        at += usize::from(is_marked);
        let (mut end, clock) = self.clock(at, is_marked || day.is_some())?;
        if day.is_none() {
            day = self.day(end);
            end = day.map_or(end, |(end, _)| end);
        }
        let next = self.at(end);
        if clock.is_bare {
            // `at 5 min` is a length, `look at 3 things` nothing for a clock, and `by 3`
            // could be half of a calculation.
            let is_last = next.is_empty() || day.is_some();
            let goes_on = next.starts_with(|c: char| c.is_ascii_digit()) || unit(next).is_some();
            let is_vague = match (exact, is_deadline) {
                (true, true) => true,
                (false, false) => false,
                _ => !is_last,
            };
            if goes_on || is_vague {
                return None;
            }
        }
        let day = day.map(|(_, day)| day);
        Some((end, clock.next(here, day)))
    }

    /// Reads a day near a time.
    fn day(&self, at: usize) -> Option<(usize, Day)> {
        let known = match self.at(at) {
            "today" => Day::In(0),
            "tonight" => Day::Tonight,
            "tomorrow" => Day::In(1),
            "on" | "next" | "this" => return self.weekday(at + 1),
            _ => return self.weekday(at),
        };
        Some((at + 1, known))
    }

    fn weekday(&self, at: usize) -> Option<(usize, Day)> {
        weekday(self.at(at)).map(|day| (at + 1, Day::Next(day)))
    }

    /// Reads what a clock shows. Without something that says so, `15:00` is a length.
    fn clock(&self, at: usize, is_time: bool) -> Option<(usize, Clock)> {
        let exactly = |hour, minute| Clock {
            hour,
            minute,
            ..Clock::default()
        };
        let past = match (self.at(at), self.at(at + 1)) {
            ("noon" | "midday", _) if is_time => return Some((at + 1, exactly(12, 0))),
            ("midnight", _) if is_time => return Some((at + 1, exactly(0, 0))),
            ("half", "past") => Some(30),
            ("quarter", "past") => Some(15),
            ("quarter", "to") => Some(-15),
            _ => None,
        };
        if let Some(minutes) = past {
            let hour = digits(self.at(at + 2)).filter(|hour| (1.0..=12.0).contains(hour))? as i8;
            let (hour, minute) = match minutes {
                0.. => (hour, minutes),
                _ if hour == 1 => (12, 60 + minutes),
                _ => (hour - 1, 60 + minutes),
            };
            let half = half_of_day(self.at(at + 3));
            let clock = Clock {
                hour: half.map_or(hour, |half| half.hour(hour)),
                minute,
                can_be_later: half.is_none(),
                ..Clock::default()
            };
            return Some((at + 3 + usize::from(half.is_some()), clock));
        }
        let word = self.at(at);
        let end = word.find(|c: char| !c.is_ascii_digit() && !":.".contains(c));
        let (numbers, letters) = word.split_at(end.unwrap_or(word.len()));
        // What comes right after the digits can also be the next word.
        let (end, letters) = match letters {
            "" => (at + 2, self.at(at + 1)),
            letters => (at + 1, letters),
        };
        let half = half_of_day(letters);
        let is_clock = ["o'clock", "oclock", "o’clock", "uhr", "uur"].contains(&letters);
        let is_said = half.is_some() || is_clock;
        let end = if is_said { end } else { at + 1 };
        if !is_said && !is_time {
            return None;
        }
        let (hour, minute) = if let Some(minute) = letters.strip_prefix('h')
            && end == at + 1
            && word != numbers
        {
            // 15h30, as in France
            let minute = if minute.is_empty() { "00" } else { minute };
            (numbers, Some(minute))
        } else if !is_said && word != numbers {
            return None;
        } else if let Some((hour, minute)) = numbers.split_once([':', '.']) {
            (hour, Some(minute))
        } else if numbers.len() == 4 && numbers.is_ascii() {
            let (hour, minute) = numbers.split_at(2);
            (hour, Some(minute))
        } else {
            (numbers, None)
        };
        let (count, minutes) = (digits(hour)?, minute.unwrap_or("00"));
        let minutes = digits(minutes).filter(|_| minutes.len() == 2)?;
        let is_real = match half {
            Some(_) => (1.0..=12.0).contains(&count),
            None => count < 24.0,
        };
        if !is_real || minutes > 59.0 || hour.len() > 2 {
            return None;
        }
        let is_early = (1.0..=12.0).contains(&count) && !hour.starts_with('0');
        let clock = Clock {
            hour: half.map_or(count as i8, |half| half.hour(count as i8)),
            minute: minutes as i8,
            is_bare: minute.is_none() && !is_said,
            can_be_later: is_early && half.is_none(),
            has_minutes: minute.is_some(),
        };
        Some((end, clock))
    }

    /// What it is for: all the words outside of those from `start` to `end`.
    fn name(&self, start: usize, end: usize) -> String {
        let (mut before, mut after) = (0..start, end..self.typed.len());
        if before.end > 0 && self.is(before.end - 1, &JOINTS) {
            before.end -= 1;
        }
        // set a timer for tea, start a 5 minute countdown
        let mut at = usize::from(self.is(0, &["set", "start", "new", "add"]));
        let is_order = at > 0;
        at += usize::from(self.is(at, &["a", "an", "the", "my"]));
        if at < before.end && is_timer(self.at(at)) {
            before.start = at + 1;
            if before.start < before.end && self.is(before.start, &["for", "of", "to", "called"]) {
                before.start += 1;
            }
        } else if self.is(0, &["remind"]) && self.is(1, &["me"]) && start > 1 {
            before.start = 2.min(before.end);
            after.start += usize::from(after.len() > 1 && self.is(after.start, &["to"]));
        } else if is_order && at >= before.end {
            before.start = before.end;
        }
        if before.is_empty() && !after.is_empty() && is_timer(self.at(after.start)) {
            after.start += 1;
        }
        if after.len() > 1 && self.is(after.start, &["for", "of"]) {
            after.start += 1;
        }
        let words = [&self.typed[before], &self.typed[after]].concat();
        let name = words.join(" ");
        let marks = |c: char| c.is_whitespace() || ",;:-–—".contains(c);
        name.trim_matches(marks).into()
    }
}

/// A word in small letters, without what stands before and behind it.
fn plain(word: &str) -> String {
    let word = word.trim_start_matches('(');
    let word = word.trim_end_matches([')', ',', ';', ':', '.', '!']);
    word.to_lowercase()
}

/// A whole number of digits alone.
fn digits(word: &str) -> Option<f64> {
    let is_plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
    word.parse().ok().filter(|_| is_plain)
}

fn is_count(word: &str) -> bool {
    let word = plain(word);
    ["half", "quarter"].contains(&word.as_str())
        || numbers::read(&word, '.').is_some()
        || numbers::spoken(&[word]).is_some()
}

/// Two or three numbers with colons between them, all but the first below 60.
fn with_colons(word: &str) -> Option<(f64, f64, Option<f64>)> {
    let parts: Option<Vec<f64>> = word.split(':').map(digits).collect();
    let is_exact = word.split(':').skip(1).all(|part| part.len() == 2);
    let parts = parts.filter(|parts| is_exact && parts[1..].iter().all(|part| *part < 60.0))?;
    match parts.as_slice() {
        [first, second] => Some((*first, *second, None)),
        [first, second, third] => Some((*first, *second, Some(*third))),
        _ => None,
    }
}

/// A length in one word, such as `1h20m`, `1h20` or `90s`, in seconds, and the seconds of
/// its last unit.
fn compact(word: &str, decimal: char) -> Option<(f64, f64)> {
    let (mut rest, mut seconds, mut last) = (word, 0.0, None);
    while !rest.is_empty() {
        let end = rest.find(char::is_alphabetic).unwrap_or(rest.len());
        let (count, after) = rest.split_at(end);
        let end = after.find(|c: char| !c.is_alphabetic());
        let (name, after) = after.split_at(end.unwrap_or(after.len()));
        let unit = match (name, last) {
            // What follows `1h` counts minutes, and what follows `1m` seconds.
            ("", Some(last)) => {
                let (unit, most) = smaller(last)?;
                digits(count).filter(|count| *count < most)?;
                unit
            }
            // 1:30h
            _ if count.contains(':') && last.is_none() && after.is_empty() => {
                let (first, second, _) =
                    with_colons(count).filter(|(.., third)| third.is_none())?;
                let unit = unit(name).filter(|unit| [HOUR, MINUTE].contains(unit))?;
                return Some(((first + second / 60.0) * unit, 1.0));
            }
            _ => unit(name)?,
        };
        seconds += numbers::read(count, decimal)? * unit;
        (rest, last) = (after, Some(unit));
    }
    last.map(|unit| (seconds, unit))
}

/// The unit below another one, and how many of it that has.
fn smaller(unit: f64) -> Option<(f64, f64)> {
    let all = [WEEK, DAY, HOUR, MINUTE, 1.0];
    let at = all.iter().position(|one| *one == unit)?;
    all.get(at + 1).map(|next| (*next, unit / next))
}

/// How many seconds a unit has. People also type them in their own language.
fn unit(name: &str) -> Option<f64> {
    const UNITS: [(f64, &[&str]); 5] = [
        (
            1.0,
            &[
                "s", "sec", "secs", "second", "seconds", "sek", "sekunde", "sekunden", "seconde",
                "secondes", "seconden", "segundo", "segundos", "secondo", "secondi",
            ],
        ),
        (
            MINUTE,
            &[
                "m", "min", "mins", "minute", "minutes", "minuten", "minuut", "minuto", "minutos",
                "minuti",
            ],
        ),
        (
            HOUR,
            &[
                "h", "hr", "hrs", "hour", "hours", "std", "stunde", "stunden", "heure", "heures",
                "hora", "horas", "ora", "ore", "uur", "uren",
            ],
        ),
        (
            DAY,
            &[
                "d", "day", "days", "tag", "tage", "jour", "jours", "día", "días", "dia", "dias",
                "giorno", "giorni", "dag", "dagen",
            ],
        ),
        (
            WEEK,
            &[
                "w",
                "wk",
                "wks",
                "week",
                "weeks",
                "woche",
                "wochen",
                "semaine",
                "semaines",
                "semana",
                "semanas",
                "settimana",
                "settimane",
                "weken",
            ],
        ),
    ];
    let found = UNITS.iter().find(|(_, names)| names.contains(&name));
    found.map(|(seconds, _)| *seconds)
}

/// A day of the week, in full or by its first letters.
pub(crate) fn weekday(word: &str) -> Option<Weekday> {
    let days = Weekday::Monday.cycle_forward().take(7);
    let is_it = |day: &Weekday| calendar::day_name(*day).to_lowercase().starts_with(word);
    let mut days = days.filter(is_it);
    days.next().filter(|_| word.len() >= 3)
}

/// The day of a time.
#[derive(Clone, Copy)]
enum Day {
    /// So many days after today.
    In(i32),
    Tonight,
    /// The next one of these.
    Next(Weekday),
}

/// The half of the day that an hour from 1 to 12 is in.
#[derive(Clone, Copy)]
enum Half {
    Morning,
    Afternoon,
}

impl Half {
    /// The hour from 0 to 23.
    fn hour(self, hour: i8) -> i8 {
        match self {
            Self::Morning => hour % 12,
            Self::Afternoon => hour % 12 + 12,
        }
    }
}

fn half_of_day(word: &str) -> Option<Half> {
    match word {
        "am" | "a.m" => Some(Half::Morning),
        "pm" | "p.m" => Some(Half::Afternoon),
        _ => None,
    }
}

/// What a clock shows.
#[derive(Clone, Copy, Default)]
struct Clock {
    hour: i8,
    minute: i8,
    /// Whether it is an hour alone, with nothing to say that it is one.
    is_bare: bool,
    /// Whether it can be twelve hours later, too.
    can_be_later: bool,
    has_minutes: bool,
}

impl Clock {
    /// When a clock shows that next.
    fn next(self, here: Here, day: Option<Day>) -> Option<DateTime> {
        let Self { hour, minute, .. } = self;
        // Where clocks go to 24, `9:30` is in the morning, and 12 is noon.
        let is_exact = !here.twelve_hours && (self.has_minutes || hour == 12);
        let at = |hour: i8| Time::new(hour, minute, 0, 0).ok();
        let later = Half::Afternoon.hour(hour);
        let hours = match day {
            _ if !self.can_be_later || is_exact => [Some(hour), None],
            None | Some(Day::In(0)) => [Some(hour % 12), Some(later)],
            Some(Day::Tonight) => [Some(later), None],
            // On another day, people mean when they are awake.
            Some(_) if hour < 7 || hour == 12 => [Some(later), None],
            Some(_) => [Some(hour), None],
        };
        let today = here.time.date();
        let days: Vec<Date> = match day {
            None => vec![today, today.checked_add(1.day()).ok()?],
            Some(Day::Tonight) => vec![today],
            Some(Day::In(days)) => vec![today.checked_add(days.days()).ok()?],
            Some(Day::Next(weekday)) => {
                let next = today.nth_weekday(1, weekday).ok()?;
                let is_today = today.weekday() == weekday;
                is_today
                    .then_some(today)
                    .into_iter()
                    .chain([next])
                    .collect()
            }
        };
        let times = days.iter().flat_map(|day| {
            let hours = hours.into_iter().flatten();
            hours.filter_map(at).map(|time| day.to_datetime(time))
        });
        times.filter(|time| *time > here.time).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;
    use jiff::civil::date;

    /// A Tuesday, at half past two.
    fn here(twelve_hours: bool) -> Here {
        let time = date(2026, 12, 8).at(14, 30, 0, 0);
        Here {
            time,
            twelve_hours,
            ..Here::default()
        }
    }

    fn after(seconds: u64) -> End {
        End::After(seconds * 1000)
    }

    fn check(text: &str, twelve_hours: bool, name: &str, end: End) {
        let wanted = Wanted {
            name: name.into(),
            end,
        };
        assert_eq!(read(text, here(twelve_hours)), Ok(wanted), "{text}");
    }

    #[test]
    fn lengths_are_read_the_way_people_type_them() {
        for (text, name, seconds) in [
            // A number alone counts minutes.
            ("25", "", 25 * 60),
            ("1.5", "", 90),
            ("Laundry 2 45", "Laundry 2", 45 * 60),
            ("5 eggs", "eggs", 5 * 60),
            // Units, in one word or in more
            ("5 min", "", 5 * 60),
            ("90s", "", 90),
            ("90 sec.", "", 90),
            ("1.5 hours", "", 90 * 60),
            ("1,5h", "", 90 * 60),
            ("1,000 s", "", 1000),
            ("1 h 20 min", "", 80 * 60),
            ("1h 20m", "", 80 * 60),
            ("1h20m30s", "", 80 * 60 + 30),
            ("1 hour and 20 minutes", "", 80 * 60),
            ("1 hour, 20 minutes", "", 80 * 60),
            ("5-minute", "", 5 * 60),
            // Days
            ("1 day", "", 86_400),
            ("2d", "", 2 * 86_400),
            ("1 day 4 h", "", 28 * 3600),
            ("1 week", "", 7 * 86_400),
            ("30 days", "", 30 * 86_400),
            // A number after a unit counts the next one.
            ("4m30", "", 270),
            ("4 min 30", "", 270),
            ("4 min 30 pasta", "pasta", 270),
            ("1h20", "", 80 * 60),
            ("1 h 20", "", 80 * 60),
            ("1 hour 5", "", 65 * 60),
            ("1d4", "", 28 * 3600),
            ("1 day 4", "", 28 * 3600),
            ("10 min 2 eggs", "2 eggs", 10 * 60),
            // Colons
            ("4:30", "", 270),
            ("14:30", "", 14 * 60 + 30),
            ("4:30 min", "", 270),
            ("1:30 h", "", 90 * 60),
            ("1:30h", "", 90 * 60),
            ("1:00:05", "", 3605),
            // Words
            ("half an hour", "", 30 * 60),
            ("half hour", "", 30 * 60),
            ("half-hour", "", 30 * 60),
            ("a half hour", "", 30 * 60),
            ("an hour", "", 3600),
            ("a minute", "", 60),
            ("an hour and a half", "", 90 * 60),
            ("one and a half hours", "", 90 * 60),
            ("1 1/2 hours", "", 90 * 60),
            ("1½ h", "", 90 * 60),
            ("1/2 h", "", 30 * 60),
            ("quarter of an hour", "", 15 * 60),
            ("a quarter hour", "", 15 * 60),
            ("three quarters of an hour", "", 45 * 60),
            ("a couple of minutes", "", 120),
            ("five min", "", 5 * 60),
            ("twenty-five minutes", "", 25 * 60),
            ("forty five minutes", "", 45 * 60),
            // Other languages
            ("5 Minuten", "", 5 * 60),
            ("2 Stunden 10 Minuten", "", 130 * 60),
            ("1 Tag", "", 86_400),
            ("2 heures", "", 2 * 3600),
            ("3 horas", "", 3 * 3600),
            ("10 minuti", "", 10 * 60),
            // With what it is for
            ("tea 4 min", "tea", 240),
            ("Tea: 4 min", "Tea", 240),
            ("tea (4 min)", "tea", 240),
            ("Tea - 4 min", "Tea", 240),
            ("10m Call Sam", "Call Sam", 600),
            ("Laundry 2 45m", "Laundry 2", 45 * 60),
            ("Call Sam in 10 min", "Call Sam", 600),
            ("nap for half an hour", "nap", 30 * 60),
            ("5 min for tea", "tea", 5 * 60),
            ("20 min of reading", "reading", 20 * 60),
            ("25 min of work 5 min", "25 min of work", 5 * 60),
            ("Room 5 cleaning 1 h", "Room 5 cleaning", 3600),
            // What people say to other timers
            ("timer 5", "", 5 * 60),
            ("set timer 5 minutes", "", 5 * 60),
            ("set a timer for 5 minutes", "", 5 * 60),
            ("set a 5 minute timer", "", 5 * 60),
            ("5 min timer", "", 5 * 60),
            ("set a 10 min timer for pasta", "pasta", 600),
            ("Timer for tea 4 min", "tea", 240),
            ("countdown 10 min", "", 600),
            ("remind me in 5 min to call Sam", "call Sam", 5 * 60),
            ("Egg timer 5 min", "Egg timer", 5 * 60),
        ] {
            check(text, false, name, after(seconds));
        }
    }

    #[test]
    fn times_of_the_day_are_read() {
        let today = date(2026, 12, 8);
        let on = |days: i32, hour, minute| End::At((today + days.days()).at(hour, minute, 0, 0));
        for (text, name, end) in [
            ("meeting at 15:00", "meeting", on(0, 15, 0)),
            ("at 15:00", "", on(0, 15, 0)),
            ("until 15:00", "", on(0, 15, 0)),
            ("@15:00 call", "call", on(0, 15, 0)),
            ("at 1530", "", on(0, 15, 30)),
            ("at 15.30", "", on(0, 15, 30)),
            ("until 15h30", "", on(0, 15, 30)),
            ("um 15 Uhr", "", on(0, 15, 0)),
            ("Essen um 18.30 Uhr", "Essen", on(0, 18, 30)),
            ("15 Uhr", "", on(0, 15, 0)),
            // What is over today is tomorrow.
            ("at 14:00", "", on(1, 14, 0)),
            ("at 14:30", "", on(1, 14, 30)),
            ("at 08:15", "", on(1, 8, 15)),
            ("at 0:30", "", on(1, 0, 30)),
            // Halves of the day
            ("3pm", "", on(0, 15, 0)),
            ("3 pm", "", on(0, 15, 0)),
            ("3:15pm", "", on(0, 15, 15)),
            ("3.15 p.m.", "", on(0, 15, 15)),
            ("call Sam at 4 PM", "call Sam", on(0, 16, 0)),
            ("9am", "", on(1, 9, 0)),
            ("12am", "", on(1, 0, 0)),
            ("12 pm", "", on(1, 12, 0)),
            // An hour alone is the next one that it can be.
            ("meeting at 3", "meeting", on(0, 15, 0)),
            ("until 8", "", on(0, 20, 0)),
            ("at 2", "", on(1, 2, 0)),
            ("at 12", "", on(1, 12, 0)),
            ("meeting at 3 with Sam", "meeting with Sam", on(0, 15, 0)),
            ("5 o'clock", "", on(0, 17, 0)),
            ("at half past 3", "", on(0, 15, 30)),
            ("quarter to 4", "", on(0, 15, 45)),
            ("quarter past 3 pm", "", on(0, 15, 15)),
            ("lunch at noon", "lunch", on(1, 12, 0)),
            ("until midnight", "", on(1, 0, 0)),
            // On another day
            ("tomorrow at 9", "", on(1, 9, 0)),
            ("dentist at 17:00 tomorrow", "dentist", on(1, 17, 0)),
            ("tomorrow at 3", "", on(1, 15, 0)),
            ("tonight at 8", "", on(0, 20, 0)),
            ("today at 18:00", "", on(0, 18, 0)),
            ("on Friday at 10:00", "", on(3, 10, 0)),
            ("party fri 8 pm", "party", on(3, 20, 0)),
            ("Tuesday at 16:00", "", on(0, 16, 0)),
            ("Tuesday at 10:00", "", on(7, 10, 0)),
        ] {
            check(text, false, name, end);
        }
        // Where clocks go to twelve, nobody writes 15:15.
        for (text, twelve, end) in [
            ("at 3:15", true, on(0, 15, 15)),
            ("at 3:15", false, on(1, 3, 15)),
            ("at 12:00", true, on(1, 0, 0)),
            ("at 12:00", false, on(1, 12, 0)),
            ("at 15:15", true, on(0, 15, 15)),
        ] {
            check(text, twelve, "", end);
        }
    }

    #[test]
    fn a_time_is_as_far_away_as_clocks_say() {
        let mut here = here(false);
        let end = read("at 15:00", here).unwrap().end;
        assert_eq!(end.length(here.time), 30 * 60_000);
        here.time = date(2026, 12, 8).at(14, 59, 59, 500_000_000);
        assert_eq!(end.length(here.time), 500);
        here.time = date(2026, 12, 8).at(15, 0, 1, 0);
        assert_eq!(end.length(here.time), 0, "it was typed before");
        assert_eq!(after(5).length(here.time), 5000);
    }

    #[test]
    fn what_has_no_length_is_not_read() {
        for text in [
            "",
            "tea",
            "0",
            "0 min",
            "-5",
            "5x",
            "1:2:3:4",
            "nan",
            "inf h",
            "m",
            "min",
            "tea min",
            // Neither the end nor the start
            "room 5 cleaning",
            // No clock and no stopwatch shows these.
            "4:75",
            "4:3",
            "at 25:00",
            "at 15:60",
            "at 25",
            "at 3.5",
            "13 pm",
            "3-4 min",
        ] {
            assert_eq!(read(text, here(false)), Err("How long?"), "{text}");
        }
        for text in ["today at 9:00", "call Sam today at 14:30"] {
            assert_eq!(read(text, here(false)), Err("That is over"), "{text}");
        }
        for text in ["31 days", "800 h", "5 weeks"] {
            assert_eq!(read(text, here(false)), Err("30 days at most"), "{text}");
        }
    }

    #[test]
    fn some_places_need_a_length_with_a_unit() {
        for text in [
            "iphone 17",
            "25",
            "tea",
            "",
            "2 many cooks",
            "look at 3 things",
            "divide by 3",
            "15:00:00:00",
            "vitamin a",
        ] {
            assert_eq!(read_exact(text, here(false)), None, "{text}");
        }
        for (text, name, seconds) in [
            ("tea 4 min", "tea", 240),
            ("4:30", "", 270),
            ("timer 5", "", 300),
            ("half an hour", "", 1800),
            ("set timer 5 minutes", "", 300),
        ] {
            let read = read_exact(text, here(false)).map(|wanted| (wanted.name, wanted.end));
            assert_eq!(read, Some((name.into(), after(seconds))), "{text}");
        }
        for text in ["meeting at 15:00", "meeting at 3", "3pm meeting"] {
            let time = date(2026, 12, 8).at(15, 0, 0, 0);
            let wanted = read_exact(text, here(false)).unwrap();
            assert_eq!(
                (wanted.name.as_str(), wanted.end),
                ("meeting", End::At(time))
            );
        }
    }

    #[test]
    fn quick_countdowns_can_be_read() {
        let settings = settings::Timers::default();
        let read = |text: &String| read(text, here(false)).is_ok();
        assert!(settings.quick.iter().all(read));
    }

    /// Whatever people type, it must not break anything.
    #[test]
    fn nothing_that_is_typed_stops_it() {
        let parts = [
            "4", "30", "min", "h", "at", "15:00", "half", "a", "an", "and", "timer", "set", "for",
            "of", "3pm", "-", "@", "to", "remind", "me", "½", "1/2", "tomorrow", "friday", "tea",
            "é", "000", "quarter", "past", "1h", "(", "日本",
        ];
        for a in parts {
            for b in parts {
                for c in parts {
                    for text in [format!("{a} {b} {c}"), format!("{a}{b}{c}")] {
                        let _ = read(&text, here(false));
                        let _ = read_exact(&text, here(true));
                    }
                }
            }
        }
    }
}
