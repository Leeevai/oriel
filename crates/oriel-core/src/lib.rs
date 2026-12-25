//! Platform-independent models and logic for Oriel.
//!
//! Nothing in this crate touches the operating system. It defines the data
//! model shared by the system integrations and the interface, and the logic
//! around it, so that all of it can be unit tested on any machine.

pub mod calc;
pub mod calendar;
pub mod clipboard;
pub mod counters;
pub mod dates;
pub mod format;
pub mod fuzzy;
pub mod keys;
pub mod kind;
pub mod launcher;
pub mod marks;
pub mod media;
pub mod notes;
pub mod numbers;
pub mod paths;
pub mod region;
pub mod settings;
pub mod shelf;
pub mod sound;
pub mod stats;
pub mod themes;
pub mod timers;
pub mod translate;
pub mod units;
pub mod versions;
pub mod when;

/// The crate version, used by the app to report what it is running.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_semver_like() {
        assert_eq!(VERSION.split('.').count(), 3);
    }
}
