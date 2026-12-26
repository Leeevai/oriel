//! Which settings do nothing right now.

use crate::{Place, State};
use oriel_core::settings::Motion;

/// Why a setting does nothing right now, or nothing if it does something. Such a setting
/// is dimmed and says this instead of its explanation. It can still be changed, since
/// another screen or another choice makes it useful again.
pub(crate) fn why_idle(key: &str, state: &State) -> Option<&'static str> {
    let place = Place::new(&state.screen, &state.settings);
    let (works, reason) = match key {
        "panel.position" | "panel.idle_width" | "panel.idle_height" | "panel.hide_idle" => {
            (place.notch.is_none(), "Only on screens without a notch.")
        }
        "panel.gap" => (!place.hangs, "Only for the shape of an island."),
        "panel.extra_width" | "panel.extra_height" => {
            (place.notch.is_some(), "Only around the notch of a screen.")
        }
        "appearance.motion"
        | "appearance.motion_speed"
        | "appearance.opening"
        | "appearance.closing"
        | "appearance.turning"
            if state.wishes.stillness =>
        {
            (false, "Your system asks for less motion.")
        }
        "appearance.motion_speed"
        | "appearance.opening"
        | "appearance.closing"
        | "appearance.turning" => (
            state.settings.appearance.motion != Motion::Off,
            "Only with motion.",
        ),
        _ => return None,
    };
    (!works).then_some(reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, Wishes};
    use oriel_core::settings::{self, Settings, Shape};
    use oriel_draw::{Rect, Size};

    /// The settings that do nothing on some screen.
    fn idle(shape: Shape, notch: bool) -> Vec<&'static str> {
        let mut settings = Settings::default();
        settings.panel.shape = shape;
        let screen = Screen {
            size: Size {
                w: 1512.0,
                h: 982.0,
            },
            scale: 2.0,
            notch: notch.then_some(Rect::new(663.0, 0.0, 186.0, 32.0)),
        };
        let reasons = reasons(&State::new(settings, screen));
        reasons.into_iter().map(|(key, _)| key).collect()
    }

    /// All settings that do nothing, and why.
    fn reasons(state: &State) -> Vec<(&'static str, &'static str)> {
        let entries = settings::SECTIONS
            .iter()
            .flat_map(|section| section.entries);
        let keys = entries.map(|entry| entry.key);
        keys.filter_map(|key| Some((key, why_idle(key, state)?)))
            .collect()
    }

    #[test]
    fn it_depends_on_the_notch_and_the_shape() {
        let around_notch = ["panel.extra_width", "panel.extra_height"];
        let without_notch = [
            "panel.position",
            "panel.idle_width",
            "panel.idle_height",
            "panel.hide_idle",
            "panel.gap",
        ];
        assert_eq!(idle(Shape::Auto, true), without_notch);
        assert_eq!(
            idle(Shape::Auto, false),
            [&["panel.gap"], &around_notch[..]].concat()
        );
        // An island is below a notch, so that does not count.
        assert_eq!(idle(Shape::Island, true), around_notch);
        assert_eq!(idle(Shape::Island, false), around_notch);
    }

    #[test]
    fn how_things_move_matters_only_while_they_do() {
        let screen = Screen {
            size: Size {
                w: 1512.0,
                h: 982.0,
            },
            scale: 2.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let mut idle = |motion: Motion, stillness: bool| {
            state.settings.appearance.motion = motion;
            state.wishes = Wishes {
                stillness,
                ..Wishes::default()
            };
            let mut reasons = reasons(&state);
            reasons.retain(|(key, _)| key.starts_with("appearance."));
            reasons
        };
        let ways = [
            "appearance.motion_speed",
            "appearance.opening",
            "appearance.closing",
            "appearance.turning",
        ];
        assert_eq!(idle(Motion::Smooth, false), []);
        assert_eq!(
            idle(Motion::Off, false),
            ways.map(|key| (key, "Only with motion."))
        );
        // Then even the setting for motion itself changes nothing.
        let all = [&["appearance.motion"], &ways[..]].concat();
        for motion in [Motion::Bouncy, Motion::Off] {
            let idle = idle(motion, true);
            assert!(idle.iter().map(|(key, _)| key).eq(&all), "{idle:?}");
            assert!(idle.iter().all(|(_, why)| why.contains("system")));
        }
    }
}
