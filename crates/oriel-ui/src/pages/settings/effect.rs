//! Which settings do nothing right now.

use crate::{Place, State};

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
        _ => return None,
    };
    (!works).then_some(reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Screen;
    use oriel_core::settings::{self, Settings, Shape};
    use oriel_draw::{Rect, Size};

    /// The settings that do nothing.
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
        let state = State::new(settings, screen);
        let entries = settings::SECTIONS
            .iter()
            .flat_map(|section| section.entries);
        let keys = entries.map(|entry| entry.key);
        keys.filter(|key| why_idle(key, &state).is_some()).collect()
    }

    #[test]
    fn it_depends_on_the_notch_and_the_shape() {
        let around_notch = ["panel.extra_width", "panel.extra_height"];
        let without_notch = [
            "panel.position",
            "panel.idle_width",
            "panel.idle_height",
            "panel.gap",
            "panel.hide_idle",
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
}
