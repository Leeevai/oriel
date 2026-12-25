//! Settings that suit the desktop that runs.

use serde_json::{Value, json};

/// The changes for a desktop, as `XDG_CURRENT_DESKTOP` names it.
pub(super) fn settings(desktop: &str) -> Vec<(&'static str, Value)> {
    // Windows have their titles and tabs at the top of the screen.
    let mut changes = vec![("panel.hide_idle", json!(true))];
    let is_gnome = |name: &str| name.eq_ignore_ascii_case("gnome");
    if desktop.split(':').any(is_gnome) {
        // Its clock is in the middle of the top bar, behind the closed shape.
        changes.push(("panel.closed_left", json!(["time"])));
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::settings::{Glance, Settings};

    #[test]
    fn the_time_stays_in_sight_on_gnome() {
        for (desktop, left) in [("ubuntu:GNOME", vec![Glance::Time]), ("KDE", vec![])] {
            let mut to = Settings::default();
            for (key, value) in settings(desktop) {
                assert!(to.set(key, &value), "{key}");
            }
            assert!(to.panel.hide_idle);
            assert_eq!(to.panel.closed_left, left, "on {desktop}");
        }
    }
}
