//! How the person set up the system.

use super::{registry, screens};
use crate::{Preferences, zone};
use jiff::civil::Weekday;
use oriel_core::region::{Region, has_month_first};
use windows::{
    Win32::{
        Globalization::{
            GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_SDECIMAL, LOCALE_SLONGDATE,
            LOCALE_SSHORTTIME, LOCALE_STHOUSAND,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETSCREENREADER,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

/// Where the screen reader of the system says whether it runs.
const NARRATOR: PCWSTR = w!(r"Software\Microsoft\Narrator\NoRoam");

pub(crate) fn read() -> Preferences {
    // It counts from Monday, which is 0.
    let first_day = locale(LOCALE_IFIRSTDAYOFWEEK).parse().ok();
    let first_day = first_day.and_then(|day| Weekday::from_monday_zero_offset(day).ok());
    Preferences {
        offset: zone::offset_at(zone::utc()),
        twelve_hours: has_twelve_hours(&locale(LOCALE_SSHORTTIME)),
        region: Region::new(
            // The long one has the name of the month, as dates do here.
            has_month_first(&locale(LOCALE_SLONGDATE)).unwrap_or_default(),
            &locale(LOCALE_SDECIMAL),
            &locale(LOCALE_STHOUSAND),
        ),
        first_day: first_day.unwrap_or(Weekday::Monday),
        reduce_motion: !animates(),
        more_contrast: has_contrast(),
        screen_reader: is_read(),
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

/// Whether one of the themes with more contrast is chosen.
fn has_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..HIGHCONTRASTW::default()
    };
    let to = Some((&raw mut contrast).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default();
    let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, to, flags) };
    asked.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Whether a screen reader runs. Most of them tell the system, but not the one that comes
/// with it.
fn is_read() -> bool {
    let mut on = BOOL::default();
    let to = Some((&raw mut on).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default();
    unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, to, flags) }.ok();
    on.as_bool() || registry::number(NARRATOR, w!("RunningState")) == Some(1)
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
        assert!(has_month_first(&locale(LOCALE_SLONGDATE)).is_some());
        assert!([".", ","].contains(&locale(LOCALE_SDECIMAL).as_str()));
    }
}
