//! Days that come again and again, the way calendar files write them down.

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use std::iter;

/// How many days, weeks, months or years a rule is followed at most.
const MOST: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

/// When something happens again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rule {
    every: Every,
    /// How many of them pass from one time to the next.
    interval: u32,
    count: Option<usize>,
    /// When it happens for the last time, as it was written.
    pub until: Option<String>,
    /// Days of the week, and which of them in the month or year. 0 is all of them,
    /// and numbers below that count from the end.
    days: Vec<(i32, Weekday)>,
    month_days: Vec<i32>,
    months: Vec<u32>,
    /// Which of the days that are left over count.
    positions: Vec<i32>,
    week_start: Weekday,
}

impl Rule {
    /// Reads a rule such as `FREQ=WEEKLY;BYDAY=MO,WE`. There is none for the few
    /// that go by hours or numbers of weeks.
    pub fn parse(text: &str) -> Option<Self> {
        let mut rule = Self {
            every: Every::Day,
            interval: 1,
            count: None,
            until: None,
            days: Vec::new(),
            month_days: Vec::new(),
            months: Vec::new(),
            positions: Vec::new(),
            week_start: Weekday::Mon,
        };
        let mut every = None;
        for part in text.split(';') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            match name.trim() {
                "FREQ" => {
                    every = Some(match value {
                        "DAILY" => Every::Day,
                        "WEEKLY" => Every::Week,
                        "MONTHLY" => Every::Month,
                        "YEARLY" => Every::Year,
                        _ => return None,
                    });
                }
                "INTERVAL" => rule.interval = value.parse().ok().filter(|count| *count > 0)?,
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "UNTIL" => rule.until = Some(value.to_owned()),
                "BYDAY" => rule.days = list(value, day)?,
                "BYMONTHDAY" => rule.month_days = list(value, |day| day.parse().ok())?,
                "BYMONTH" => rule.months = list(value, |month| month.parse().ok())?,
                "BYSETPOS" => rule.positions = list(value, |place| place.parse().ok())?,
                "WKST" => rule.week_start = day(value)?.1,
                "BYWEEKNO" | "BYYEARDAY" => return None,
                _ => {}
            }
        }
        rule.every = every?;
        Some(rule)
    }

    /// The days on which it happens. The first is `start`, whatever the rule says.
    pub fn dates(&self, start: NaiveDate) -> impl Iterator<Item = NaiveDate> + '_ {
        let again = (0..MOST)
            .map_while(move |step| self.period(start, step))
            .flatten()
            .filter(move |date| *date > start);
        iter::once(start)
            .chain(again)
            .take(self.count.unwrap_or(usize::MAX))
    }

    /// The days in one day, week, month or year, `step` of them after the first.
    fn period(&self, start: NaiveDate, step: u32) -> Option<Vec<NaiveDate>> {
        let step = step.checked_mul(self.interval)?;
        let mut dates = match self.every {
            Every::Day => {
                let date = start.checked_add_days(Days::new(step.into()))?;
                let by_day = self.days.iter().any(|(_, day)| *day == date.weekday());
                let fits = self.days.is_empty() || by_day;
                let number = date.day() as i32;
                let fits =
                    fits && (self.month_days.is_empty() || self.month_days.contains(&number));
                iter::once(date).filter(|_| fits).collect()
            }
            Every::Week => {
                let first = start.week(self.week_start).first_day();
                let first = first.checked_add_days(Days::new(u64::from(step) * 7))?;
                let wanted = |date: &NaiveDate| match self.days.as_slice() {
                    [] => date.weekday() == start.weekday(),
                    days => days.iter().any(|(_, day)| *day == date.weekday()),
                };
                first.iter_days().take(7).filter(wanted).collect()
            }
            Every::Month => {
                let first = start.with_day(1)?;
                let first = first.checked_add_months(Months::new(step))?;
                self.pick(&month(first), start.day())
            }
            Every::Year => {
                let year = start.year().checked_add(i32::try_from(step).ok()?)?;
                self.in_year(year, start)?
            }
        };
        if !self.months.is_empty() {
            dates.retain(|date| self.months.contains(&date.month()));
        }
        dates.sort_unstable();
        if !self.positions.is_empty() {
            let count = dates.len() as i32;
            let mut place = 0;
            dates.retain(|_| {
                place += 1;
                let from_end = place - count - 1;
                self.positions.contains(&place) || self.positions.contains(&from_end)
            });
        }
        Some(dates)
    }

    /// The days in one year, for a rule that goes by years.
    pub fn in_year(&self, year: i32, start: NaiveDate) -> Option<Vec<NaiveDate>> {
        let first = NaiveDate::from_ymd_opt(year, 1, 1)?;
        if self.months.is_empty() && self.month_days.is_empty() && !self.days.is_empty() {
            // The days of the week are counted in the whole year.
            let days: Vec<_> = first
                .iter_days()
                .take_while(|date| date.year() == year)
                .collect();
            return Some(self.pick(&days, start.day()));
        }
        let own = [start.month()];
        let all: Vec<u32> = (1..=12).collect();
        let months = match (self.months.as_slice(), self.month_days.is_empty()) {
            ([], true) => &own[..],
            ([], false) => &all,
            (months, _) => months,
        };
        let months = months.iter().filter_map(|number| first.with_month(*number));
        Some(
            months
                .flat_map(|first| self.pick(&month(first), start.day()))
                .collect(),
        )
    }

    /// Which of the days that follow each other are meant. `own` is the day of the
    /// month on which it began, for rules that say no more.
    fn pick(&self, days: &[NaiveDate], own: u32) -> Vec<NaiveDate> {
        let count = days.len() as i32;
        let wanted = |(index, date): &(usize, &NaiveDate)| {
            let (after, before) = (*index as i32, count - 1 - *index as i32);
            let by_number = |day: &i32| *day == after + 1 || *day == -before - 1;
            let by_day = |(which, day): &(i32, Weekday)| {
                let counts = [0, after / 7 + 1, -(before / 7) - 1];
                *day == date.weekday() && counts.contains(which)
            };
            match (self.month_days.as_slice(), self.days.as_slice()) {
                ([], []) => date.day() == own,
                (numbers, []) => numbers.iter().any(by_number),
                ([], days) => days.iter().any(by_day),
                (numbers, days) => numbers.iter().any(by_number) && days.iter().any(by_day),
            }
        };
        let picked = days.iter().enumerate().filter(wanted);
        picked.map(|(_, date)| *date).collect()
    }
}

/// The days of the month that begins with `first`.
fn month(first: NaiveDate) -> Vec<NaiveDate> {
    let days = first.iter_days();
    days.take_while(|date| date.month() == first.month())
        .collect()
}

fn list<T>(text: &str, read: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    text.split(',').map(|item| read(item.trim())).collect()
}

/// Reads a day such as `MO`, `2TU` or `-1FR`.
fn day(text: &str) -> Option<(i32, Weekday)> {
    let (which, name) = text.split_at_checked(text.len().checked_sub(2)?)?;
    let day = match name {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    };
    let which = if which.is_empty() {
        0
    } else {
        which.parse().ok()?
    };
    Some((which, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first days of a rule that begins on `start`, as month and day.
    fn first(count: usize, rule: &str, start: (i32, u32, u32)) -> Vec<String> {
        let start = NaiveDate::from_ymd_opt(start.0, start.1, start.2).unwrap();
        let rule = Rule::parse(rule).unwrap();
        let dates = rule.dates(start).take(count);
        dates.map(|date| date.to_string()[2..].to_owned()).collect()
    }

    #[test]
    fn days_and_weeks() {
        assert_eq!(
            first(9, "FREQ=DAILY;INTERVAL=10;COUNT=3", (2026, 12, 25)),
            ["26-12-25", "27-01-04", "27-01-14"]
        );
        assert_eq!(
            first(5, "FREQ=WEEKLY;BYDAY=MO,WE;INTERVAL=2", (2026, 12, 23)),
            ["26-12-23", "27-01-04", "27-01-06", "27-01-18", "27-01-20"]
        );
        assert_eq!(
            first(3, "FREQ=WEEKLY", (2026, 12, 25)),
            ["26-12-25", "27-01-01", "27-01-08"]
        );
        assert_eq!(
            first(4, "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", (2026, 12, 25)),
            ["26-12-25", "26-12-28", "26-12-29", "26-12-30"]
        );
    }

    #[test]
    fn the_start_of_the_week_counts_with_every_other_week() {
        let rule = "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=";
        assert_eq!(
            first(4, &format!("{rule}MO"), (1997, 8, 5)),
            ["97-08-05", "97-08-10", "97-08-19", "97-08-24"]
        );
        assert_eq!(
            first(4, &format!("{rule}SU"), (1997, 8, 5)),
            ["97-08-05", "97-08-17", "97-08-19", "97-08-31"]
        );
    }

    #[test]
    fn months() {
        assert_eq!(
            first(3, "FREQ=MONTHLY", (2026, 1, 31)),
            ["26-01-31", "26-03-31", "26-05-31"],
            "months without that day are left out"
        );
        assert_eq!(
            first(3, "FREQ=MONTHLY;BYDAY=2TU", (2026, 12, 8)),
            ["26-12-08", "27-01-12", "27-02-09"]
        );
        assert_eq!(
            first(3, "FREQ=MONTHLY;BYDAY=-1FR", (2026, 12, 25)),
            ["26-12-25", "27-01-29", "27-02-26"]
        );
        assert_eq!(
            first(3, "FREQ=MONTHLY;BYMONTHDAY=-1", (2026, 12, 31)),
            ["26-12-31", "27-01-31", "27-02-28"]
        );
        let last_working_day = "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1";
        assert_eq!(
            first(3, last_working_day, (2026, 12, 31)),
            ["26-12-31", "27-01-29", "27-02-26"]
        );
        assert_eq!(
            first(2, "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", (2026, 11, 13)),
            ["26-11-13", "27-08-13"]
        );
    }

    #[test]
    fn years() {
        assert_eq!(
            first(2, "FREQ=YEARLY", (2024, 2, 29)),
            ["24-02-29", "28-02-29"]
        );
        assert_eq!(
            first(3, "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU", (2026, 3, 8)),
            ["26-03-08", "27-03-14", "28-03-12"]
        );
        assert_eq!(
            first(3, "FREQ=YEARLY;BYDAY=20MO", (1997, 5, 19)),
            ["97-05-19", "98-05-18", "99-05-17"]
        );
        assert_eq!(
            first(3, "FREQ=YEARLY;BYMONTH=6,12", (2026, 6, 1)),
            ["26-06-01", "26-12-01", "27-06-01"]
        );
    }

    #[test]
    fn rules_that_are_not_understood() {
        for text in [
            "",
            "FREQ=HOURLY",
            "INTERVAL=2",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=WEEKLY;BYDAY=XX",
            "FREQ=YEARLY;BYWEEKNO=20",
        ] {
            assert_eq!(Rule::parse(text), None, "{text}");
        }
        assert!(Rule::parse("FREQ=DAILY;X-NEW=1;").is_some());
    }

    #[test]
    fn endless_rules_end_somewhere() {
        let never = Rule::parse("FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30").unwrap();
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(never.dates(start).count(), 1);
    }
}
