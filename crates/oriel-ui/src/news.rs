//! Short notices below the closed shape.

use crate::{Place, State, Ui, closed, panel::Panel};
use oriel_core::stats::BatteryState;
use oriel_draw::{Align, Icon, Rect, Size};

/// Something worth a short look.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Another track is playing.
    Track,
    /// The computer was plugged in or unplugged.
    Power,
    /// This was copied.
    Copied(String),
}

const HEIGHT: f32 = 32.0;

/// The size of the closed shape with a notice below.
pub(crate) fn size(state: &State, place: &Place) -> Size {
    let closed = closed::size(state, place);
    Size {
        w: closed.w.max(280.0),
        h: closed.h.max(place.idle.h) + HEIGHT,
    }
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
            line(ui, row, Icon::MusicNotes, &media.title, &media.artist);
        }
        News::Power => {
            let Some(battery) = &state.battery else {
                return;
            };
            let percent = format!("{:.0}%", battery.percent);
            match battery.state {
                BatteryState::Charging => {
                    line(ui, row, Icon::BatteryCharging, "Charging", &percent);
                }
                BatteryState::Full => line(ui, row, Icon::BatteryFull, "Charged", &percent),
                _ => line(ui, row, Icon::BatteryMedium, "On battery", &percent),
            }
        }
        News::Copied(text) => line(ui, row, Icon::CopySimple, "Copied", text),
    }
}

/// An icon, something important, and something less important, in the middle.
fn line(ui: &mut Ui, area: Rect, icon: Icon, title: &str, more: &str) {
    let look = ui.look;
    let (bold, dim) = (look.bold(12.5), look.dim(12.5));
    let room = area.w - 24.0;
    let title_width = ui.canvas.measure(title, &bold, f32::MAX).w.ceil() + 1.0;
    let more_width = ui.canvas.measure(more, &dim, f32::MAX).w.ceil() + 1.0;
    let gap = if more.is_empty() { 0.0 } else { 7.0 };
    // What is important gets its room first.
    let title_width = title_width.min(if more.is_empty() { room } else { room * 0.7 });
    let more_width = more_width.min(room - title_width - gap);
    let mut row = area.centered(24.0 + title_width + gap + more_width, area.h);
    ui.canvas.icon(
        row.cut_left(15.0).centered(15.0, 15.0),
        icon,
        look.icons,
        look.accent,
    );
    row.cut_left(9.0);
    ui.text(row.cut_left(title_width), title, &bold);
    row.cut_left(gap);
    ui.text(row, more, &dim.align(Align::Left));
}
