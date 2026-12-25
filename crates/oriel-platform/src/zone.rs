//! What clocks here show.

use jiff::{civil::DateTime, tz::Offset};
#[cfg(windows)]
use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, SystemTimeToTzSpecificLocalTimeEx},
};

/// Seconds that clocks here are ahead of UTC, at a time in UTC. It is not the same
/// all year in most places.
pub fn offset_at(utc: DateTime) -> i32 {
    #[cfg(unix)]
    let offset = offset(utc);
    #[cfg(windows)]
    let offset = offset_in(None, utc);
    offset.unwrap_or_default()
}

/// The time in UTC now.
pub(crate) fn utc() -> DateTime {
    Offset::UTC.to_datetime(jiff::Timestamp::now())
}

/// What clocks here show now.
#[cfg(target_os = "linux")]
pub(crate) fn now() -> DateTime {
    let utc = utc();
    let ahead = jiff::SignedDuration::from_secs(offset_at(utc).into());
    utc.saturating_add(ahead)
}

#[cfg(unix)]
fn offset(utc: DateTime) -> Option<i32> {
    let time: libc::time_t = Offset::UTC.to_timestamp(utc).ok()?.as_second();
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
fn offset_in(zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>, utc: DateTime) -> Option<i32> {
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
    let read = |time: SYSTEMTIME| {
        let parts = [
            time.wMonth,
            time.wDay,
            time.wHour,
            time.wMinute,
            time.wSecond,
        ];
        let [month, day, hour, minute, second] = parts.map(|part| part as i8);
        DateTime::new(time.wYear as i16, month, day, hour, minute, second, 0).ok()
    };
    let ahead = read(here)?.duration_since(read(time)?);
    i32::try_from(ahead.as_secs()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// The first of a month at noon.
    fn noon(month: i8) -> DateTime {
        date(2026, month, 1).at(12, 0, 0, 0)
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
        use windows::Win32::System::Time::EnumDynamicTimeZoneInformation;
        // Windows only takes zones that it knows.
        let known = |index| {
            let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
            // SAFETY: what is written to lasts longer than the call.
            let error = unsafe { EnumDynamicTimeZoneInformation(index, &raw mut zone) };
            (error == 0).then_some(zone)
        };
        let is_paris = |zone: &DYNAMIC_TIME_ZONE_INFORMATION| {
            String::from_utf16_lossy(&zone.TimeZoneKeyName).starts_with("Romance Standard Time\0")
        };
        let paris = (0..).map_while(known).find(is_paris).unwrap();
        let ahead = [1, 7].map(|month| offset_in(Some(&paris), noon(month)));
        assert_eq!(ahead, [Some(3600), Some(7200)]);
    }
}
