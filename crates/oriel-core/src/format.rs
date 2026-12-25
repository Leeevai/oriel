//! Numbers as people write them.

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

/// Formats a time of day as `15:05`, or as `3:05 PM` with `twelve` hours.
pub fn clock(hour: u32, minute: u32, twelve: bool) -> String {
    if !twelve {
        return format!("{hour}:{minute:02}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{hour}:{minute:02} {half}")
}

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// Formats a byte count with a binary unit, e.g. `1.5 GB`.
///
/// Values under one kilobyte show no decimals; larger values show one
/// decimal unless the number is three digits or more.
pub fn bytes(count: u64) -> String {
    let mut value = count as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{count} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Formats a transfer rate in bytes per second, e.g. `2.3 MB/s`.
pub fn rate(bytes_per_second: f64) -> String {
    let count = if bytes_per_second.is_finite() && bytes_per_second > 0.0 {
        bytes_per_second.round() as u64
    } else {
        0
    };
    format!("{}/s", bytes(count))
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.0 KB");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(bytes(570 * 1024 * 1024 * 1024), "570 GB");
        assert_eq!(bytes(2 * 1024 * 1024 * 1024 * 1024), "2.0 TB");
    }

    #[test]
    fn rate_appends_per_second() {
        assert_eq!(rate(0.0), "0 B/s");
        assert_eq!(rate(2.5 * 1024.0 * 1024.0), "2.5 MB/s");
        assert_eq!(rate(-1.0), "0 B/s");
        assert_eq!(rate(f64::NAN), "0 B/s");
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
