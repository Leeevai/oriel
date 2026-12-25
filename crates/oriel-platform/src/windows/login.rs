//! Starting when the person logs in.

use super::registry;
use windows::core::{PCWSTR, w};

/// What the system starts for the person.
const STARTS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Which of that they switched off, in the settings or in the Task Manager.
const SWITCHES: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
/// What Oriel is called in both.
pub(crate) const NAME: PCWSTR = w!("Oriel");

/// Whether the system starts this program.
pub(crate) fn is_on(name: PCWSTR) -> bool {
    let starts = registry::text(STARTS, name);
    let off = registry::bytes(SWITCHES, name).is_some_and(|switch| is_off(&switch));
    starts.is_some() && starts == command() && !off
}

/// Has the system start this program, or not any more.
pub(crate) fn set(name: PCWSTR, on: bool) -> Result<(), String> {
    let done = if on {
        let command = command().ok_or("this program cannot find itself")?;
        registry::set_text(STARTS, name, &command)
    } else {
        registry::remove(STARTS, name)
    };
    // What was switched off before would stay off.
    done.and_then(|()| registry::remove(SWITCHES, name))
        .map_err(|error| error.message())
}

/// What the system has to run. The quotes are for spaces in the path.
fn command() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", path.to_str()?))
}

/// Whether a switch is off. What follows the first byte says since when.
fn is_off(switch: &[u8]) -> bool {
    switch.first().is_some_and(|first| first % 2 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_can_be_started_with_the_session() {
        // Not the real name, so that nothing changes for whoever runs this.
        let name = w!("Oriel test");
        assert!(!is_on(name));
        set(name, true).unwrap();
        assert!(is_on(name));
        set(name, false).unwrap();
        assert!(!is_on(name));
        set(name, false).unwrap();
    }

    #[test]
    fn people_can_switch_it_off_elsewhere() {
        assert!(is_off(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));
        assert!(!is_off(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_off(&[]));
    }
}
