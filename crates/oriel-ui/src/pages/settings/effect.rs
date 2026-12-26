//! Which settings do nothing right now.

use crate::{Place, State};
use oriel_core::settings::{Background, Motion};

/// Why a setting does nothing right now, or nothing if it does something. Such a setting
/// is dimmed and says this instead of its explanation. It can still be changed, since
/// another screen or another choice makes it useful again.
pub(crate) fn why_idle(key: &str, state: &State) -> Option<&'static str> {
    let place = Place::new(&state.screen, &state.settings);
    let background = state.settings.appearance.background;
    let (works, reason) = match key {
        "panel.position" | "panel.idle_width" | "panel.idle_height" | "panel.hide_idle" => {
            (place.notch.is_none(), "Only on screens without a notch.")
        }
        "panel.gap" => (!place.hangs, "Only for the shape of an island."),
        "panel.extra_width" | "panel.extra_height" | "panel.icons" => {
            (place.notch.is_some(), "Only on a screen with a notch.")
        }
        "appearance.gradient_color" => {
            let lit = state.cover.as_ref().and_then(|cover| cover.accent());
            let aurora = background == Background::Aurora && lit.is_none();
            (
                aurora || background == Background::Gradient,
                "Only for a gradient, and for aurora while nothing plays.",
            )
        }
        "appearance.gradient_angle" => (background == Background::Gradient, "Only for a gradient."),
        "appearance.artwork_strength" => (
            matches!(background, Background::Aurora | Background::Artwork),
            "Only for aurora and blurred artwork.",
        ),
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
    use crate::{Cover, Screen, Wishes};
    use oriel_core::settings::{self, Settings, Shape};
    use oriel_draw::{Color, Picture, Pixmap, Rect, Size};
    use std::sync::Arc;

    fn state(notch: bool) -> State {
        let screen = Screen {
            size: Size {
                w: 1512.0,
                h: 982.0,
            },
            scale: 2.0,
            notch: notch.then_some(Rect::new(663.0, 0.0, 186.0, 32.0)),
        };
        State::new(Settings::default(), screen)
    }

    /// The settings of a section that do nothing, and why.
    fn reasons(section: &str, state: &State) -> Vec<(&'static str, &'static str)> {
        let mut sections = settings::SECTIONS.iter();
        let section = sections.find(|one| one.id == section).unwrap();
        let keys = section.entries.iter().map(|entry| entry.key);
        keys.filter_map(|key| Some((key, why_idle(key, state)?)))
            .collect()
    }

    fn all_idle(section: &str, state: &State) -> Vec<&'static str> {
        let reasons = reasons(section, state).into_iter();
        reasons.map(|(key, _)| key).collect()
    }

    #[test]
    fn it_depends_on_the_notch_and_the_shape() {
        let idle = |shape: Shape, notch: bool| {
            let mut state = state(notch);
            state.settings.panel.shape = shape;
            all_idle("panel", &state)
        };
        let around_notch = ["panel.extra_width", "panel.extra_height", "panel.icons"];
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
    fn it_depends_on_the_background() {
        let mut state = state(false);
        let mut idle = |background: Background| {
            state.settings.appearance.background = background;
            let quiet = all_idle("appearance", &state);
            let picture = Picture::new(Pixmap::from_pixels(1, 1, vec![0xFFFF_0000]));
            state.cover = Some(Arc::new(Cover {
                ambient: picture.clone(),
                picture,
                accents: vec![Color::WHITE],
            }));
            let playing = all_idle("appearance", &state);
            state.cover = None;
            (quiet, playing)
        };
        let [second, angle, strength] = [
            "appearance.gradient_color",
            "appearance.gradient_angle",
            "appearance.artwork_strength",
        ];
        let both = |keys: Vec<&'static str>| (keys.clone(), keys);
        assert_eq!(idle(Background::Solid), both(vec![second, angle, strength]));
        assert_eq!(idle(Background::Gradient), both(vec![strength]));
        assert_eq!(idle(Background::Artwork), both(vec![second, angle]));
        // The colours of what is playing take the place of the second one.
        assert_eq!(idle(Background::Aurora), (vec![angle], vec![second, angle]));
    }

    #[test]
    fn how_things_move_matters_only_while_they_do() {
        let mut state = state(false);
        let ways = [
            "appearance.motion_speed",
            "appearance.opening",
            "appearance.closing",
            "appearance.turning",
        ];
        let all = [&["appearance.motion"], &ways[..]].concat();
        let mut idle = |motion: Motion, stillness: bool| {
            state.settings.appearance.motion = motion;
            state.wishes = Wishes {
                stillness,
                ..Wishes::default()
            };
            let mut reasons = reasons("appearance", &state);
            reasons.retain(|(key, _)| all.contains(key));
            reasons
        };
        assert_eq!(idle(Motion::Smooth, false), []);
        assert_eq!(
            idle(Motion::Off, false),
            ways.map(|key| (key, "Only with motion."))
        );
        // Then even the setting for motion itself changes nothing.
        for motion in [Motion::Bouncy, Motion::Off] {
            let idle = idle(motion, true);
            assert!(idle.iter().map(|(key, _)| key).eq(&all), "{idle:?}");
            assert!(idle.iter().all(|(_, why)| why.contains("system")));
        }
    }
}
