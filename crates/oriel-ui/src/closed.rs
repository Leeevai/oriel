//! What can be seen while the panel is closed.

use crate::{
    Id, Place, State, Ui, cover,
    glance::Glances,
    pages::timers::{next_second, remaining},
    panel::Panel,
};
use oriel_core::{
    format,
    settings::Visualizer,
    timers::{Current, Plan},
};
use oriel_draw::{Align, Icon, Rect, Size};
use std::f32::consts::PI;

/// How long the player stays after the music stopped, in milliseconds.
const LINGER: u64 = 30_000;
/// Space at both ends of the shape.
const END: f32 = 9.0;

/// What there is to show, beside a real notch or inside of the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Content {
    artwork: bool,
    visualizer: bool,
    title: bool,
    /// The number of files on the shelf, if it is shown.
    files: usize,
    timer: Option<Current>,
}

impl Content {
    fn of(state: &State) -> Self {
        let player = &state.settings.player;
        let shown = player.enabled && lingers(state) > 0;
        let timers = &state.settings.timers;
        let timer = state.timers.current(state.unix, &Plan::new(timers));
        Self {
            artwork: shown && player.closed_artwork,
            visualizer: shown && player.visualizer != Visualizer::Off,
            title: shown && player.closed_title,
            files: if state.settings.shelf.enabled && state.settings.shelf.badge {
                state.shelf.len()
            } else {
                0
            },
            timer: timer.filter(|_| timers.enabled && timers.closed),
        }
    }

    /// Whether there is nothing at all.
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The width of what is at the left and at the right, in a shape of some height.
    fn sides(&self, height: f32, glances: &Glances) -> (f32, f32) {
        let (mut left, mut right) = glances.sides();
        if self.artwork {
            left += artwork_side(height) + 8.0;
        }
        if self.visualizer {
            right += VISUALIZER + 8.0;
        }
        if let Some(timer) = self.timer {
            // Its mark is at the other end, unless the artwork is there.
            if self.artwork {
                right += MARK + 5.0;
            } else {
                left += MARK + 8.0;
            }
            right += time_width(timer) + 8.0;
        }
        if self.files > 0 {
            right += BADGE.0 + 8.0;
        }
        let end = |side: f32| if side > 0.0 { side + END } else { 0.0 };
        (end(left), end(right))
    }
}

/// Width of the ring or the icon of a timer.
const MARK: f32 = 14.0;

/// What a timer says.
fn time(timer: Current) -> String {
    match timer {
        Current::Over => remaining(0),
        Current::Left(left) => remaining(left.time),
        Current::Elapsed(time) => format::duration((time / 1000) as f64),
    }
}

/// The same for somebody who cannot see its mark.
fn words(timer: Current) -> String {
    let time = time(timer);
    match timer {
        Current::Over => "A countdown is over".into(),
        Current::Left(_) => format!("{time} left"),
        Current::Elapsed(_) => format!("Stopwatch {time}"),
    }
}

/// The room that takes. All digits are equally wide.
fn time_width(timer: Current) -> f32 {
    let text = time(timer);
    let widths = text.chars().map(|c| if c == ':' { 3.8 } else { 7.6 });
    widths.sum::<f32>().ceil()
}

const VISUALIZER: f32 = 21.0;
/// The size of what says how many files there are.
const BADGE: (f32, f32) = (31.0, 17.0);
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

/// The size of the closed shape, and how far its middle is beside that of the empty one.
pub(crate) fn size(state: &State, place: &Place, glances: &Glances) -> (Size, f32) {
    let content = Content::of(state);
    let (left, right) = content.sides(place.idle.h, glances);
    if content.is_empty()
        && glances.is_clock()
        && state.settings.panel.hide_idle
        && place.notch.is_none()
    {
        // A strip stays, to have something to point at.
        let (w, h) = (place.idle.w, STRIP);
        return (Size { w, h }, 0.0);
    }
    let (w, h) = (place.idle.w, place.idle.h);
    if place.notch.is_none() {
        let middle = if content.title { TITLE } else { 40.0 };
        let w = w.max(left + right + middle);
        return (Size { w, h }, 0.0);
    }
    // Each side is as wide as what is in it. The notch hides where the middle is.
    let left = left + if content.title { TITLE + 6.0 } else { 0.0 };
    let w = left + w + right;
    (Size { w, h }, (right - left) / 2.0)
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
    // Everything fades when it comes or goes, and what is beside it makes room. What
    // goes says what it said last.
    let mut seen = |what: &str, there: bool| {
        let id = Id::new(("closed", what));
        ui.ease_bool(id, there, body)
    };
    let artwork = seen("artwork", content.artwork);
    let visualizer = seen("visualizer", content.visualizer);
    let timed = seen("timer", content.timer.is_some());
    let filed = seen("files", content.files > 0);
    let titled = seen("title", content.title);
    let last = &mut panel.closed;
    last.timer = content.timer.or(last.timer);
    if content.files > 0 {
        last.files = content.files;
    }
    let height = panel.place.idle.h;
    // While the shape grows, everything stays at its ends.
    let mut row = Rect { h: height, ..body }.inset_xy(END, 0.0);
    if artwork > 0.0 {
        let side = artwork_side(height) * artwork;
        let place = row.cut_left(side).centered(side, side);
        if artwork < 1.0 && !panel.carries {
            ui.faded(artwork, |ui| {
                cover::carry(ui, place, state, &panel.covers);
            });
        } else if !panel.carries {
            cover::draw(ui, place, state, &panel.covers);
        }
        row.cut_left(8.0 * artwork);
    }
    if visualizer > 0.0 {
        let player = &state.settings.player;
        let width = VISUALIZER * visualizer;
        let place = row.cut_right(width).centered(width, height * 0.45);
        let colors = ui.look.tint(player.visualizer_tint);
        let (style, rate) = (player.visualizer, player.visualizer_rate);
        let playing = state.media.playing;
        ui.faded(visualizer, |ui| {
            ui.visualizer("closed", place, style, &colors, playing, rate);
        });
        row.cut_right(8.0 * visualizer);
    }
    if let Some(timer) = panel.closed.timer.filter(|_| timed > 0.0) {
        let place = at_right(&mut row, time_width(timer), timed);
        // Its mark is beside the time or, without artwork, at the other end.
        let beside = at_right(&mut row, MARK + 5.0, timed * artwork);
        let mark = Rect { w: MARK, ..beside };
        let alone = row.cut_left((MARK + 8.0) * timed * (1.0 - artwork));
        let end = Rect { w: MARK, ..alone };
        ui.faded(timed, |ui| {
            let style = ui.look.bold(11.5).digits().align(Align::Right);
            // The digits are a little narrower than their room.
            let place = place.shifted(0.0, -0.25);
            let said = || words(timer);
            ui.says(place, said, |ui| ui.text(place, &time(timer), &style));
            for (mark, seen) in [(mark, artwork), (end, 1.0 - artwork)] {
                if seen > 0.0 {
                    ui.faded(seen, |ui| {
                        draw_timer(ui, mark.centered(MARK, MARK), place, timer);
                    });
                }
            }
        });
        row.cut_right(8.0 * timed);
    }
    if filed > 0.0 {
        let place = at_right(&mut row, BADGE.0, filed);
        let files = panel.closed.files;
        ui.faded(filed, |ui| {
            badge(ui, place.centered(BADGE.0, BADGE.1), files)
        });
        row.cut_right(8.0 * filed);
    }
    panel.glances.draw_left(ui, &mut row, state);
    panel.glances.draw_right(ui, &mut row, state);
    if let Some(due) = panel.glances.due(state, ui.now()) {
        ui.redraw_at(due, body);
    }
    if titled > 0.0 {
        if let Some(notch) = panel.place.notch {
            row.w = (notch.x - 6.0 - row.x).max(0.0);
        }
        let style = ui.look.bold(11.5);
        let (title, moves) = (&panel.played.title, state.settings.player.scroll_titles);
        ui.faded(titled, |ui| {
            ui.running_text("closed title", row, title, &style, moves);
        });
    }
    let left = lingers(state);
    if left > 0 && left < u64::MAX {
        // Look again once it is time to go.
        ui.redraw_at(ui.now() + left as f64 / 1000.0 + 0.01, body);
    }
}

/// The place at the right of `row` for something as wide as that, of which there is only
/// a share so far. The rest is under what is next to it.
fn at_right(row: &mut Rect, width: f32, share: f32) -> Rect {
    let room = row.cut_right(width * share);
    Rect {
        x: room.right() - width,
        w: width,
        ..room
    }
}

/// Draws how many files there are on the shelf.
fn badge(ui: &mut Ui, mut place: Rect, files: usize) {
    let look = ui.look;
    ui.canvas.rounded(place, BADGE.1 / 2.0, look.fill_strong);
    place.cut_left(6.0);
    let icon = place.cut_left(10.5).centered(10.5, 10.5);
    ui.canvas.icon(icon, Icon::Tray, look.icons, look.dim);
    place.cut_right(4.0);
    let count = files.min(99).to_string();
    let style = look.bold(10.0).digits().align(Align::Center);
    let words = || match files {
        1 => "1 file on the shelf".into(),
        _ => format!("{files} files on the shelf"),
    };
    ui.says(place, words, |ui| ui.text(place, &count, &style));
}

/// Draws the mark of a timer, and has both drawn again when they change.
fn draw_timer(ui: &mut Ui, mark: Rect, time: Rect, timer: Current) {
    let look = ui.look;
    match timer {
        Current::Over => ui
            .canvas
            .icon(mark, Icon::BellRinging, look.icons, look.warning),
        Current::Left(left) => {
            ui.ring(mark, 2.5, left.share(), look.accent);
            let steps = 2.0 * PI * mark.w * ui.canvas.scale();
            let step = left.length as f64 / 1000.0 / f64::from(steps);
            ui.redraw_at(ui.now() + step.clamp(0.1, 60.0), mark);
            ui.redraw_at(ui.now() + next_second(left.time), time);
        }
        Current::Elapsed(elapsed) => {
            ui.canvas.icon(mark, Icon::Timer, look.icons, look.accent);
            let next = 1000 - elapsed % 1000;
            ui.redraw_at(ui.now() + next as f64 / 1000.0 + 0.001, time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, Shell};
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
        size(
            state,
            &Place::new(&state.screen, &state.settings),
            &Glances::default(),
        )
        .0
        .w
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
    fn each_side_is_as_wide_as_what_is_in_it() {
        let mut state = state(Some(NOTCH), true);
        let body = |state: &State| {
            let place = Place::new(&state.screen, &state.settings);
            place.beside(size(state, &place, &Glances::default()))
        };
        state.shelf.add("/tmp/one", 1, false, 0);
        let both = body(&state);
        let (left, right) = (NOTCH.x - both.x, both.right() - NOTCH.right());
        assert!(left > 30.0 && right > left + 30.0, "{left}, {right}");
        state.media = MediaState::default();
        let files = body(&state);
        assert_eq!(files.x, NOTCH.x, "there is nothing at the left");
        assert!(files.right() > NOTCH.right() + 30.0);
        // Without a real notch, it stays in the middle.
        state.screen.notch = None;
        state.settings.panel.idle_width = 80.0;
        let shape = body(&state);
        assert!(shape.w > 80.0 && shape.center().x == 500.0);
    }

    #[test]
    fn the_panel_opens_from_there_without_a_jump() {
        let mut state = state(Some(NOTCH), false);
        state.media = MediaState::default();
        state.shelf.add("/tmp/one", 1, false, 0);
        let mut shell = Shell::new(&state);
        let mut target = oriel_draw::Pixmap::new(0, 0);
        let mut now = 5.0;
        let mut pass = |shell: &mut Shell, seconds: f64| {
            for _ in 0..(seconds * 60.0) as usize {
                now += 1.0 / 60.0;
                shell.paint(&state, &mut target, now);
            }
            (shell.body(now), now)
        };
        let (closed, now) = pass(&mut shell, 2.0);
        assert_eq!(closed.x, NOTCH.x);
        shell.open(&state, None, now);
        assert_eq!(shell.body(now), closed);
        let mut last = closed;
        for _ in 0..60 {
            let (body, _) = pass(&mut shell, 0.017);
            let edges = (last.x - body.x, body.right() - last.right());
            assert!(edges.0 >= -0.01 && edges.1 >= -0.01, "{last:?}, {body:?}");
            assert!(edges.0 < 60.0 && edges.1 < 60.0, "{last:?}, {body:?}");
            last = body;
        }
        assert_eq!(last.center().x, NOTCH.center().x);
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
    fn a_countdown_has_its_mark_opposite_to_the_time() {
        let mut state = state(Some(NOTCH), true);
        state.media = MediaState::default();
        let plan = Plan::new(&state.settings.timers);
        let name = String::new();
        let add = oriel_core::timers::Command::Add { name, length: 1 };
        state.timers.obey(add, state.unix, &plan);
        let content = Content::of(&state);
        let (left, right) = content.sides(32.0, &Glances::default());
        assert!(left > MARK && right > left);
        // Beside music, both are at the right.
        state.media.available = true;
        state.media.title = "Song".into();
        state.media.playing = true;
        let (_, with_music) = Content::of(&state).sides(32.0, &Glances::default());
        assert!(with_music > right + VISUALIZER);
        state.settings.timers.closed = false;
        assert_eq!(Content::of(&state).timer, None);
    }

    #[test]
    fn an_idle_shape_can_hide() {
        let mut state = state(None, false);
        state.settings.panel.hide_idle = true;
        let height = |state: &State| {
            let place = Place::new(&state.screen, &state.settings);
            size(state, &place, &Glances::default()).0.h
        };
        assert_eq!(height(&state), 30.0, "there is still a song");
        state.media = MediaState::default();
        assert_eq!(height(&state), STRIP);
    }
}
