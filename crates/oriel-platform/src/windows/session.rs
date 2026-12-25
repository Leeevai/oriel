//! The time from when the person logs in until they log off.

use super::registry;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{PCWSTR, w};

/// Where the name of the session is.
const FOLDER: PCWSTR = w!("Software\\Oriel\\Session");
const NAME: PCWSTR = w!("Name");

/// A name for this session.
///
/// The system would tell for how long the computer runs, but that goes on when
/// people shut it down: it only sleeps then, so that it starts faster. A note that
/// is gone when they log off is what comes closest to a restart.
pub(crate) fn name() -> String {
    find().unwrap_or_else(|error| {
        eprintln!("oriel: cannot name this session: {error}");
        "unknown".into()
    })
}

fn find() -> windows::core::Result<String> {
    if let Some(name) = registry::text(FOLDER, NAME) {
        return Ok(name);
    }
    registry::make_for_now(FOLDER)?;
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let name = since.unwrap_or_default().as_nanos().to_string();
    registry::set_text(FOLDER, NAME, &name)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_keeps_its_name() {
        let name = find().unwrap();
        assert!(!name.is_empty());
        assert_eq!(find(), Ok(name));
    }
}
