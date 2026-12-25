//! How times and weeks are written where the person lives.

use chrono::{Datelike, Days, NaiveDate, Weekday};
use std::process::Command;

pub(crate) struct Locale {
    /// Whether times are written like 3:05 PM.
    pub twelve_hours: bool,
    /// The day on which weeks begin.
    pub first_day: Weekday,
}

impl Locale {
    /// Asks the program that knows, which comes with the C library.
    pub fn read() -> Self {
        let output = Command::new("locale").args(["-k", "LC_TIME"]).output();
        let text = output.map(|output| output.stdout).unwrap_or_default();
        Self::parse(&String::from_utf8_lossy(&text))
    }

    fn parse(text: &str) -> Self {
        let value = |key: &str| {
            let line = |line: &str| Some(line.split_once('=')?.1.trim_matches('"').to_owned());
            let start = format!("{key}=");
            text.lines()
                .find(|other| other.starts_with(&start))
                .and_then(line)
        };
        let time = value("t_fmt").unwrap_or_default();
        // A date that begins a week, and the number of a day counted from it.
        let start =
            value("week-1stday").and_then(|day| NaiveDate::parse_from_str(&day, "%Y%m%d").ok());
        let number = value("first_weekday").and_then(|day| day.parse::<u64>().ok());
        let first = start.zip(number).and_then(|(start, number)| {
            let days = Days::new(number.checked_sub(1)?);
            Some(start.checked_add_days(days)?.weekday())
        });
        Self {
            twelve_hours: ["%r", "%I", "%l", "%p"]
                .iter()
                .any(|part| time.contains(part)),
            first_day: first.unwrap_or(Weekday::Mon),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_says_how_things_are_written() {
        let american = "week-ndays=7\nweek-1stday=19971130\nfirst_weekday=1\nt_fmt=\"%r\"\n";
        let american = Locale::parse(american);
        assert!(american.twelve_hours);
        assert_eq!(american.first_day, Weekday::Sun);
        let german = "week-1stday=19971130\nfirst_weekday=2\nt_fmt=\"%T\"\n";
        let german = Locale::parse(german);
        assert!(!german.twelve_hours);
        assert_eq!(german.first_day, Weekday::Mon);
        let egyptian =
            "t_fmt_ampm=\"\"\nt_fmt=\"%I:%M:%S %p\"\nweek-1stday=19971130\nfirst_weekday=7\n";
        let egyptian = Locale::parse(egyptian);
        assert!(egyptian.twelve_hours);
        assert_eq!(egyptian.first_day, Weekday::Sat);
        assert_eq!(Locale::parse("").first_day, Weekday::Mon);
    }
}
