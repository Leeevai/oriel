//! How dates, times, weeks and numbers are written where the person lives.

use jiff::civil::{Date, Weekday};
use oriel_core::region::Region;
use std::process::Command;

pub(crate) struct Locale {
    /// Whether times are written like 3:05 PM.
    pub twelve_hours: bool,
    /// How dates and numbers are written.
    pub region: Region,
    /// The day on which weeks begin.
    pub first_day: Weekday,
}

impl Locale {
    /// Asks the program that knows, which comes with the C library.
    pub fn read() -> Self {
        let words = ["-k", "LC_TIME", "LC_NUMERIC"];
        let output = Command::new("locale").args(words).output();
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
        let start = value("week-1stday").and_then(|day| Date::strptime("%Y%m%d", &day).ok());
        let number = value("first_weekday").and_then(|day| day.parse::<u8>().ok());
        let first = start.zip(number).and_then(|(start, number)| {
            let after = number.checked_sub(1)?;
            Some(start.weekday() + i32::from(after))
        });
        let word = |key| value(key).unwrap_or_default();
        Self {
            twelve_hours: ["%r", "%I", "%l", "%p"]
                .iter()
                .any(|part| time.contains(part)),
            region: Region::new(
                has_month_first(&word("d_fmt"), &word("d_t_fmt")),
                &word("decimal_point"),
                &word("thousands_sep"),
            ),
            first_day: first.unwrap_or(Weekday::Monday),
        }
    }
}

/// Whether the month comes before the day, by the patterns for a date with digits and for one
/// with words.
fn has_month_first(short: &str, long: &str) -> bool {
    let is_first = |pattern: &str| {
        let mut codes = pattern.split('%').skip(1).filter_map(|part| {
            let part = part.trim_start_matches(['-', '_', '0', '^', '#', 'E', 'O']);
            part.chars().next()
        });
        let order = codes.find_map(|code| match code {
            'b' | 'B' | 'h' | 'm' | 'D' => Some(true),
            'd' | 'e' => Some(false),
            _ => None,
        });
        order.unwrap_or_default()
    };
    let has = |pattern: &str, codes: &[&str]| codes.iter().any(|code| pattern.contains(code));
    // Where dates with digits begin with the year, others need not have that order.
    if short.starts_with("%Y") && has(long, &["%b", "%B", "%h"]) {
        is_first(long)
    } else {
        is_first(short) && !short.starts_with("%Y-")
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
        assert_eq!(american.first_day, Weekday::Sunday);
        let german = "week-1stday=19971130\nfirst_weekday=2\nt_fmt=\"%T\"\n";
        let german = Locale::parse(german);
        assert!(!german.twelve_hours);
        assert_eq!(german.first_day, Weekday::Monday);
        let egyptian =
            "t_fmt_ampm=\"\"\nt_fmt=\"%I:%M:%S %p\"\nweek-1stday=19971130\nfirst_weekday=7\n";
        let egyptian = Locale::parse(egyptian);
        assert!(egyptian.twelve_hours);
        assert_eq!(egyptian.first_day, Weekday::Saturday);
        assert_eq!(Locale::parse("").first_day, Weekday::Monday);
    }

    #[test]
    fn a_locale_has_an_order_for_dates_and_signs_for_numbers() {
        let american = "d_fmt=\"%m/%d/%Y\"\ndecimal_point=\".\"\nthousands_sep=\",\"\n";
        assert_eq!(Locale::parse(american).region, Region::new(true, ".", ","));
        let german = "d_fmt=\"%d.%m.%Y\"\ndecimal_point=\",\"\nthousands_sep=\".\"\n";
        assert_eq!(Locale::parse(german).region, Region::new(false, ",", "."));
        assert_eq!(Locale::parse("").region, Region::default());
        for (short, long, month_first) in [
            ("%D", "", true),
            ("%-d/%-m/%y", "%a %d %b %Y", false),
            // Japanese, Hungarian, Swedish, and English as it is written in Denmark.
            ("%Y年%m月%d日", "%Y年%m月%d日 %H時%M分%S秒", true),
            ("%Y-%m-%d", "%Y. %b. %e., %A, %H:%M:%S", true),
            ("%Y-%m-%d", "%a %e %b %Y %H:%M:%S", false),
            ("%Y-%m-%d", "%Y-%m-%dT%T %Z", false),
        ] {
            assert_eq!(has_month_first(short, long), month_first, "{short} {long}");
        }
    }
}
