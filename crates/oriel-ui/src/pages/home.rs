//! What is playing, with a few numbers beside it.

use super::{idle, readings};
use crate::{Action, Id, Pointer, State, Ui, cover, motion::STEP, panel::Panel, spoken::Number};
use oriel_core::{
    format,
    media::{MediaCommand, MediaState},
    settings::{EndTime, Idle, Progress, Visualizer},
};
use oriel_draw::{Align, Icon, IconStyle, Paint, Path, Point, Rect};

pub(crate) const HEIGHT: f32 = 112.0;
/// The share of the page that the artwork may take when the page is high.
const SHARE: f32 = 0.3;
/// The least width of the player beside its artwork.
const PLAYER: f32 = 110.0;
/// The least width of the position between the times.
const BAR: f32 = 60.0;

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let mut rest = area;
    readings(ui, &mut rest, state, panel);
    if rest.w <= 60.0 {
        return;
    }
    let plays = has_player(state);
    let seen = ui.ease_bool(Id::new("plays"), plays, area);
    let paints = ui.is_painting();
    if plays {
        ui.faded(seen, |ui| {
            player(ui, rest, side(area), &state.media, state, panel);
        });
    } else if seen > 0.0 && paints {
        // What was played last stays until it cannot be seen any more.
        let played = std::mem::take(&mut panel.played);
        ui.faded(seen, |ui| {
            player(ui, rest, side(area), &played, state, panel);
        });
        panel.played = played;
    }
    if seen < 1.0 && (paints || !plays) && state.settings.player.idle != Idle::Player {
        ui.faded(1.0 - seen, |ui| {
            idle::draw(ui, rest, side(area), state, panel);
        });
    }
}

/// Whether the player is there, and not what takes its place.
fn has_player(state: &State) -> bool {
    let player = &state.settings.player;
    player.enabled && (player.idle == Idle::Player || state.media.has_content())
}

/// Draws a few numbers at the right, or everywhere if there is nothing else.
fn readings(ui: &mut Ui, rest: &mut Rect, state: &State, panel: &Panel) {
    let metrics = &state.settings.stats.home;
    if !state.settings.stats.enabled || metrics.is_empty() {
        return;
    }
    let player = &state.settings.player;
    if !player.enabled && player.idle == Idle::Player {
        readings::column(ui, std::mem::take(rest), metrics, state);
        return;
    }
    let beside = rest.w - side(*rest);
    let id = Id::new("readings");
    let wide = room(ui, id.part("wide"), beside > 318.0, *rest, panel);
    let (width, gap) = (92.0 + 24.0 * wide, 14.0 + 6.0 * wide);
    // The player comes first where there is no room for both.
    let fits = beside - 18.0 - width - gap >= PLAYER;
    let there = room(ui, id, fits, *rest, panel);
    if there > 0.0 {
        let column = { *rest }.cut_right(width);
        ui.faded(after(there), |ui| {
            readings::column(ui, column, metrics, state);
        });
        rest.cut_right((width + gap) * before(there));
    }
}

/// 1 where something fits and 0 where it does not. While somebody tries out another width,
/// it is also everything between, so that nothing jumps.
fn room(ui: &mut Ui, id: Id, fits: bool, area: Rect, panel: &Panel) -> f32 {
    if panel.is_trying() {
        ui.ease_bool(id, fits, area)
    } else {
        f32::from(u8::from(fits))
    }
}

/// How much of its room there is for something that comes. That is the first half.
fn before(there: f32) -> f32 {
    (2.0 * there).min(1.0)
}

/// How much can be seen of something that comes, once there is room for it.
fn after(there: f32) -> f32 {
    (2.0 * there - 1.0).max(0.0)
}

/// The artwork, and the player beside it.
fn player(
    ui: &mut Ui,
    area: Rect,
    side: f32,
    media: &MediaState,
    state: &State,
    panel: &mut Panel,
) {
    let mut rest = area;
    let place = rest.cut_left(side).centered(side, side);
    let id = Id::new("artwork");
    let mut response = ui.interact(id, place);
    if media.has_content() {
        ui.focusable(id, place, &mut response);
    }
    // It gives way a little under the finger.
    let pressed = ui.ease_bool(id, response.held && response.hovered, place);
    let shown = place.inset(pressed * 2.0);
    if !panel.carries {
        cover::draw(ui, shown, state, &panel.covers);
    }
    if media.has_content() {
        ui.focus_ring(&response, place, cover::radius(place, state));
        ui.point_with(&response, Pointer::Hand);
        ui.tip(&response, place, &format!("Show {}", player_name(media)));
        if response.clicked {
            panel.actions.push(Action::ShowPlayer);
        }
    }
    rest.cut_left(18.0);
    let player = &state.settings.player;
    if media.has_content() {
        // Behind the buttons, it has to be quiet. Rings are around the one to play.
        let mut place = rest.centered(rest.w, side);
        place = place.cut_bottom(46.0 * side / HEIGHT);
        if player.home_visualizer == Visualizer::Rings {
            let across = 72.0 * side / HEIGHT;
            place = place.shifted(0.0, 6.0).centered(across, across);
        }
        let colors = ui.look.tint(player.visualizer_tint);
        let (style, rate) = (player.home_visualizer, player.visualizer_rate);
        ui.faded(0.3, |ui| {
            ui.visualizer("home", place, style, &colors, media.playing, rate);
        });
    }
    controls(ui, rest.centered(rest.w, side), media, state, panel);
}

/// The length of the sides of the artwork, which grows with the page.
fn side(area: Rect) -> f32 {
    area.h.min((area.w * SHARE).max(HEIGHT)).floor()
}

/// Where the artwork is on the page.
pub(crate) fn artwork(mut area: Rect) -> Rect {
    let side = side(area);
    area.cut_left(side).centered(side, side)
}

fn player_name(media: &MediaState) -> &str {
    let name = media.app_name.as_str();
    if name.is_empty() { "the player" } else { name }
}

/// The title, and everything to control the player with. All of it is as large as
/// the artwork beside it wants, if there is enough room.
fn controls(ui: &mut Ui, mut area: Rect, media: &MediaState, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let grown = area.h / HEIGHT;
    let size = (1.0 + (grown / look.room - 1.0) * 0.8).min((area.w / 160.0).max(1.0));
    let (title, artist) = if media.has_content() {
        (media.title.as_str(), media.artist.as_str())
    } else {
        ("Nothing is playing", "Play something in any app")
    };
    let title_style = look.bold(15.0 * size).align(Align::Center);
    let artist_style = look.dim(12.5 * size).align(Align::Center);
    let row = area.cut_top(24.0 * grown);
    let moves = state.settings.player.scroll_titles;
    ui.changing_text("title", row, title, &title_style, moves);
    let row = area.cut_top(18.0 * grown);
    ui.changing_text("artist", row, artist, &artist_style, moves);
    let row = area.cut_bottom(34.0 * grown);
    buttons(ui, row, grown, media, state, panel);
    let row = area.centered(area.w, 16.0);
    position(ui, row, size.max(1.0), media, state, panel);
}

/// Previous, play or pause, and next.
fn buttons(
    ui: &mut Ui,
    area: Rect,
    grown: f32,
    media: &MediaState,
    state: &State,
    panel: &mut Panel,
) {
    let play = if media.playing {
        (Icon::Pause, "Pause")
    } else {
        (Icon::Play, "Play")
    };
    let mut buttons = vec![
        (Icon::SkipBack, 20.0, "Previous", MediaCommand::Previous),
        (play.0, 28.0, play.1, MediaCommand::Toggle),
        (Icon::SkipForward, 20.0, "Next", MediaCommand::Next),
    ];
    let (back, forward);
    let elapsed = media.elapsed_at(state.unix);
    if let Some(elapsed) = elapsed.filter(|_| state.settings.player.seek_buttons) {
        let seconds = state.settings.player.seek_seconds;
        back = format!("Back {seconds} s");
        forward = format!("Forward {seconds} s");
        let length = media.duration.filter(|length| *length > 0.0);
        let end = length.unwrap_or(f64::MAX);
        let to = |step: f64| MediaCommand::Seek {
            position: (elapsed + step).clamp(0.0, end),
        };
        let step = f64::from(seconds);
        buttons.insert(1, (Icon::ArrowCounterClockwise, 16.0, &back, to(-step)));
        buttons.insert(3, (Icon::ArrowClockwise, 16.0, &forward, to(step)));
    }
    let gap = (area.w / buttons.len() as f32).min(54.0 * grown);
    let row = area.centered(gap * buttons.len() as f32, area.h);
    let places = row.columns(buttons.len(), 0.0);
    for ((icon, size, name, command), place) in buttons.into_iter().zip(places) {
        let play = command == MediaCommand::Toggle;
        let id = Id::new(("player", if play { "play" } else { name }));
        let response = ui.tile(id, place.centered(area.h, area.h), area.h / 2.0);
        ui.tip(&response, place, name);
        let size = size * grown * (1.0 - 0.14 * ui.pressed(id, &response, place));
        let color = ui.look.text;
        if play {
            // One grows out of the middle of the other.
            let pause = ui.ease_bool(id.part("pause"), icon == Icon::Pause, place);
            for (icon, share) in [(Icon::Pause, pause), (Icon::Play, 1.0 - pause)] {
                let size = size * (0.5 + 0.5 * share);
                let place = place.centered(size, size);
                ui.canvas
                    .icon(place, icon, IconStyle::Filled, color.faded(share));
            }
        } else {
            ui.canvas
                .icon(place.centered(size, size), icon, IconStyle::Filled, color);
        }
        if response.clicked {
            panel.actions.push(Action::Media(command));
        }
    }
}

/// Where in the track it is.
fn position(
    ui: &mut Ui,
    area: Rect,
    size: f32,
    media: &MediaState,
    state: &State,
    panel: &mut Panel,
) {
    let (Some(duration), Some(elapsed)) = (
        media.duration.filter(|length| *length > 0.0),
        media.elapsed_at(state.unix),
    ) else {
        return;
    };
    let elapsed = match panel.local.seeking {
        Some(share) => f64::from(share) * duration,
        None => elapsed,
    };
    let style = ui.look.dim(10.5 * size).digits();
    let long = duration >= 3600.0;
    let side = ui
        .canvas
        .measure(if long { "−0:00:00" } else { "−00:00" }, &style, area.w)
        .w
        + 6.0;
    let id = Id::new("position");
    // In a narrow panel the position says enough.
    let fits = area.w - 2.0 * side >= BAR;
    let there = room(ui, id.part("times"), fits, area, panel);
    if there > 0.0 {
        let (mut left, mut right) = (area, area);
        let (left, right) = (left.cut_left(side), right.cut_right(side));
        let end = match state.settings.player.end_time {
            EndTime::Remaining => format!("−{}", format::duration(duration - elapsed.floor())),
            EndTime::Total => format::duration(duration),
        };
        ui.faded(after(there), |ui| {
            ui.text(left, &format::duration(elapsed), &style);
            ui.text(right, &end, &style.align(Align::Right));
        });
    }
    let bar = area.inset_xy(side * before(there), 0.0);
    let share = (elapsed / duration).clamp(0.0, 1.0) as f32;
    let mut response = ui.interact(id, bar);
    ui.reachable(id, bar, &mut response);
    ui.point_with(&response, Pointer::Hand);
    // It is as long as that of the buttons that jump.
    let step = f64::from(state.settings.player.seek_seconds);
    let number = Number {
        now: elapsed as f32,
        least: 0.0,
        most: duration as f32,
        step: step as f32,
    };
    let wished = ui.slides(id, number).map(f64::from);
    ui.label(&response, "Position");
    ui.about(id, |part| {
        let [now, end] = [elapsed, duration].map(format::duration);
        part.value = format!("{now} of {end}");
    });
    let stepped = || Some(elapsed + f64::from(ui.step(&response)?) * step);
    if let Some(to) = wished.or_else(stepped) {
        let position = to.clamp(0.0, duration);
        let seek = MediaCommand::Seek { position };
        panel.actions.push(Action::Media(seek));
        ui.redraw(area);
    }
    if let Some(at) = response.drag {
        panel.local.seeking = Some(((at.x - bar.x) / bar.w).clamp(0.0, 1.0));
    }
    let near = response.hovered || response.held || response.focused;
    if !response.held || response.clicked {
        // Letting go anywhere counts, also next to the bar.
        if let Some(share) = panel.local.seeking.take() {
            let position = f64::from(share) * duration;
            panel
                .actions
                .push(Action::Media(MediaCommand::Seek { position }));
        }
    }
    let lit = ui.ease_bool(id, near, bar);
    let bar = ui.canvas.snapped(bar);
    let height = 5.0 * size + 3.0 * lit;
    let track = bar.centered(bar.w, height);
    progress(ui, track, share, state);
    ui.focus_ring(&response, track, height / 2.0);
    if media.playing {
        // Paint again when the number of seconds changes, and before the bar has
        // moved so far that it can be seen to jump.
        let rate = if media.rate > 0.0 { media.rate } else { 1.0 };
        let second = (1.0 - elapsed.fract()) / rate + 0.005;
        let step = duration / f64::from(bar.w) * f64::from(STEP) / rate;
        ui.redraw_at(ui.now() + second.min(step.max(1.0 / 30.0)), area);
    }
}

/// Draws how much of the track has been played.
fn progress(ui: &mut Ui, area: Rect, share: f32, state: &State) {
    let track = ui.look.text.faded(0.18);
    let colors = ui.look.tint(state.settings.player.progress_tint);
    let paint = |area: Rect| -> Paint {
        match colors.as_slice() {
            [color] => (*color).into(),
            colors => Paint::horizontal(area, colors),
        }
    };
    let played = Rect {
        w: (area.w * share).max(area.h),
        ..area
    };
    match state.settings.player.progress {
        Progress::Bar => {
            ui.canvas.rounded(area, area.h / 2.0, track);
            if share > 0.0 {
                ui.exactly(|ui| ui.canvas.rounded(played, area.h / 2.0, paint(area)));
            }
        }
        Progress::Line => {
            let thin = |area: Rect| area.centered(area.w, area.h * 0.4);
            ui.canvas.rounded(thin(area), 1.0, track);
            let at = Point::new(area.x + area.w * share, area.center().y);
            ui.exactly(|ui| {
                ui.canvas.rounded(thin(played), 1.0, paint(area));
                ui.canvas.circle(at, area.h * 0.75, paint(area));
            });
        }
        Progress::Wave => {
            let middle = area.center().y;
            let end = area.x + area.w * share;
            // The wave moves with the track.
            let phase = share * area.w * 0.6;
            let mut wave = Path::new();
            let steps = (area.w * share / 2.0).ceil() as usize;
            let points: Vec<_> = (0..=steps)
                .map(|step| {
                    let x = (area.x + step as f32 * 2.0).min(end);
                    let calm = ((end - x) / 8.0).min(1.0);
                    Point::new(
                        x,
                        middle + ((x - area.x) * 0.42 - phase).sin() * area.h * 0.45 * calm,
                    )
                })
                .collect();
            if points.len() > 1 {
                wave.smooth_through(&points);
                ui.canvas.stroke_path(&wave, 2.2, paint(area));
            }
            let rest = Rect::new(end, middle - 1.0, area.right() - end, 2.0);
            ui.canvas.rounded(rest, 1.0, track);
        }
        Progress::Blocks => {
            let count = (area.w / 7.0).max(1.0) as usize;
            for (i, block) in area.columns(count, 2.5).enumerate() {
                let filled = (share * count as f32 - i as f32).clamp(0.0, 1.0);
                ui.canvas.rounded(block, 1.5, track);
                if filled > 0.0 {
                    let part = Rect {
                        w: block.w * filled,
                        ..block
                    };
                    ui.exactly(|ui| ui.canvas.rounded(part, 1.5, paint(area)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Key, Modifiers, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, HEIGHT);

    fn playing() -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.unix = 1_000_000;
        state.media = MediaState {
            available: true,
            playing: true,
            title: "Song".into(),
            duration: Some(200.0),
            elapsed: Some(50.0),
            timestamp: Some(1_000_000),
            rate: 1.0,
            ..MediaState::default()
        };
        let panel = Panel::new(&state);
        (state, panel)
    }

    #[test]
    fn the_artwork_grows_with_the_page_and_never_leaves_it() {
        let place = |w, h| artwork(Rect::new(18.0, 40.0, w, h));
        let usual = place(504.0, HEIGHT);
        assert_eq!(usual, Rect::new(18.0, 40.0, HEIGHT, HEIGHT));
        assert_eq!(place(336.0, 90.0).h, 90.0, "a low page has a small one");
        let large = place(884.0, 202.0);
        assert!(large.h > 180.0 && large.bottom() <= 242.0);
        // On a high and narrow page, the title needs its place too.
        assert!(place(336.0, 202.0).w < 336.0 / 2.0);
    }

    #[test]
    fn the_numbers_make_room_step_by_step_while_a_width_is_tried_out() {
        let (state, mut panel) = playing();
        let mut bench = Bench::new(500, 112);
        // How much the numbers leave of the width of a page.
        let mut left = |width: f32, time: f64, panel: &Panel| {
            bench.now += time;
            let page = Rect::new(0.0, 0.0, width, HEIGHT);
            let mut rest = page;
            bench.paint(|ui| readings(ui, &mut rest, &state, panel));
            rest.w - width
        };
        assert_eq!(left(500.0, 0.0, &panel), -136.0);
        assert_eq!(left(320.0, 0.0, &panel), 0.0, "there is no room for them");
        Bench::new(500, 112).paint(|ui| panel.look_around(ui, &state, "Size", AREA));
        assert!(panel.is_trying());
        assert_eq!(left(500.0, 1.0, &panel), -136.0);
        let mut last = left(320.0, 0.0, &panel);
        assert_eq!(last, -136.0, "it begins where it was");
        for _ in 0..30 {
            let next = left(320.0, 0.01, &panel);
            assert!((last..last + 40.0).contains(&next), "{next} after {last}");
            last = next;
        }
        assert_eq!(last, 0.0);
    }

    /// The middle of what is between the artwork and the numbers.
    fn middle(state: &State) -> f32 {
        assert!(!state.settings.stats.home.is_empty());
        (HEIGHT + 18.0 + 500.0 - 136.0) / 2.0
    }

    #[test]
    fn the_keyboard_reaches_the_artwork_and_the_buttons() {
        let (state, mut panel) = playing();
        let mut bench = Bench::new(500, 112);
        let mut press = |key| {
            let held = Modifiers::default();
            bench.send(Event::Key { key, held }, |ui| {
                draw(ui, AREA, &state, &mut panel);
            });
            std::mem::take(&mut panel.actions)
        };
        for action in [
            Action::ShowPlayer,
            Action::Media(MediaCommand::Previous),
            Action::Media(MediaCommand::Toggle),
            Action::Media(MediaCommand::Next),
        ] {
            assert_eq!(press(Key::Tab), []);
            assert_eq!(press(Key::Enter), [action]);
        }
        // The last one is the position, for the arrow keys.
        assert_eq!(press(Key::Tab), []);
        for (key, position) in [(Key::Left, 40.0), (Key::Right, 60.0)] {
            let seek = MediaCommand::Seek { position };
            assert_eq!(press(key), [Action::Media(seek)]);
        }
    }

    #[test]
    fn buttons_talk_to_the_player() {
        let (state, mut panel) = playing();
        let (middle, mut bench) = (middle(&state), Bench::new(500, 112));
        for (x, command) in [
            (middle - 54.0, MediaCommand::Previous),
            (middle, MediaCommand::Toggle),
            (middle + 54.0, MediaCommand::Next),
        ] {
            bench.click(x, HEIGHT - 16.0, |ui| draw(ui, AREA, &state, &mut panel));
            assert_eq!(std::mem::take(&mut panel.actions), [Action::Media(command)]);
        }
        bench.click(50.0, 50.0, |ui| draw(ui, AREA, &state, &mut panel));
        assert_eq!(panel.actions, [Action::ShowPlayer]);
    }

    #[test]
    fn a_narrow_panel_leaves_out_what_does_not_fit() {
        let (state, mut panel) = playing();
        for (width, numbers) in [(500.0, true), (364.0, true), (330.0, false)] {
            let mut bench = Bench::new(500, 112);
            let area = Rect { w: width, ..AREA };
            bench.paint(|ui| draw(ui, area, &state, &mut panel));
            // The first of the numbers is at the right, above the player.
            let corner = width as usize - 30..width as usize;
            let row = |y: usize| &bench.target.row(y)[corner.clone()];
            let seen = (12..30).any(|y| row(y).iter().any(|pixel| *pixel != 0));
            assert_eq!(seen, numbers, "{width}");
        }
    }

    #[test]
    fn the_position_follows_the_pointer_and_is_sent_once() {
        use crate::{Button, Event, Modifiers};
        let (state, mut panel) = playing();
        let (middle, mut bench) = (middle(&state), Bench::new(500, 112));
        let mut send = |event, panel: &mut Panel| {
            bench.send(event, |ui| draw(ui, AREA, &state, panel));
        };
        let (button, held) = (Button::Primary, Modifiers::default());
        send(Event::Moved(Point::new(middle - 20.0, 61.0)), &mut panel);
        send(
            Event::Pressed {
                button,
                clicks: 1,
                held,
            },
            &mut panel,
        );
        send(Event::Moved(Point::new(middle, 90.0)), &mut panel);
        assert!(panel.actions.is_empty(), "nothing is sent on the way");
        assert!((panel.local.seeking.unwrap() - 0.5).abs() < 0.01);
        send(Event::Released(button), &mut panel);
        send(Event::Moved(Point::new(middle + 9.0, 90.0)), &mut panel);
        let [Action::Media(MediaCommand::Seek { position })] = panel.actions[..] else {
            panic!("{:?}", panel.actions);
        };
        assert!((position - 100.0).abs() < 1.0, "{position}");
    }

    #[test]
    fn jump_buttons_stay_inside_the_track() {
        let (mut state, mut panel) = playing();
        state.settings.player.seek_buttons = true;
        state.settings.player.seek_seconds = 60;
        let (middle, mut bench) = (middle(&state), Bench::new(500, 112));
        let mut jump = |x: f32| {
            bench.click(x, HEIGHT - 16.0, |ui| draw(ui, AREA, &state, &mut panel));
            panel.actions.pop()
        };
        let seek = |position| Some(Action::Media(MediaCommand::Seek { position }));
        let gap = jump_gap();
        assert_eq!(jump(middle - gap), seek(0.0));
        assert_eq!(jump(middle + gap), seek(110.0));
    }

    #[test]
    fn jump_buttons_work_without_a_length_that_makes_sense() {
        for length in [None, Some(0.0), Some(-1.0)] {
            let (mut state, mut panel) = playing();
            state.settings.player.seek_buttons = true;
            state.settings.player.seek_seconds = 60;
            state.media.duration = length;
            let (middle, mut bench) = (middle(&state), Bench::new(500, 112));
            let elapsed = state.media.elapsed_at(state.unix).unwrap();
            bench.click(middle + jump_gap(), HEIGHT - 16.0, |ui| {
                draw(ui, AREA, &state, &mut panel);
            });
            let position = elapsed + 60.0;
            let seek = Action::Media(MediaCommand::Seek { position });
            assert_eq!(panel.actions.pop(), Some(seek), "{length:?}");
        }
    }

    /// The distance between two of five buttons.
    fn jump_gap() -> f32 {
        (500.0_f32 - 136.0 - HEIGHT - 18.0).min(5.0 * 54.0) / 5.0
    }
}
