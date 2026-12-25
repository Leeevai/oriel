//! What happens on which day.

mod ics;
mod links;
mod rule;

pub use ics::{Offset, read};
pub use links::link;

use crate::region::Region;
use jiff::{
    ToSpan,
    civil::{Date, DateTime, Weekday},
};
use std::ops::Range;

/// How many weeks a month is shown with. That is always enough for all of its days.
pub const SHOWN_WEEKS: usize = 6;

/// Whether the calendar that comes with the system can be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// There is none.
    #[default]
    Missing,
    /// The person was not asked yet.
    Unasked,
    /// The system asks them right now.
    Asked,
    Denied,
    Granted,
}

/// Something that happens at some time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub title: String,
    /// When it begins, on the clock here.
    pub start: DateTime,
    /// When it ends. A whole day ends at midnight, when the next begins.
    pub end: DateTime,
    pub all_day: bool,
    /// Where it is. It may be empty.
    pub place: String,
    /// The call that it takes place in, or where more about it is. It may be empty.
    pub link: String,
    /// The colour of its calendar, if it has one.
    pub color: Option<[u8; 3]>,
}

impl Event {
    /// Whether some of it is on that day.
    pub fn is_on(&self, day: Date) -> bool {
        let start = day.at(0, 0, 0, 0);
        let is_after = self.end > start || self.start >= start;
        is_after && self.start.date() <= day
    }

    /// Whether the link leads to a call.
    pub fn is_call(&self) -> bool {
        links::call(&self.link).is_some()
    }

    pub fn is_over(&self, now: DateTime) -> bool {
        self.end <= now && self.start < now
    }

    /// What comes first on a day: whole days, and then what begins first.
    fn order(&self) -> impl Ord + use<'_> {
        (!self.all_day, self.start, self.end, self.title.as_str())
    }
}

/// Everything that is known to happen. It comes from one or more calendars.
#[derive(Debug, Default)]
pub struct Agenda {
    parts: Vec<(String, Vec<Event>)>,
}

impl Agenda {
    /// Takes in what one calendar says now, in place of what it said before.
    pub fn set(&mut self, calendar: &str, events: Vec<Event>) {
        self.remove(calendar);
        self.parts.push((calendar.to_owned(), events));
    }

    pub fn remove(&mut self, calendar: &str) {
        self.parts.retain(|(name, _)| name != calendar);
    }

    /// Forgets all calendars but these.
    pub fn keep(&mut self, is_kept: impl Fn(&str) -> bool) {
        self.parts.retain(|(name, _)| is_kept(name));
    }

    /// Whether some calendar was read, even if there is nothing in it.
    pub fn is_known(&self) -> bool {
        !self.parts.is_empty()
    }

    fn events(&self) -> impl Iterator<Item = &Event> {
        self.parts.iter().flat_map(|(_, events)| events)
    }

    /// What happens on each day of a range. Days on which nothing does are left out.
    pub fn days(&self, range: Range<Date>) -> Vec<(Date, Vec<&Event>)> {
        let from = range.start.at(0, 0, 0, 0);
        let near = self.events().filter(|event| {
            let is_after = event.end > from || event.start >= from;
            is_after && event.start.date() < range.end
        });
        let mut near: Vec<&Event> = near.collect();
        near.sort_by(|a, b| a.order().cmp(&b.order()));
        // The same can be in the calendars of two people.
        near.dedup_by(|a, b| a.order() == b.order());
        let days = range.start.series(1.day());
        let days = days.take_while(|day| *day < range.end).map(|day| {
            let events = near.iter().filter(|event| event.is_on(day));
            (day, events.copied().collect::<Vec<_>>())
        });
        days.filter(|(_, events)| !events.is_empty()).collect()
    }

    /// The first things that begin after a time, all at the same moment. Whole
    /// days do not count.
    pub fn next(&self, after: DateTime) -> Vec<&Event> {
        let is_next = |event: &&Event| !event.all_day && event.start > after;
        let Some(start) = self.events().filter(is_next).map(|event| event.start).min() else {
            return Vec::new();
        };
        let next = self.events().filter(is_next);
        let mut next: Vec<_> = next.filter(|event| event.start == start).collect();
        next.sort_by(|a, b| a.order().cmp(&b.order()));
        next.dedup_by(|a, b| a.order() == b.order());
        next
    }
}

/// The first day that is shown for the month that `day` is in. It is in the last
/// month, unless this one begins with a week.
pub fn first_shown(day: Date, week_start: Weekday) -> Date {
    first_of_week(day.first_of_month(), week_start)
}

/// The first day of the week that `day` is in.
fn first_of_week(day: Date, week_start: Weekday) -> Date {
    day.saturating_sub(day.weekday().since(week_start).days())
}

/// The time that is read from calendars: a while back, and more than a year ahead.
pub fn known_range(today: Date) -> Range<Date> {
    today.saturating_sub(100.days())..today.saturating_add(400.days())
}

/// The name of a month, from 1 to 12.
pub fn month_name(month: i8) -> &'static str {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    NAMES[(month as usize).clamp(1, 12) - 1]
}

pub fn day_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

/// A day, as people call it: `Today`, `Friday` if it is near, or `4 January`.
pub fn call_day(day: Date, today: Date, region: Region) -> String {
    match (day - today).get_days() {
        -1 => "Yesterday".into(),
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        2..7 => day_name(day.weekday()).into(),
        _ => short_date(day, today, region),
    }
}

/// A date such as `4 January`, with the year if it is another one.
pub fn short_date(day: Date, today: Date, region: Region) -> String {
    let (number, month) = (day.day(), month_name(day.month()));
    if day.year() == today.year() {
        region.day(number, month)
    } else {
        region.date(number, month, day.year())
    }
}

/// The number of a week in its year, as people count them where weeks begin on that day.
pub fn week_number(first: Date) -> i16 {
    let decides = if first.weekday() == Weekday::Monday {
        // As in ISO 8601, most of the first week is in the new year.
        first.saturating_add(3.days())
    } else {
        // The first of January is in the first week, even if it is the last day of it.
        first.saturating_add(6.days())
    };
    (decides.day_of_year() - 1) / 7 + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date as day;

    fn event(title: &str, start: DateTime, minutes: i64) -> Event {
        Event {
            title: title.into(),
            start,
            end: start + minutes.minutes(),
            all_day: false,
            place: String::new(),
            link: String::new(),
            color: None,
        }
    }

    fn at(date: Date, hour: i8) -> DateTime {
        date.at(hour, 0, 0, 0)
    }

    fn titles<'a>(events: &[&'a Event]) -> Vec<&'a str> {
        events.iter().map(|event| event.title.as_str()).collect()
    }

    #[test]
    fn days_have_everything_that_is_on_them() {
        let (first, last) = (day(2026, 12, 24), day(2026, 12, 27));
        let mut agenda = Agenda::default();
        assert!(!agenda.is_known());
        let holiday = Event {
            all_day: true,
            ..event("Holiday", at(first, 0), 2 * 24 * 60)
        };
        let party = event("Party", at(first, 22), 5 * 60);
        agenda.set(
            "a",
            vec![event("Late", at(first, 9), 30), party.clone(), holiday],
        );
        agenda.set("b", vec![event("Early", at(first, 8), 30), party]);
        let days = agenda.days(first..last);
        assert_eq!(days.len(), 2, "nothing is left after the holiday");
        assert_eq!(titles(&days[0].1), ["Holiday", "Early", "Late", "Party"]);
        assert_eq!(titles(&days[1].1), ["Holiday", "Party"]);
        agenda.set("b", Vec::new());
        assert_eq!(
            titles(&agenda.days(first..last)[0].1),
            ["Holiday", "Late", "Party"]
        );
        agenda.keep(|name| name == "b");
        assert!(agenda.is_known() && agenda.days(first..last).is_empty());
    }

    #[test]
    fn what_takes_no_time_is_on_its_day_only() {
        let date = day(2026, 12, 24);
        let midnight = event("Midnight", at(date, 0), 0);
        assert!(midnight.is_on(date));
        assert!(!midnight.is_on(date.yesterday().unwrap()));
        let evening = event("Evening", at(date, 20), 4 * 60);
        assert!(
            !evening.is_on(date.tomorrow().unwrap()),
            "it ends at midnight"
        );
        assert!(evening.is_over(at(date.tomorrow().unwrap(), 0)));
        assert!(!midnight.is_over(midnight.start));
    }

    #[test]
    fn the_next_ones_begin_together() {
        let date = day(2026, 12, 24);
        let mut agenda = Agenda::default();
        assert!(agenda.next(at(date, 0)).is_empty());
        let whole = Event {
            all_day: true,
            ..event("Whole day", at(day(2026, 12, 25), 0), 24 * 60)
        };
        let events = [("B", 10), ("Later", 12), ("A", 10), ("Now", 9)];
        let events = events.map(|(title, hour)| event(title, at(date, hour), 60));
        agenda.set("a", events.into_iter().chain([whole]).collect());
        assert_eq!(titles(&agenda.next(at(date, 9))), ["A", "B"]);
        assert_eq!(titles(&agenda.next(at(date, 10))), ["Later"]);
        assert!(agenda.next(at(date, 12)).is_empty());
    }

    #[test]
    fn months_begin_with_a_whole_week() {
        let date = day(2026, 12, 25);
        assert_eq!(first_shown(date, Weekday::Monday), day(2026, 11, 30));
        assert_eq!(first_shown(date, Weekday::Sunday), day(2026, 11, 29));
        assert_eq!(
            first_shown(day(2027, 2, 3), Weekday::Monday),
            day(2027, 2, 1)
        );
    }

    #[test]
    fn days_are_called_what_people_call_them() {
        let today = day(2026, 12, 25);
        let call = |date| call_day(date, today, Region::default());
        assert_eq!(call(today), "Today");
        assert_eq!(call(day(2026, 12, 26)), "Tomorrow");
        assert_eq!(call(day(2026, 12, 24)), "Yesterday");
        assert_eq!(call(day(2026, 12, 31)), "Thursday");
        assert_eq!(call(day(2027, 1, 1)), "1 January 2027");
        assert_eq!(call(day(2026, 12, 4)), "4 December");
        let american = Region::new(true, ".", ",");
        let call = |date| call_day(date, today, american);
        assert_eq!(call(day(2027, 1, 1)), "January 1, 2027");
        assert_eq!(call(day(2026, 12, 4)), "December 4");
    }

    #[test]
    fn weeks_belong_to_the_year_that_most_of_them_is_in() {
        assert_eq!(week_number(day(2026, 12, 28)), 53);
        assert_eq!(week_number(day(2027, 1, 4)), 1);
        assert_eq!(week_number(day(2025, 12, 29)), 1);
        assert_eq!(week_number(day(2026, 12, 21)), 52);
    }

    #[test]
    fn weeks_that_begin_on_sunday_or_saturday_are_counted_as_other_calendars_do() {
        // From Sunday on, as in America.
        assert_eq!(week_number(day(2025, 12, 28)), 1);
        assert_eq!(week_number(day(2026, 1, 4)), 2);
        assert_eq!(week_number(day(2026, 11, 29)), 49);
        assert_eq!(week_number(day(2026, 12, 20)), 52);
        assert_eq!(week_number(day(2026, 12, 27)), 1);
        // From Saturday on, as in Egypt.
        assert_eq!(week_number(day(2026, 11, 28)), 49);
        assert_eq!(week_number(day(2026, 12, 26)), 1);
        assert_eq!(week_number(day(2027, 1, 2)), 2);
    }
}
