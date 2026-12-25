//! How the person set up the system.

use super::screens;
use crate::{Preferences, offset_at};
use chrono::{Utc, Weekday};
use windows::{
    Win32::{
        Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_SSHORTTIME},
        UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
    core::BOOL,
};

pub(crate) fn read() -> Preferences {
    // It counts from Monday, which is 0.
    let first_day = locale(LOCALE_IFIRSTDAYOFWEEK).parse::<u8>().ok();
    let first_day = first_day.and_then(|day| Weekday::try_from(day).ok());
    Preferences {
        offset: offset_at(Utc::now().naive_utc()),
        twelve_hours: has_twelve_hours(&locale(LOCALE_SSHORTTIME)),
        first_day: first_day.unwrap_or(Weekday::Mon),
        reduce_motion: !animates(),
    }
}

/// Whether times are written with twelve hours, by how the clock in the taskbar
/// writes them. An `H` would be one of 24 hours, and text is in quotes.
fn has_twelve_hours(format: &str) -> bool {
    format.split('\'').step_by(2).any(|part| part.contains('h'))
}

/// Something about the region that the person chose.
fn locale(what: u32) -> String {
    let mut text = [0; 80];
    unsafe { GetLocaleInfoEx(None, what, Some(&mut text)) };
    screens::text(&text)
}

/// Whether windows may move and fade.
fn animates() -> bool {
    let mut on = BOOL::from(true);
    let to = Some((&raw mut on).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default();
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, to, flags) }.ok();
    on.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_twelve_hours_where_the_clock_does() {
        for format in ["h:mm tt", "hh:mm tt", "tt h:mm"] {
            assert!(has_twelve_hours(format), "{format}");
        }
        for format in ["HH:mm", "H:mm", "HH 'h' mm", ""] {
            assert!(!has_twelve_hours(format), "{format}");
        }
    }

    #[test]
    fn the_region_has_a_time_and_a_first_day() {
        assert!(locale(LOCALE_SSHORTTIME).contains("mm"));
        assert!(locale(LOCALE_IFIRSTDAYOFWEEK).parse::<u8>().unwrap() < 7);
    }
}
