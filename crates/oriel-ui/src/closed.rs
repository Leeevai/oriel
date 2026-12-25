//! What can be seen while the panel is closed.

use crate::{
    Id, Place, State, Ui, cover,
    glance::Glances,
    pages::timers::{next_second, remaining},
    panel::Panel,
};
use oriel_core::{
    format,
    settings::{Glance, Visualizer},
    timers::{Current, Plan},
};
use oriel_draw::{Align, Icon, Rect, Size};
use std::f32::consts::PI;

/// How long the player stays after the music stopped, in milliseconds.
const LINGER: u64 = 30_000;
/// Space at both ends of the shape: in the narrowest one and usually.
const END: (f32, f32) = (6.0, 9.0);
/// Space between what is at the left and at the right, without a real notch.
const MIDDLE: f32 = 40.0;
/// The least of that.
const CLOSE: f32 = 8.0;
/// Space between two things.
const GAP: f32 = 8.0;
/// How wide the shape can be made and how wide it usually is, without a real notch.
const WIDTH: (f32, f32) = (40.0, 190.0);
/// The share of the screen that the shape may cover, besides a real notch.
const MOST: f32 = 1.0 / 3.0;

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
        let shown = has_music(state);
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

    /// The width of what is at the left and at the right, with so many small things.
    fn sides(&self, place: &Place, glances: &Glances, count: (usize, usize)) -> (f32, f32) {
        let (mut left, mut right) = glances.sides(count);
        if self.artwork {
            left += artwork_side(place.idle.h) + GAP;
        }
        if self.visualizer {
            right += VISUALIZER + GAP;
        }
        if let Some(timer) = self.timer {
            // Its mark is at the other end, unless something else is there.
            if left > 0.0 {
                right += MARK + 5.0;
            } else {
                left += MARK + GAP;
            }
            right += time_width(timer) + GAP;
        }
        if self.files > 0 {
            right += BADGE.0 + GAP;
        }
        let end = |side: f32| if side > 0.0 { side + end(place) } else { 0.0 };
        (end(left), end(right))
    }
}

/// How much space there is between things: 0 in the narrowest shape, and 1 in the usual one
/// and around a real notch.
fn loose(place: &Place) -> f32 {
    let (least, usual) = WIDTH;
    let share = (place.idle.w - least) / (usual - least);
    place.notch.map_or(share.clamp(0.0, 1.0), |_| 1.0)
}

/// Space at both ends.
fn end(place: &Place) -> f32 {
    let (least, usual) = END;
    (least + (usual - least) * loose(place)).round()
}

/// Space between what is at the left and at the right, besides that behind each of them. If
/// there is only `one` of them, the least is as much as at the other end.
fn middle(place: &Place, one: bool) -> f32 {
    let least = if one { end(place) - GAP } else { -GAP / 2.0 };
    (least + (MIDDLE - least) * loose(place)).round()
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
/// The least of a title that says something, and the most that makes the shape wider.
const TITLE: (f32, f32) = (40.0, 96.0);
/// Space between a title and the notch.
const BEFORE: f32 = 6.0;

/// What there is room for, so that the shape does not cover too much of the screen.
struct Fit {
    content: Content,
    /// How many small things are at the left and at the right.
    glances: (usize, usize),
    /// How wide each side is with that.
    sides: (f32, f32),
    /// Room for the title, if it is shown.
    title: Option<f32>,
}

impl Fit {
    fn new(state: &State, place: &Place, glances: &Glances) -> Self {
        let mut content = Content::of(state);
        let mut count = glances.count();
        let (least, most) = TITLE;
        let room = room(state, place);
        loop {
            let (left, right) = content.sides(place, glances, count);
            // Beside a notch, each side has its own room.
            let (at_left, at_right) = match place.notch {
                Some(_) => (room - left, room - right),
                None => (room - left - right, room - left - right),
            };
            let title = (at_left - BEFORE).min(most);
            // The artwork and the timer always stay.
            if content.title && title < least {
                content.title = false;
            } else if at_right < CLOSE && count.1 > 0 {
                count.1 -= 1;
            } else if at_left < CLOSE && count.0 > 0 {
                count.0 -= 1;
            } else if at_right < CLOSE && content.files > 0 {
                content.files = 0;
            } else if at_right < CLOSE && content.visualizer {
                content.visualizer = false;
            } else {
                return Self {
                    title: content.title.then_some(title),
                    sides: (left, right),
                    glances: count,
                    content,
                };
            }
        }
    }
}

/// The most that may be at each side of a notch, or in all of the shape without one. The open
/// panel is no narrower, so that the pointer does not lose it when it opens.
fn room(state: &State, place: &Place) -> f32 {
    let (all, open) = (place.screen.w, state.settings.panel.width);
    let room = match place.notch {
        Some(notch) => ((all - notch.w) * MOST).min(open - place.idle.w) / 2.0,
        None => (all * MOST).min(open).max(place.idle.w),
    };
    room.floor()
}

/// How wide the open panel is. A timer beside a notch may need more than the least width.
pub(crate) fn open_width(state: &State, place: &Place, glances: &Glances) -> f32 {
    let (size, aside) = size(state, place, glances);
    let covers = size.w + 2.0 * aside.abs();
    state.settings.panel.width.max(covers)
}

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

/// The small things that there is room for.
pub(crate) fn glances(
    state: &State,
    place: &Place,
    glances: &Glances,
) -> impl Iterator<Item = Glance> {
    glances.first(Fit::new(state, place, glances).glances)
}

fn artwork_side(height: f32) -> f32 {
    (height - 9.0).clamp(10.0, 40.0)
}

/// Whether the closed shape shows what plays, if that is wanted.
pub(crate) fn has_music(state: &State) -> bool {
    state.settings.player.enabled && lingers(state) > 0
}

/// The size of the closed shape, and how far its middle is beside that of the empty one.
pub(crate) fn size(state: &State, place: &Place, glances: &Glances) -> (Size, f32) {
    let fit = Fit::new(state, place, glances);
    let (left, right) = fit.sides;
    if fit.content.is_empty()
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
        let one = left == 0.0 || right == 0.0;
        let middle = fit.title.unwrap_or(middle(place, one));
        let w = w.max((left + right + middle).min(room(state, place)));
        return (Size { w, h }, 0.0);
    }
    // Each side is as wide as what is in it. The notch hides where the middle is.
    let left = left + fit.title.map_or(0.0, |title| title + BEFORE);
    let w = left + w + right;
    (Size { w, h }, (right - left) / 2.0)
}

/// Where the artwork is on a closed shape, if it is shown there.
pub(crate) fn artwork(body: Rect, state: &State, place: &Place) -> Option<Rect> {
    let height = place.idle.h;
    let side = artwork_side(height);
    let mut row = Rect { h: height, ..body }.inset_xy(end(place), 0.0);
    let shown = Content::of(state).artwork;
    shown.then(|| row.cut_left(side).centered(side, side))
}

/// Height of what is left of a hidden shape.
const STRIP: f32 = 4.0;

/// Draws what is on the closed shape, in the upper part of `body`.
pub(crate) fn draw(ui: &mut Ui, body: Rect, state: &State, panel: &mut Panel) {
    let fit = Fit::new(state, &panel.place, &panel.glances);
    let content = fit.content;
    // Everything fades when it comes or goes, and what is beside it makes room. What
    // goes says what it said last.
    let mut seen = |what: &str, there: bool| {
        let id = Id::new(("closed", what));
        ui.ease_bool(id, there, body)
    };
    let artwork = seen("artwork", content.artwork);
    let (left, right) = fit.glances;
    let others = content.artwork || panel.glances.sides((left, 0)).0 > 0.0;
    let beside = seen("mark beside the time", others);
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
    let mut row = Rect { h: height, ..body }.inset_xy(end(&panel.place), 0.0);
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
        row.cut_left(GAP * artwork);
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
        row.cut_right(GAP * visualizer);
    }
    if let Some(timer) = panel.closed.timer.filter(|_| timed > 0.0) {
        let place = at_right(&mut row, time_width(timer), timed);
        // Its mark is beside the time or, if nothing else is there, at the other end.
        let near = at_right(&mut row, MARK + 5.0, timed * beside);
        let mark = Rect { w: MARK, ..near };
        let alone = row.cut_left((MARK + GAP) * timed * (1.0 - beside));
        let end = Rect { w: MARK, ..alone };
        ui.faded(timed, |ui| {
            let style = ui.look.bold(11.5).digits().align(Align::Right);
            // The digits are a little narrower than their room.
            let place = place.shifted(0.0, -0.25);
            let said = || words(timer);
            ui.says(place, said, |ui| ui.text(place, &time(timer), &style));
            for (mark, seen) in [(mark, beside), (end, 1.0 - beside)] {
                if seen > 0.0 {
                    ui.faded(seen, |ui| {
                        draw_timer(ui, mark.centered(MARK, MARK), place, timer);
                    });
                }
            }
        });
        row.cut_right(GAP * timed);
    }
    if filed > 0.0 {
        let place = at_right(&mut row, BADGE.0, filed);
        let files = panel.closed.files;
        ui.faded(filed, |ui| {
            badge(ui, place.centered(BADGE.0, BADGE.1), files)
        });
        row.cut_right(GAP * filed);
    }
    panel.glances.draw_left(ui, &mut row, left, state, body);
    panel.glances.draw_right(ui, &mut row, right, state, body);
    if let Some(due) = panel.glances.due(state, ui.now()) {
        ui.redraw_at(due, body);
    }
    if titled > 0.0 {
        if let Some(notch) = panel.place.notch {
            row.w = (notch.x - BEFORE - row.x).max(0.0);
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
    use crate::{Look, Screen, Shell};
    use oriel_core::{media::MediaState, settings::Settings};
    use oriel_draw::Fonts;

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
        assert_eq!((shape.w, shape.center().x), (80.0, 500.0));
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
    fn what_matters_least_goes_first() {
        let mut state = state(None, true);
        state.shelf.add("/tmp/one", 1, false, 0);
        let plan = Plan::new(&state.settings.timers);
        let name = String::new();
        let add = oriel_core::timers::Command::Add { name, length: 1 };
        state.timers.obey(add, state.unix, &plan);
        state.settings.player.closed_title = true;
        state.settings.panel.idle_width = 40.0;
        state.settings.panel.closed_left = vec![Glance::Time];
        state.settings.panel.closed_right = vec![Glance::Time, Glance::Date];
        let look = Look::new(&state.settings.appearance, None, state.wishes);
        let (mut fonts, nothing) = (Fonts::default(), Glances::default());
        let glances = Glances::new(&state, &look, &mut fonts, &nothing);
        let mut last = (true, (1, 2), true, true);
        for width in (380..1800).rev().step_by(10) {
            state.screen.size.w = width as f32;
            let place = Place::new(&state.screen, &state.settings);
            let fit = Fit::new(&state, &place, &glances);
            let Content {
                files, visualizer, ..
            } = fit.content;
            assert!(fit.content.artwork && fit.content.timer.is_some());
            let now = (fit.content.title, fit.glances, files > 0, visualizer);
            let (title, (left, right), files, _) = last;
            if now != last {
                // One after the other goes, and in this order.
                let next = [
                    (false, (1, 2), true, true),
                    (false, (1, 1), true, true),
                    (false, (1, 0), true, true),
                    (false, (0, 0), true, true),
                    (false, (0, 0), false, true),
                    (false, (0, 0), false, false),
                ];
                let gone = usize::from(!title) + 3 - left - right + usize::from(!files);
                assert_eq!(now, next[gone], "{width}");
            }
            let (size, _) = size(&state, &place, &glances);
            assert!(size.w * 3.0 <= width as f32, "{} of {width}", size.w);
            last = now;
        }
        assert_eq!(last, (false, (0, 0), false, false));
    }

    #[test]
    fn a_narrow_shape_is_packed_more_closely() {
        let mut state = state(None, true);
        let wide = |state: &mut State, idle: f32| {
            state.settings.panel.idle_width = idle;
            width(state)
        };
        let side = artwork_side(30.0);
        // As much space between the two as at both ends together.
        assert_eq!(wide(&mut state, 40.0), side + VISUALIZER + 4.0 * END.0);
        let widths = (4..=19).map(|tens| wide(&mut state, tens as f32 * 10.0));
        assert!(widths.is_sorted());
        state.shelf.add("/tmp/one", 1, false, 0);
        state.settings.player.closed_title = true;
        let usual = wide(&mut state, 190.0);
        let all = side + VISUALIZER + BADGE.0 + 3.0 * GAP;
        assert_eq!(usual, all + 2.0 * END.1 + TITLE.1);
        // Something on its own is in the middle.
        state.media = MediaState::default();
        let badge = wide(&mut state, 40.0);
        assert_eq!(badge, BADGE.0 + 2.0 * END.0);
    }

    #[test]
    fn neither_side_of_a_notch_covers_the_whole_menu_bar() {
        let mut state = state(Some(NOTCH), true);
        state.settings.player.closed_title = true;
        state.settings.panel.closed_right = vec![Glance::Time, Glance::Date, Glance::Date];
        let look = Look::new(&state.settings.appearance, None, state.wishes);
        let (mut fonts, nothing) = (Fonts::default(), Glances::default());
        let glances = Glances::new(&state, &look, &mut fonts, &nothing);
        let place = Place::new(&state.screen, &state.settings);
        let shape = place.beside(size(&state, &place, &glances));
        let (left, right) = (NOTCH.x - shape.x, shape.right() - NOTCH.right());
        assert!(
            left <= 400.0 / 3.0 && right <= 400.0 / 3.0,
            "{left}, {right}"
        );
        // The title gets shorter, and the first of the small things is still there.
        let fit = Fit::new(&state, &place, &glances);
        let title = fit.title.expect("there is room for it");
        assert!((TITLE.0..TITLE.1).contains(&title), "{title}");
        assert!((1..3).contains(&fit.glances.1), "{:?}", fit.glances);
    }

    #[test]
    fn the_open_panel_covers_the_closed_shape() {
        let mut state = state(Some(NOTCH), true);
        state.screen.size.w = 1800.0;
        state.screen.notch = Some(Rect { x: 800.0, ..NOTCH });
        state.shelf.add("/tmp/one", 1, false, 0);
        state.settings.player.closed_title = true;
        state.settings.panel.closed_right = vec![Glance::Time, Glance::Date];
        let look = Look::new(&state.settings.appearance, None, state.wishes);
        let (mut fonts, nothing) = (Fonts::default(), Glances::default());
        let glances = Glances::new(&state, &look, &mut fonts, &nothing);
        let covers = |state: &State| {
            let place = Place::new(&state.screen, &state.settings);
            let w = open_width(state, &place, &glances);
            let open = place.body(Size { w, h: 100.0 });
            let closed = place.beside(size(state, &place, &glances));
            assert!(open.x <= closed.x && open.right() >= closed.right());
            w
        };
        for width in [280.0, 320.0, 400.0, 540.0, 900.0] {
            state.settings.panel.width = width;
            assert_eq!(covers(&state), width);
        }
        // Only a timer beside something else makes it wider, since it is always shown.
        let plan = Plan::new(&state.settings.timers);
        let name = String::new();
        let add = oriel_core::timers::Command::Add { name, length: 1 };
        state.timers.obey(add, state.unix, &plan);
        state.settings.panel.width = 280.0;
        let wide = covers(&state);
        assert!((281.0..360.0).contains(&wide), "{wide}");
        // Without a notch, there is room for it.
        state.screen.notch = None;
        assert_eq!(covers(&state), 280.0);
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
        assert!(width(&state) > before + TITLE.0);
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
        let place = Place::new(&state.screen, &state.settings);
        let sides = |content: Content| content.sides(&place, &Glances::default(), (0, 0));
        let (left, right) = sides(content);
        assert!(left > MARK && right > left);
        // Beside music, both are at the right.
        state.media.available = true;
        state.media.title = "Song".into();
        state.media.playing = true;
        let (_, with_music) = sides(Content::of(&state));
        assert!(with_music > right + VISUALIZER);
        // So they are beside anything else at the left.
        state.media = MediaState::default();
        state.settings.panel.closed_left = vec![Glance::Time];
        let look = Look::new(&state.settings.appearance, None, state.wishes);
        let glances = Glances::new(&state, &look, &mut Fonts::default(), &Glances::default());
        let (clock, beside) = content.sides(&place, &glances, (1, 0));
        assert_eq!(clock, glances.sides((1, 0)).0 + END.1);
        assert_eq!(beside, right + MARK + 5.0);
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
