//! What can be seen while the panel is closed.

use crate::{Place, State, Ui, cover, panel::Panel};
use oriel_core::settings::Visualizer;
use oriel_draw::{Align, Rect, Size};

/// How long the player stays after the music stopped, in milliseconds.
const LINGER: u64 = 30_000;
/// Space at both ends of the shape.
const END: f32 = 9.0;

/// What there is to show, beside a real notch or inside of the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Content {
    artwork: bool,
    visualizer: bool,
    title: bool,
    /// The number of files on the shelf, if it is shown.
    files: usize,
}

impl Content {
    fn of(state: &State) -> Self {
        let player = &state.settings.player;
        let shown = player.enabled && lingers(state) > 0;
        Self {
            artwork: shown && player.closed_artwork,
            visualizer: shown && player.visualizer != Visualizer::Off,
            title: shown && player.closed_title,
            files: if state.settings.shelf.enabled && state.settings.shelf.badge {
                state.shelf.len()
            } else {
                0
            },
        }
    }

    /// Whether there is nothing at all.
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The width of what is at the left and at the right, in a shape of some height.
    fn sides(&self, height: f32) -> (f32, f32) {
        let mut left = 0.0;
        let mut right = 0.0;
        if self.artwork {
            left += artwork_side(height) + 8.0;
        }
        if self.visualizer {
            right += VISUALIZER + 8.0;
        }
        if self.files > 0 {
            right += BADGE + 6.0;
        }
        let end = |side: f32| if side > 0.0 { side + END } else { 0.0 };
        (end(left), end(right))
    }
}

const VISUALIZER: f32 = 21.0;
const BADGE: f32 = 17.0;
/// The most a title may take beside a real notch.
const TITLE: f32 = 96.0;

/// How much longer the player is shown, in milliseconds.
fn lingers(state: &State) -> u64 {
    let media = &state.media;
    if !media.has_content() {
        0
    } else if media.playing {
        u64::MAX
    } else {
        let paused = state.unix.saturating_sub(media.timestamp.unwrap_or(0));
        LINGER.saturating_sub(paused)
    }
}

fn artwork_side(height: f32) -> f32 {
    (height - 9.0).clamp(10.0, 40.0)
}

/// The size of the closed shape.
pub(crate) fn size(state: &State, place: &Place) -> Size {
    let content = Content::of(state);
    let (left, right) = content.sides(place.idle.h);
    if content.is_empty() && state.settings.panel.hide_idle && place.notch.is_none() {
        // A strip stays, to have something to point at.
        return Size {
            w: place.idle.w,
            h: STRIP,
        };
    }
    let w = match place.notch {
        // Both sides are equally wide, so that the notch stays in the middle.
        Some(_) => {
            let title = if content.title { TITLE + 6.0 } else { 0.0 };
            place.idle.w + 2.0 * (left + title).max(right)
        }
        None => place
            .idle
            .w
            .max(left + right + if content.title { TITLE } else { 40.0 }),
    };
    Size { w, h: place.idle.h }
}

/// Where the artwork is on a closed shape, if it is shown there.
pub(crate) fn artwork(body: Rect, state: &State, place: &Place) -> Option<Rect> {
    let height = place.idle.h;
    let side = artwork_side(height);
    let mut row = Rect { h: height, ..body }.inset_xy(END, 0.0);
    let shown = Content::of(state).artwork;
    shown.then(|| row.cut_left(side).centered(side, side))
}

/// Height of what is left of a hidden shape.
const STRIP: f32 = 4.0;

/// Draws what is on the closed shape, in the upper part of `body`.
pub(crate) fn draw(ui: &mut Ui, body: Rect, state: &State, panel: &mut Panel) {
    let content = Content::of(state);
    if content.is_empty() {
        return;
    }
    let height = panel.place.idle.h;
    // While the shape grows, everything stays at its ends.
    let mut row = Rect { h: height, ..body }.inset_xy(END, 0.0);
    if content.artwork {
        let side = artwork_side(height);
        let place = row.cut_left(side).centered(side, side);
        if !panel.carries {
            cover::draw(ui, place, state, &mut panel.covers);
        }
        row.cut_left(8.0);
    }
    if content.visualizer {
        let player = &state.settings.player;
        let place = row
            .cut_right(VISUALIZER)
            .centered(VISUALIZER, height * 0.45);
        let colors = ui.look.tint(player.visualizer_tint);
        let (style, rate) = (player.visualizer, player.visualizer_rate);
        ui.visualizer("closed", place, style, &colors, state.media.playing, rate);
        row.cut_right(8.0);
    }
    if content.files > 0 {
        let look = ui.look;
        let place = row.cut_right(BADGE).centered(BADGE, BADGE);
        ui.canvas.rounded(place, BADGE / 2.0, look.fill_strong);
        let count = content.files.min(99).to_string();
        ui.text(
            place,
            &count,
            &look.bold(10.0).digits().align(Align::Center),
        );
        row.cut_right(6.0);
    }
    if content.title {
        if let Some(notch) = panel.place.notch {
            row.w = (notch.x - 6.0 - row.x).max(0.0);
        }
        let style = ui.look.bold(11.5);
        let moves = state.settings.player.scroll_titles;
        ui.running_text("closed title", row, &state.media.title, &style, moves);
    }
    let left = lingers(state);
    if left > 0 && left < u64::MAX {
        // Look again once it is time to go.
        ui.redraw_at(ui.now() + left as f64 / 1000.0 + 0.01, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Screen;
    use oriel_core::{media::MediaState, settings::Settings};

    const NOTCH: Rect = Rect::new(400.0, 0.0, 200.0, 32.0);

    fn state(notch: Option<Rect>, playing: bool) -> State {
        let screen = Screen {
            size: Size {
                w: 1000.0,
                h: 600.0,
            },
            scale: 1.0,
            notch,
        };
        let mut state = State::new(Settings::default(), screen);
        state.unix = 1_000_000;
        state.media = MediaState {
            available: true,
            playing,
            title: "Song".into(),
            timestamp: Some(1_000_000),
            ..MediaState::default()
        };
        state
    }

    fn width(state: &State) -> f32 {
        size(state, &Place::new(&state.screen, &state.settings)).w
    }

    #[test]
    fn music_makes_room_beside_a_real_notch() {
        let playing = state(Some(NOTCH), true);
        assert!(width(&playing) > 250.0);
        let mut nothing = playing;
        nothing.media = MediaState::default();
        assert_eq!(width(&nothing), 200.0);
    }

    #[test]
    fn paused_music_goes_after_a_while() {
        let mut state = state(Some(NOTCH), false);
        assert!(width(&state) > 200.0);
        state.unix += LINGER;
        assert_eq!(width(&state), 200.0);
    }

    #[test]
    fn a_title_needs_more_room() {
        let mut state = state(Some(NOTCH), true);
        let before = width(&state);
        state.settings.player.closed_title = true;
        assert!(width(&state) > before + 100.0);
    }

    #[test]
    fn files_on_the_shelf_are_counted() {
        let mut state = state(None, true);
        state.media = MediaState::default();
        assert!(Content::of(&state).is_empty());
        state.shelf.add("/tmp/one", 1, false, 0);
        assert_eq!(Content::of(&state).files, 1);
        state.settings.shelf.badge = false;
        assert!(Content::of(&state).is_empty());
    }

    #[test]
    fn an_idle_shape_can_hide() {
        let mut state = state(None, false);
        state.settings.panel.hide_idle = true;
        let height = |state: &State| size(state, &Place::new(&state.screen, &state.settings)).h;
        assert_eq!(height(&state), 30.0, "there is still a song");
        state.media = MediaState::default();
        assert_eq!(height(&state), STRIP);
    }
}
