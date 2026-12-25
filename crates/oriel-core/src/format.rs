//! Numbers as people write them.

use crate::region::Region;

/// Formats a duration in seconds as `m:ss`, or `h:mm:ss` from one hour up.
///
/// Negative, NaN and infinite values format as `0:00`.
pub fn duration(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u64
    } else {
        0
    };
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// A length of time in words, such as `4 h 25 min`.
pub fn span(seconds: u64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => String::from("under a minute"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A long time in words, such as `12 d 4 h`.
pub fn days(seconds: u64) -> String {
    let hours = seconds / 3600;
    match (hours / 24, hours % 24) {
        (0, _) => span(seconds),
        (days, 0) => format!("{days} d"),
        (days, hours) => format!("{days} d {hours} h"),
    }
}

/// An exact length of time, such as `1 min 30 s`. It is given in milliseconds.
pub fn length(milliseconds: u64) -> String {
    let seconds = milliseconds.div_ceil(1000);
    // People say 24 h and 36 h, but nobody says 168 h.
    let days = Some(seconds / 86_400).filter(|days| *days > 1).unwrap_or(0);
    let seconds = seconds - days * 86_400;
    let parts = [
        (days, "d"),
        (seconds / 3600, "h"),
        (seconds % 3600 / 60, "min"),
        (seconds % 60, "s"),
    ];
    let parts = parts.iter().filter(|(count, _)| *count > 0);
    let parts: Vec<_> = parts
        .map(|(count, unit)| format!("{count} {unit}"))
        .collect();
    if parts.is_empty() {
        String::from("0 s")
    } else {
        parts.join(" ")
    }
}

/// Formats a time of day as `15:05`, or as `3:05 PM` with `twelve` hours.
pub fn clock(hour: i8, minute: i8, twelve: bool) -> String {
    if !twelve {
        return format!("{hour}:{minute:02}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{hour}:{minute:02} {half}")
}

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// Formats an amount of memory, where 1 GB is 1024 MB, e.g. `1.5 GB`.
pub fn bytes(count: u64, region: Region) -> String {
    size(count, 1024.0, region)
}

/// Formats the size of files, disks and whatever is sent the way the file manager of
/// this system does. On Windows 1 GB is 1024 MB, and 1000 MB elsewhere.
pub fn file_size(count: u64, region: Region) -> String {
    size(count, if cfg!(windows) { 1024.0 } else { 1000.0 }, region)
}

/// Numbers with less than three digits get a decimal, unless it would be zero.
fn size(count: u64, step: f64, region: Region) -> String {
    let mut value = count as f64;
    let mut unit = 0;
    while value >= step && unit < UNITS.len() - 1 {
        value /= step;
        unit += 1;
    }
    let digits = if value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    let digits = digits.strip_suffix(".0").unwrap_or(&digits);
    format!("{} {}", region.plain(digits), UNITS[unit])
}

/// Formats a transfer rate in bytes per second, e.g. `2.3 MB/s`.
pub fn rate(bytes_per_second: f64, region: Region) -> String {
    let count = if bytes_per_second.is_finite() && bytes_per_second > 0.0 {
        bytes_per_second.round() as u64
    } else {
        0
    };
    format!("{}/s", file_size(count, region))
}

/// Formats a percentage without decimals, clamped to 0..=100.
pub fn percent(value: f64) -> String {
    let clamped = if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    };
    format!("{}%", clamped.round() as u32)
}

/// How long ago `then` was, as people say it: both are milliseconds since 1970.
pub fn ago(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then) / 1000;
    let minutes = seconds / 60;
    let hours = minutes / 60;
    let days = hours / 24;
    if seconds < 45 {
        "now".into()
    } else if minutes < 60 {
        format!("{} min ago", minutes.max(1))
    } else if hours < 24 {
        format!("{hours} h ago")
    } else if days == 1 {
        "yesterday".into()
    } else if days < 30 {
        format!("{days} days ago")
    } else {
        match (days / 30, days / 365) {
            (1, _) => "last month".into(),
            (months, 0) => format!("{months} months ago"),
            (_, 1) => "last year".into(),
            (_, years) => format!("{years} years ago"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Region = Region::USUAL;

    #[test]
    fn files_have_the_size_the_file_manager_says() {
        let (disk, photo) = if cfg!(windows) {
            ("927 GB", "2.3 MB")
        } else {
            ("995 GB", "2.4 MB")
        };
        assert_eq!(file_size(995_000_000_000, HERE), disk);
        assert_eq!(file_size(2_418_000, HERE), photo);
        assert_eq!(file_size(12, HERE), "12 B");
    }

    #[test]
    fn spans_are_in_hours_and_minutes() {
        assert_eq!(span(59), "under a minute");
        assert_eq!(span(60), "1 min");
        assert_eq!(span(3600), "1 h");
        assert_eq!(span(4 * 3600 + 25 * 60 + 9), "4 h 25 min");
    }

    #[test]
    fn long_times_are_in_days() {
        assert_eq!(days(5 * 3600 + 720), "5 h 12 min");
        assert_eq!(days(24 * 3600 + 59 * 60), "1 d");
        assert_eq!(days(12 * 24 * 3600 + 4 * 3600), "12 d 4 h");
    }

    #[test]
    fn exact_lengths_have_only_the_units_they_need() {
        assert_eq!(length(0), "0 s");
        assert_eq!(length(45_000), "45 s");
        assert_eq!(length(90_000), "1 min 30 s");
        assert_eq!(length(300_000), "5 min");
        assert_eq!(length(3_600_000), "1 h");
        assert_eq!(length(4_805_000), "1 h 20 min 5 s");
        assert_eq!(length(86_400_000), "24 h");
        assert_eq!(length(7 * 86_400_000), "7 d");
        assert_eq!(length(2 * 86_400_000 + 4 * 3_600_000), "2 d 4 h");
    }

    #[test]
    fn ago_is_said_the_way_people_say_it() {
        let now = 1_700_000_000_000;
        assert_eq!(ago(now - 10_000, now), "now");
        assert_eq!(ago(now - 60_000, now), "1 min ago");
        assert_eq!(ago(now - 3_600_000 * 5, now), "5 h ago");
        assert_eq!(ago(now - 86_400_000, now), "yesterday");
        assert_eq!(ago(now - 86_400_000 * 3, now), "3 days ago");
        assert_eq!(ago(now - 86_400_000 * 40, now), "last month");
        assert_eq!(ago(now - 86_400_000 * 70, now), "2 months ago");
        assert_eq!(ago(now - 86_400_000 * 364, now), "12 months ago");
        assert_eq!(ago(now - 86_400_000 * 500, now), "last year");
        assert_eq!(ago(now - 86_400_000 * 800, now), "2 years ago");
        assert_eq!(ago(now + 5_000, now), "now", "a clock that went back");
    }

    #[test]
    fn clocks_have_twelve_or_twenty_four_hours() {
        assert_eq!(clock(15, 5, false), "15:05");
        assert_eq!(clock(15, 5, true), "3:05 PM");
        assert_eq!(clock(0, 0, true), "12:00 AM");
        assert_eq!(clock(12, 30, true), "12:30 PM");
    }

    #[test]
    fn duration_formats_minutes_and_seconds() {
        assert_eq!(duration(0.0), "0:00");
        assert_eq!(duration(5.9), "0:05");
        assert_eq!(duration(65.0), "1:05");
        assert_eq!(duration(3599.0), "59:59");
    }

    #[test]
    fn duration_formats_hours() {
        assert_eq!(duration(3600.0), "1:00:00");
        assert_eq!(duration(3661.0), "1:01:01");
        assert_eq!(duration(36000.0), "10:00:00");
    }

    #[test]
    fn duration_handles_bad_input() {
        assert_eq!(duration(-5.0), "0:00");
        assert_eq!(duration(f64::NAN), "0:00");
        assert_eq!(duration(f64::INFINITY), "0:00");
    }

    #[test]
    fn bytes_picks_the_right_unit() {
        assert_eq!(bytes(0, HERE), "0 B");
        assert_eq!(bytes(1023, HERE), "1023 B");
        assert_eq!(bytes(1024, HERE), "1 KB");
        assert_eq!(bytes(1536, HERE), "1.5 KB");
        assert_eq!(bytes(5 * 1024 * 1024, HERE), "5 MB");
        assert_eq!(bytes(570 * 1024 * 1024 * 1024, HERE), "570 GB");
        assert_eq!(bytes(2 * 1024 * 1024 * 1024 * 1024, HERE), "2 TB");
        assert_eq!(bytes(u64::MAX, HERE), "16384 PB");
    }

    #[test]
    fn sizes_have_the_sign_of_the_region() {
        let german = Region::new(false, ",", ".");
        assert_eq!(bytes(1536, german), "1,5 KB");
        assert_eq!(rate(12.0, german), "12 B/s");
    }

    #[test]
    fn rate_appends_per_second() {
        assert_eq!(rate(0.0, HERE), "0 B/s");
        let mega = if cfg!(windows) { 1_048_576.0 } else { 1e6 };
        assert_eq!(
            rate(2.5 * mega, HERE),
            "2.5 MB/s",
            "like the files that are sent"
        );
        assert_eq!(rate(-1.0, HERE), "0 B/s");
        assert_eq!(rate(f64::NAN, HERE), "0 B/s");
    }

    #[test]
    fn percent_rounds_and_clamps() {
        assert_eq!(percent(11.4), "11%");
        assert_eq!(percent(66.6), "67%");
        assert_eq!(percent(140.0), "100%");
        assert_eq!(percent(-3.0), "0%");
        assert_eq!(percent(f64::NAN), "0%");
    }
}
