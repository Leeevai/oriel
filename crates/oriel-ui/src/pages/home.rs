//! What is playing, with a few numbers beside it.

use crate::{Action, Id, Pointer, State, Ui, cover, panel::Panel};
use oriel_core::{format, media::MediaCommand, settings::EndTime};
use oriel_draw::{Align, Icon, IconStyle, Paint, Rect};

pub(crate) const HEIGHT: f32 = 112.0;

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let mut rest = area;
    if state.settings.player.enabled {
        let place = rest.cut_left(HEIGHT.min(area.h)).centered(HEIGHT, HEIGHT);
        let id = Id::new("artwork");
        let response = ui.interact(id, place);
        // It gives way a little under the finger.
        let pressed = ui.ease_bool(id, response.held && response.hovered, place);
        let shown = place.inset(pressed * 2.0);
        cover::draw(ui, shown, state);
        if state.media.has_content() {
            ui.point_with(&response, Pointer::Hand);
            ui.tip(&response, place, &format!("Show {}", player_name(state)));
            if response.clicked {
                panel.actions.push(Action::ShowPlayer);
            }
        }
        rest.cut_left(18.0);
    }
    if state.settings.player.enabled && rest.w > 60.0 {
        player(ui, rest.centered(rest.w, HEIGHT), state, panel);
    }
}

fn player_name(state: &State) -> &str {
    let name = state.media.app_name.as_str();
    if name.is_empty() { "the player" } else { name }
}

/// The title, and everything to control the player with.
fn player(ui: &mut Ui, mut area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    let media = &state.media;
    let (title, artist) = if media.has_content() {
        (media.title.as_str(), media.artist.as_str())
    } else {
        ("Nothing is playing", "Play something in any app")
    };
    let title_style = look.bold(15.0).align(Align::Center);
    let artist_style = look.dim(12.5).align(Align::Center);
    let row = area.cut_top(24.0);
    ui.text(row, title, &title_style);
    ui.text(area.cut_top(18.0), artist, &artist_style);
    buttons(ui, area.cut_bottom(32.0), state, panel);
    position(ui, area.centered(area.w, 16.0), state, panel);
}

/// Previous, play or pause, and next.
fn buttons(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let playing = state.media.playing;
    let play = if playing {
        (Icon::Pause, "Pause")
    } else {
        (Icon::Play, "Play")
    };
    let buttons = [
        (Icon::SkipBack, 19.0, "Previous", MediaCommand::Previous),
        (play.0, 25.0, play.1, MediaCommand::Toggle),
        (Icon::SkipForward, 19.0, "Next", MediaCommand::Next),
    ];
    let gap = (area.w / buttons.len() as f32).min(54.0);
    let row = area.centered(gap * buttons.len() as f32, area.h);
    let places = row.columns(buttons.len(), 0.0);
    for ((icon, size, name, command), place) in buttons.into_iter().zip(places) {
        let id = Id::new(("player", name));
        let response = ui.tile(id, place.centered(area.h, area.h), area.h / 2.0);
        ui.point_with(&response, Pointer::Hand);
        ui.tip(&response, place, name);
        let size = if response.held { size * 0.9 } else { size };
        let color = ui.look.text;
        ui.canvas
            .icon(place.centered(size, size), icon, IconStyle::Filled, color);
        if response.clicked {
            panel.actions.push(Action::Media(command));
        }
    }
}

/// Where in the track it is.
fn position(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let media = &state.media;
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
    let style = ui.look.dim(10.5).digits();
    let long = duration >= 3600.0;
    let side = ui
        .canvas
        .measure(if long { "−0:00:00" } else { "−00:00" }, &style, area.w)
        .w
        + 6.0;
    let mut bar = area;
    let (left, right) = (bar.cut_left(side), bar.cut_right(side));
    ui.text(left, &format::duration(elapsed), &style);
    let end = match state.settings.player.end_time {
        EndTime::Remaining => format!("−{}", format::duration(duration - elapsed.floor())),
        EndTime::Total => format::duration(duration),
    };
    ui.text(right, &end, &style.align(Align::Right));
    let share = (elapsed / duration).clamp(0.0, 1.0) as f32;
    let id = Id::new("position");
    let response = ui.interact(id, bar);
    ui.point_with(&response, Pointer::Hand);
    if let Some(at) = response.drag {
        panel.local.seeking = Some(((at.x - bar.x) / bar.w).clamp(0.0, 1.0));
    }
    let hovered = response.hovered || response.held;
    if !response.held || response.clicked {
        // Letting go anywhere counts, also next to the bar.
        if let Some(share) = panel.local.seeking.take() {
            let position = f64::from(share) * duration;
            panel
                .actions
                .push(Action::Media(MediaCommand::Seek { position }));
        }
    }
    let lit = ui.ease_bool(id, hovered, bar);
    progress(ui, bar.centered(bar.w, 5.0 + 2.0 * lit), share, state);
    if media.playing {
        // Paint again when the number of seconds changes.
        let rate = if media.rate > 0.0 { media.rate } else { 1.0 };
        ui.redraw_at(ui.now() + (1.0 - elapsed.fract()) / rate + 0.005, area);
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
    ui.canvas.rounded(area, area.h / 2.0, track);
    if share > 0.0 {
        let played = Rect {
            w: (area.w * share).max(area.h),
            ..area
        };
        ui.canvas.rounded(played, area.h / 2.0, paint(area));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::{media::MediaState, settings::Settings};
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

    /// The middle of what is between the artwork and the numbers.
    fn middle(state: &State) -> f32 {
        let _ = state;
        (HEIGHT + 18.0 + 500.0) / 2.0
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
    fn the_position_follows_the_pointer_and_is_sent_once() {
        use crate::{Button, Event, Modifiers};
        use oriel_draw::Point;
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
}
