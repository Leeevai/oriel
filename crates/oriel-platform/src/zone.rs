//! What clocks here show.

use chrono::NaiveDateTime;
#[cfg(windows)]
use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, SystemTimeToTzSpecificLocalTimeEx},
};

/// Seconds that clocks here are ahead of UTC, at a time in UTC. It is not the same
/// all year in most places.
pub fn offset_at(utc: NaiveDateTime) -> i32 {
    #[cfg(unix)]
    let offset = offset(utc);
    #[cfg(windows)]
    let offset = offset_in(None, utc);
    offset.unwrap_or_default()
}

/// The time in UTC now.
#[cfg(not(target_os = "macos"))]
pub(crate) fn utc() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

/// What clocks here show now.
#[cfg(target_os = "linux")]
pub(crate) fn now() -> NaiveDateTime {
    let utc = utc();
    utc + chrono::TimeDelta::seconds(offset_at(utc).into())
}

#[cfg(unix)]
fn offset(utc: NaiveDateTime) -> Option<i32> {
    let time: libc::time_t = utc.and_utc().timestamp();
    // SAFETY: what is written to has numbers and a pointer, which may all be zero. It and
    // the time last longer than the calls.
    unsafe {
        // The zone may be another one since the last time.
        libc::tzset();
        let mut here = std::mem::zeroed::<libc::tm>();
        let is_known = !libc::localtime_r(&raw const time, &raw mut here).is_null();
        is_known.then_some(here.tm_gmtoff as i32)
    }
}

/// How far clocks in a zone are ahead. Without one, it is the zone of this computer.
#[cfg(windows)]
fn offset_in(zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>, utc: NaiveDateTime) -> Option<i32> {
    use chrono::{Datelike, NaiveDate, Timelike};
    let time = SYSTEMTIME {
        wYear: utc.year().try_into().ok()?,
        wMonth: utc.month() as u16,
        wDay: utc.day() as u16,
        wHour: utc.hour() as u16,
        wMinute: utc.minute() as u16,
        wSecond: utc.second() as u16,
        ..SYSTEMTIME::default()
    };
    let mut here = SYSTEMTIME::default();
    let zone = zone.map(|zone| &raw const *zone);
    // SAFETY: all of them last longer than the call.
    unsafe { SystemTimeToTzSpecificLocalTimeEx(zone, &raw const time, &raw mut here) }.ok()?;
    let seconds = |time: SYSTEMTIME| {
        let [year, month, day] = [time.wYear, time.wMonth, time.wDay].map(u32::from);
        let [hour, minute, second] = [time.wHour, time.wMinute, time.wSecond].map(u32::from);
        let date = NaiveDate::from_ymd_opt(year as i32, month, day)?;
        Some(
            date.and_hms_opt(hour, minute, second)?
                .and_utc()
                .timestamp(),
        )
    };
    i32::try_from(seconds(here)? - seconds(time)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// The first of a month at noon.
    fn noon(month: u32) -> NaiveDateTime {
        let day = NaiveDate::from_ymd_opt(2026, month, 1).unwrap();
        day.and_hms_opt(12, 0, 0).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn clocks_change_when_the_zone_says_so() {
        const NEW_YORK: &str = "America/New_York";
        if std::env::var("TZ").is_ok_and(|zone| zone == NEW_YORK) {
            let ahead = [1, 7].map(|month| offset_at(noon(month)));
            assert_eq!(ahead, [-18_000, -14_400]);
            return;
        }
        // The zone is that of a whole program, so another one runs this test in it.
        let name = "zone::tests::clocks_change_when_the_zone_says_so";
        let mut other = std::process::Command::new(std::env::current_exe().unwrap());
        let other = other.args(["--exact", name]).env("TZ", NEW_YORK);
        let said = String::from_utf8(other.output().unwrap().stdout).unwrap();
        assert!(said.contains("1 passed"), "{said}");
    }

    #[cfg(windows)]
    #[test]
    fn clocks_change_when_the_zone_says_so() {
        // On the last Sunday of a month.
        let change = |month, hour| SYSTEMTIME {
            wMonth: month,
            wDay: 5,
            wHour: hour,
            ..SYSTEMTIME::default()
        };
        let paris = DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: -60,
            StandardDate: change(10, 3),
            DaylightDate: change(3, 2),
            DaylightBias: -60,
            DynamicDaylightTimeDisabled: true,
            ..DYNAMIC_TIME_ZONE_INFORMATION::default()
        };
        let ahead = [1, 7].map(|month| offset_in(Some(&paris), noon(month)));
        assert_eq!(ahead, [Some(3600), Some(7200)]);
    }
}
