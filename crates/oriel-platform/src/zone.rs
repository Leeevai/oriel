//! What clocks here show.

use chrono::{Local, NaiveDateTime, Offset, TimeZone};

/// Seconds that clocks here are ahead of UTC, at a time in UTC. It is not the same
/// all year in most places.
pub fn offset_at(utc: NaiveDateTime) -> i32 {
    Local.offset_from_utc_datetime(&utc).fix().local_minus_utc()
}
