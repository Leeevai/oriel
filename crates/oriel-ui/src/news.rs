//! Short notices below the closed shape.

use crate::{Id, Place, State, Ui, closed, glance::Glances, panel::Panel};
use oriel_core::{
    format,
    settings::Page,
    sound::Sound,
    stats::BatteryState,
    timers::{Over, Phase, Plan},
};
use oriel_draw::{Align, Color, Icon, Rect, Size};

/// Something worth a short look.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Another track is playing.
    Track,
    /// The computer was plugged in or unplugged.
    Power,
    /// Little is left in the battery.
    LowBattery,
    /// It is louder or quieter, or it was muted.
    Volume,
    /// The sound comes from another device.
    Speakers,
    /// This was copied.
    Copied(String),
    /// A countdown, a round or a break is over.
    Timer(Over),
    /// Something in a calendar begins soon.
    Event {
        /// What it is called.
        title: String,
        /// How many minutes are left.
        minutes: u32,
        /// Whether it is a call.
        call: bool,
    },
    /// Nothing was counted for a while, but there is a goal.
    Goal {
        /// What is counted.
        name: String,
        /// How much was counted, and what the goal is.
        progress: String,
    },
}

impl News {
    /// The page that has more about it.
    pub(crate) fn page(&self) -> Option<Page> {
        match self {
            Self::Track => Some(Page::Home),
            Self::Power | Self::Volume | Self::Speakers => None,
            Self::LowBattery => Some(Page::Stats),
            Self::Copied(_) => Some(Page::Clipboard),
            Self::Timer(_) => Some(Page::Timers),
            Self::Event { .. } => Some(Page::Calendar),
            Self::Goal { .. } => Some(Page::Counters),
        }
    }
}

const HEIGHT: f32 = 32.0;
const WIDTH: f32 = 280.0;

/// The size of the closed shape with a notice below, and how far its middle is beside that
/// of an empty one.
pub(crate) fn size(state: &State, place: &Place, glances: &Glances) -> (Size, f32) {
    let (closed, aside) = closed::size(state, place, glances);
    // Each side only grows as far as the notice needs it.
    let left = (closed.w / 2.0 - aside).max(WIDTH / 2.0);
    let right = (closed.w / 2.0 + aside).max(WIDTH / 2.0);
    let size = Size {
        w: left + right,
        h: closed.h.max(place.idle.h) + HEIGHT,
    };
    (size, (right - left) / 2.0)
}

/// Draws the notice in the lower part of `body`, which grows to show it.
pub(crate) fn draw(ui: &mut Ui, body: Rect, state: &State, panel: &mut Panel) {
    let Some(news) = &panel.news else {
        return;
    };
    let top = body.y + panel.place.idle.h;
    let row = Rect {
        y: top - 2.0,
        h: HEIGHT,
        ..body
    }
    .inset_xy(18.0, 0.0);
    match news {
        News::Track => {
            let media = &state.media;
            let accent = ui.look.accent;
            line(
                ui,
                row,
                (Icon::MusicNotes, accent),
                &media.title,
                &media.artist,
            );
        }
        News::Power => {
            let Some(battery) = &state.battery else {
                return;
            };
            let look = ui.look;
            let percent = format!("{:.0}%", battery.percent);
            let (icon, title) = match battery.state {
                BatteryState::Charging => ((Icon::BatteryCharging, look.good), "Charging"),
                BatteryState::Waiting => ((Icon::BatteryCharging, look.good), "Plugged in"),
                BatteryState::Full => ((Icon::BatteryFull, look.good), "Charged"),
                _ if battery.percent <= 20.0 => ((Icon::BatteryLow, look.bad), "On battery"),
                _ => ((Icon::BatteryMedium, look.text), "On battery"),
            };
            line(ui, row, icon, title, &percent);
        }
        News::LowBattery => {
            let Some(battery) = &state.battery else {
                return;
            };
            let look = ui.look;
            let very = battery.percent.round() <= state.settings.panel.very_low_battery as f32;
            let color = if very { look.bad } else { look.warning };
            let percent = format!("{:.0}%", battery.percent);
            let left = battery.time_to_empty.map(format::span);
            let longer = left.map(|left| {
                [
                    format!("{percent}, {left} left"),
                    format!("{percent}, {left}"),
                ]
            });
            // Large text has no room for all of it.
            let mut fitting = longer.into_iter().flatten().filter(|more| {
                let [title, more] = widths(ui, "Low battery", more);
                ICON + title + GAP + more <= row.w
            });
            let more = fitting.next().unwrap_or(percent);
            line(ui, row, (Icon::BatteryLow, color), "Low battery", &more);
        }
        News::Volume => volume(ui, row, &state.sound),
        News::Speakers => {
            let sound = &state.sound;
            let icon = if sound.is_worn() {
                Icon::Headphones
            } else {
                Icon::SpeakerHigh
            };
            let more = match sound.percent() {
                _ if sound.muted => "Muted".into(),
                Some(percent) => format!("{percent}%"),
                None => String::new(),
            };
            let accent = ui.look.accent;
            line(ui, row, (icon, accent), &sound.device, &more);
        }
        News::Copied(text) => {
            let accent = ui.look.accent;
            line(ui, row, (Icon::CopySimple, accent), "Copied", text);
        }
        News::Timer(over) => {
            let look = ui.look;
            let plan = Plan::new(&state.settings.timers);
            let (icon, title, more) = match over {
                Over::Countdown { name, length } => {
                    let title = if name.is_empty() { "Time is up" } else { name };
                    let more = format!("after {}", format::length(*length));
                    ((Icon::BellRinging, look.warning), title, more)
                }
                Over::Phase { next, .. } => {
                    let more = format::length(plan.length(*next));
                    let (icon, title) = match next {
                        Phase::Work => ((Icon::Brain, look.accent), "Back to work"),
                        Phase::Pause => ((Icon::Coffee, look.good), "Time for a break"),
                        Phase::LongPause => ((Icon::Coffee, look.good), "Time for a long break"),
                    };
                    (icon, title, more)
                }
            };
            line(ui, row, icon, title, &more);
        }
        News::Event {
            title,
            minutes,
            call,
        } => {
            let icon = if *call {
                Icon::VideoCamera
            } else {
                Icon::CalendarBlank
            };
            let title = if title.is_empty() {
                "Something begins"
            } else {
                title
            };
            let more = match minutes {
                0 => "now".into(),
                minutes => format!("in {minutes} min"),
            };
            let accent = ui.look.accent;
            line(ui, row, (icon, accent), title, &more);
        }
        News::Goal { name, progress } => {
            let accent = ui.look.accent;
            line(ui, row, (Icon::Target, accent), name, progress);
        }
    }
}

/// A bar that says how loud it is.
fn volume(ui: &mut Ui, area: Rect, sound: &Sound) {
    let look = ui.look;
    let percent = sound.percent().filter(|_| !sound.muted);
    let icon = match percent {
        _ if sound.muted => Icon::SpeakerSlash,
        Some(0) => Icon::SpeakerSlash,
        Some(1..50) => Icon::SpeakerLow,
        _ => Icon::SpeakerHigh,
    };
    if sound.volume.is_none() {
        let title = if sound.muted { "Muted" } else { "Sound on" };
        return line(ui, area, (icon, look.accent), title, &sound.device);
    }
    let text = percent.map_or("Muted".into(), |percent| format!("{percent}%"));
    // The bar stays where it is, whatever stands beside it.
    let room = ["Muted", "100%"].map(|text| widths(ui, text, "")[0]);
    let room = room[0].max(room[1]);
    let bar = (area.w - ICON - GAP - room).clamp(0.0, 150.0);
    let mut row = area.centered(ICON + bar + GAP + room, area.h);
    ui.canvas.icon(
        row.cut_left(15.0).centered(15.0, 15.0),
        icon,
        look.icons,
        look.accent,
    );
    row.cut_left(9.0);
    let bar = row.cut_left(bar);
    let bar = bar.centered(bar.w, 5.0);
    let share = (percent.unwrap_or(0) as f32 / 100.0).min(1.0);
    let share = ui.ease_along(Id::new("volume"), share, share, 0.16, bar, bar.w);
    ui.meter(bar, share, look.accent);
    ui.describe_text("Volume", bar);
    row.cut_left(GAP);
    ui.text(row, &text, &look.bold(12.5).align(Align::Right));
}

/// What a line needs for its icon.
const ICON: f32 = 24.0;
/// What is between the two parts of its text.
const GAP: f32 = 7.0;

/// How wide the two parts of a line are.
fn widths(ui: &mut Ui, title: &str, more: &str) -> [f32; 2] {
    let (bold, dim) = (ui.look.bold(12.5), ui.look.dim(12.5));
    [(title, bold), (more, dim)]
        .map(|(text, style)| ui.canvas.measure(text, &style, f32::MAX).w.ceil() + 1.0)
}

/// An icon, something important, and something less important, in the middle.
fn line(ui: &mut Ui, area: Rect, (icon, color): (Icon, Color), title: &str, more: &str) {
    let look = ui.look;
    let (bold, dim) = (look.bold(12.5), look.dim(12.5));
    let room = area.w - ICON;
    let [title_width, more_width] = widths(ui, title, more);
    let gap = if more.is_empty() { 0.0 } else { GAP };
    // What is important gets its room first.
    let title_width = title_width.min(if more.is_empty() { room } else { room * 0.7 });
    let more_width = more_width.min(room - title_width - gap);
    let mut row = area.centered(ICON + title_width + gap + more_width, area.h);
    ui.canvas.icon(
        row.cut_left(15.0).centered(15.0, 15.0),
        icon,
        look.icons,
        color,
    );
    row.cut_left(9.0);
    ui.text(row.cut_left(title_width), title, &bold);
    row.cut_left(gap);
    ui.text(row, more, &dim.align(Align::Left));
}
