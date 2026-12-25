//! Dates as people type them.

use crate::{
    calendar::month_name,
    counters::{Date, is_unit},
    numbers,
    when::{Here, weekday},
};
use jiff::{Span, civil};
use std::ops::Range;

const NO_DAY: &str = "There is no such day";
const WHICH_DAY: &str = "On which day?";

/// What stands before a date and belongs to it.
const BEFORE: [&str; 6] = ["on", "until", "till", "by", "at", "the"];

/// Finds a date among some words. Returns which of them belong to it. If somebody means a
/// date that cannot be, it says why.
pub fn find(words: &[&str], here: Here) -> Result<Option<(Range<usize>, Date)>, &'static str> {
    let plain = |word: &&str| word.trim_matches([',', ';', '(', ')']).to_lowercase();
    let words = Words {
        list: words.iter().map(plain).collect(),
        here,
    };
    for at in 0..words.list.len() {
        let Some((end, date)) = words.date(at) else {
            continue;
        };
        let mut start = at;
        // Fri, 14 Feb
        while start > 0
            && (BEFORE.contains(&words.at(start - 1)) || weekday(words.at(start - 1)).is_some())
        {
            start -= 1;
        }
        return Ok(Some((start..end, date?)));
    }
    Ok(None)
}

/// Where a date ends, and which one it is.
type Found = Option<(usize, Result<Date, &'static str>)>;

struct Words {
    /// All of them in small letters, and without commas.
    list: Vec<String>,
    here: Here,
}

impl Words {
    /// The word at some place, or an empty one behind the last.
    fn at(&self, at: usize) -> &str {
        self.list.get(at).map_or("", String::as_str)
    }

    fn today(&self) -> civil::Date {
        self.here.time.date()
    }

    /// Reads a date that starts at some word.
    fn date(&self, at: usize) -> Found {
        let distant = self.distant(at);
        let numeric = || Some((at + 1, self.numeric(at)?));
        let near = || self.near(at);
        distant
            .or_else(numeric)
            .or_else(|| self.with_month(at))
            .or_else(near)
    }

    /// Reads `in 30 days` and `2 weeks ago`.
    fn distant(&self, at: usize) -> Found {
        let is_ahead = self.at(at) == "in";
        let at = at + usize::from(is_ahead);
        let (used, count) = match self.at(at) {
            "a" | "an" => (1, 1.0),
            _ => {
                let words = self.list.get(at..)?;
                numbers::read_words(words, self.here.region.decimal)
                    .or_else(|| numbers::spoken(words))?
            }
        };
        let unit = at + used;
        let end = unit + 1 + usize::from(!is_ahead);
        if !is_ahead && self.at(unit + 1) != "ago" || count.fract() != 0.0 {
            return None;
        }
        let count = if is_ahead { count } else { -count } as i64;
        let span = match self.at(unit) {
            "day" | "days" => Span::new().try_days(count),
            "week" | "weeks" => Span::new().try_weeks(count),
            "month" | "months" => Span::new().try_months(count),
            "year" | "years" => Span::new().try_years(count),
            _ => return None,
        };
        let day = span.and_then(|span| self.today().checked_add(span));
        Some((end, day.map(Date::Once).map_err(|_| NO_DAY)))
    }

    /// Reads `2027-02-14`, `14.2.2027`, `14.2.27`, `14.2.`, `2/14/2027` and `2/14`.
    fn numeric(&self, at: usize) -> Option<Result<Date, &'static str>> {
        let word = self.at(at);
        let mark = word.chars().find(|c| !c.is_ascii_digit())?;
        let parts: Vec<&str> = word.split(mark).collect();
        let part = |text: &str| -> Option<i8> {
            text.parse()
                .ok()
                .filter(|_| (1..=2).contains(&text.len()) && is_plain(text))
        };
        let ([first, second], year) = match (parts.as_slice(), mark) {
            ([year, month, day], '-' | '/' | '.') if year.len() == 4 => {
                let date = whole(part(day)?, part(month)?, self.year(year)?);
                return Some(date);
            }
            ([first, second, ""], '.') => ([first, second], None),
            ([first, second, year], '-' | '/' | '.') if mark != '-' || year.len() == 4 => {
                ([first, second], Some(self.year(year)?))
            }
            // `3/10 pages` is something else.
            ([first, second], '/') if at + 1 == self.list.len() => ([first, second], None),
            _ => return None,
        };
        let (first, second) = (part(first)?, part(second)?);
        let (mut day, mut month) = match mark {
            '.' => (first, second),
            _ if self.here.region.month_first => (second, first),
            _ => (first, second),
        };
        if month > 12 && day <= 12 && mark != '.' {
            // There is only one way to read it.
            (day, month) = (month, day);
        }
        let date = match year {
            Some(year) => whole(day, month, year),
            None => yearly(day, month),
        };
        // `24.25.26` is no date at all.
        let is_certain = parts.last().is_some_and(|year| year.len() == 4);
        Some(date).filter(|date| date.is_ok() || is_certain || (day <= 31 && month <= 12))
    }

    /// Reads `14 Feb`, `14th of February 2027` and `Feb 14, 2027`.
    fn with_month(&self, at: usize) -> Found {
        let second = at + 1 + usize::from(self.at(at + 1) == "of");
        let (end, day, name) = match (ordinal(self.at(at)), ordinal(self.at(at + 1))) {
            (Some(day), _) => (second + 1, day, self.at(second)),
            (None, Some(day)) => (at + 2, day, self.at(at)),
            (None, None) => {
                let year = self.at(at + 1);
                let is_year = year.len() == 4 && self.year(year).is_some();
                let is_last = at + 2 == self.list.len();
                let is_date = month(self.at(at)).is_some() && is_year && is_last;
                return is_date.then_some((at + 2, Err(WHICH_DAY)));
            }
        };
        let month = month(name)?;
        // One can march 30 km, and may do something 40 times.
        let is_word = ["march", "may"].contains(&name);
        if is_word && (day > 31 || is_unit(self.at(end))) {
            return None;
        }
        let year = self.at(end).trim_start_matches(['\'', '’']);
        let is_last = end + 1 == self.list.len();
        let year = self
            .year(year)
            .filter(|_| year.len() == 4 || is_last && year.len() == 2);
        Some(match year {
            Some(year) => (end + 1, whole(day, month, year)),
            None => (end, yearly(day, month)),
        })
    }

    /// Reads `tomorrow` and `next Friday`.
    fn near(&self, at: usize) -> Found {
        let is_led = ["next", "on", "this"].contains(&self.at(at));
        let day = at + usize::from(is_led);
        let is_last = day + 1 == self.list.len();
        let has_number = || {
            let mut words = self.list.iter();
            words.any(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        };
        let days = match self.at(day) {
            // `8 glasses today` is no date.
            "today" if is_last && !has_number() => 0,
            "tomorrow" if is_last || day == 0 => 1,
            "yesterday" if is_last || day == 0 => -1,
            "week" | "month" | "year" if is_last && self.at(at) == "next" => {
                return Some((day + 1, Err(WHICH_DAY)));
            }
            name if is_last => {
                // Sun and sat are also other words.
                let next = weekday(name).filter(|_| is_led || name.ends_with("day"))?;
                let next = self.today().nth_weekday(1, next);
                return Some((day + 1, next.map(Date::Once).map_err(|_| NO_DAY)));
            }
            _ => return None,
        };
        let date = self.today().checked_add(Span::new().days(days));
        Some((day + 1, date.map(Date::Once).map_err(|_| NO_DAY)))
    }

    /// The year that is meant. With two digits, it is the closest one that ends with them.
    fn year(&self, word: &str) -> Option<i16> {
        let year: i16 = word.parse().ok().filter(|_| is_plain(word))?;
        let this = self.today().year();
        match word.len() {
            4 => Some(year),
            2 => (this - 49..=this + 50).find(|near| near % 100 == year),
            _ => None,
        }
    }
}

fn whole(day: i8, month: i8, year: i16) -> Result<Date, &'static str> {
    let date = civil::Date::new(year, month, day);
    date.map(Date::Once).map_err(|_| NO_DAY)
}

fn yearly(day: i8, month: i8) -> Result<Date, &'static str> {
    // Any day is fine that is there in some year.
    whole(day, month, 2028).map(|_| Date::Yearly(month, day))
}

fn is_plain(word: &str) -> bool {
    word.chars().all(|digit| digit.is_ascii_digit())
}

/// A day of a month, such as `14`, `14.` or `14th`. It may be more than any month has.
fn ordinal(word: &str) -> Option<i8> {
    let end = word.find(|c: char| !c.is_ascii_digit());
    let (digits, rest) = word.split_at(end.unwrap_or(word.len()));
    let is_day = ["", ".", "st", "nd", "rd", "th"].contains(&rest);
    digits.parse().ok().filter(|day| is_day && *day < 100)
}

/// The number of a month, by its name or the beginning of it.
fn month(word: &str) -> Option<i8> {
    /// What the months are called elsewhere.
    const OTHERS: [&[&str]; 12] = [
        &[
            "januar", "janvier", "enero", "gennaio", "januari", "janeiro",
        ],
        &[
            "februar",
            "février",
            "febrero",
            "febbraio",
            "februari",
            "fevereiro",
        ],
        &["märz", "mär", "mars", "marzo", "maart", "março"],
        &["avril", "abril", "aprile"],
        &["mai", "mayo", "maggio", "mei", "maio"],
        &["juni", "juin", "junio", "giugno", "junho"],
        &["juli", "juillet", "julio", "luglio", "julho"],
        &["août", "agosto", "augustus"],
        &["septembre", "septiembre", "settembre", "setembro"],
        &["oktober", "okt", "octobre", "octubre", "ottobre", "outubro"],
        &["novembre", "noviembre", "novembro"],
        &[
            "dezember",
            "dez",
            "décembre",
            "diciembre",
            "dicembre",
            "dezembro",
        ],
    ];
    let word = word.trim_end_matches('.');
    let is_it = |number: &i8| {
        let is_english = month_name(*number).to_lowercase().starts_with(word);
        is_english || OTHERS[*number as usize - 1].contains(&word)
    };
    (1..=12).find(is_it).filter(|_| word.len() >= 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::Region;
    use jiff::civil::date as day;

    fn read(text: &str, month_first: bool) -> Result<Option<(String, Date)>, &'static str> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let here = Here {
            // A Friday
            time: day(2026, 12, 25).at(12, 0, 0, 0),
            twelve_hours: false,
            region: Region::new(month_first, ".", ","),
        };
        let found = find(&words, here)?;
        Ok(found.map(|(range, date)| {
            let rest = [&words[..range.start], &words[range.end..]].concat();
            (rest.join(" "), date)
        }))
    }

    fn check(text: &str, month_first: bool, date: Date) {
        let trip = Ok(Some((String::from("Trip"), date)));
        assert_eq!(read(text, month_first), trip, "{text}");
    }

    #[test]
    fn dates_with_a_year_are_read() {
        for text in [
            "Trip 14 Feb 2027",
            "Trip 14 Feb 27",
            "Trip 14 Feb '27",
            "Trip on February 14, 2027",
            "Trip on the 14th of February 2027",
            "Trip Sunday, 14 February 2027",
            "Trip 14. Februar 2027",
            "Trip 14 février 2027",
            "Trip 2027-02-14",
            "Trip 2027/02/14",
            "Trip 14-02-2027",
            "14.2.2027 Trip",
            "Trip 14.2.27",
            "Trip 14.02.2027",
            // There is no month 14.
            "Trip 14/02/2027",
            "Trip 02/14/2027",
            "Trip 2/14/27",
        ] {
            for month_first in [false, true] {
                check(text, month_first, Date::Once(day(2027, 2, 14)));
            }
        }
    }

    #[test]
    fn slashes_have_the_order_of_the_region() {
        check("Trip 3/5/2027", false, Date::Once(day(2027, 5, 3)));
        check("Trip 3/5/2027", true, Date::Once(day(2027, 3, 5)));
        check("Trip 3/5/27", true, Date::Once(day(2027, 3, 5)));
        check("Trip 3/5", false, Date::Yearly(5, 3));
        check("Trip 3/5", true, Date::Yearly(3, 5));
        check("Trip 3.5.2027", true, Date::Once(day(2027, 5, 3)));
    }

    #[test]
    fn dates_without_a_year_come_every_year() {
        for text in ["Trip 14 feb", "Trip 14.2.", "Trip Feb 14th", "Trip 2/14"] {
            check(text, false, Date::Yearly(2, 14));
        }
        check("Trip 29 Feb", false, Date::Yearly(2, 29));
        check("Trip 3 Mai", false, Date::Yearly(5, 3));
    }

    #[test]
    fn days_can_be_told_from_today() {
        for (text, month, day_of_it) in [
            ("Trip today", 12, 25),
            ("Trip tomorrow", 12, 26),
            ("Tomorrow Trip", 12, 26),
            ("Trip yesterday", 12, 24),
            ("Trip in 3 days", 12, 28),
            ("Trip in a week", 1, 1),
            ("Trip in two weeks", 1, 8),
            ("Trip in 1 month", 1, 25),
            ("Trip 5 days ago", 12, 20),
            ("Trip monday", 12, 28),
            ("Trip next friday", 1, 1),
            ("Trip on Sat", 12, 26),
        ] {
            let year = if month == 1 { 2027 } else { 2026 };
            check(text, false, Date::Once(day(year, month, day_of_it)));
        }
        check("Trip a year ago", false, Date::Once(day(2025, 12, 25)));
    }

    #[test]
    fn days_that_are_nowhere_are_not_taken_for_others() {
        for text in [
            "Bad 31 Feb",
            "Bad Feb 30",
            "Bad 45 Dec",
            "Bad 31/02/2027",
            "Bad 29 Feb 2027",
            "Bad 2027-02-30",
            "Bad 45/13/2027",
            "Bad 31.4.",
        ] {
            assert_eq!(read(text, false), Err(NO_DAY), "{text}");
        }
        for text in ["Trip Feb 2027", "Trip next week"] {
            assert_eq!(read(text, false), Err(WHICH_DAY), "{text}");
        }
    }

    #[test]
    fn other_things_are_no_dates() {
        for text in [
            "",
            "Trip",
            "Marathon 14",
            "Level 3.5",
            "Version 1.2.3",
            "24.25.26",
            "In 3 rooms",
            "Read 3/10 pages",
            "March 40 times",
            "March 30 km",
            "8 glasses today",
            "Sit in the sun",
            "Friday beers",
            "Holiday",
            "Weeks",
            "in 1.5 days",
        ] {
            assert_eq!(read(text, false), Ok(None), "{text}");
        }
    }
}
