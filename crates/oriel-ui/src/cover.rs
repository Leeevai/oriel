//! Drawing the artwork of what is playing.

use crate::{Cover, State, Ui, motion::FRAME};
use oriel_core::settings::ArtworkShape;
use oriel_draw::{Color, Icon, Rect, Shape};
use std::sync::Arc;

/// How long one cover turns into the next, in seconds.
const CHANGE: f64 = 0.35;

/// The covers between which the drawing changes.
#[derive(Default)]
pub(crate) struct Covers {
    current: Option<Arc<Cover>>,
    last: Option<Arc<Cover>>,
    since: f64,
}

impl Covers {
    /// Notices a new cover.
    pub fn follow(&mut self, state: &State, now: f64) {
        let same = match (&self.current, &state.cover) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.last = std::mem::replace(&mut self.current, state.cover.clone());
            self.since = now;
        }
    }

    /// How far the change went, from 0 to 1. The last cover is let go at the end.
    fn progress(&mut self, now: f64, pace: f32) -> f32 {
        let seconds = CHANGE * f64::from(pace);
        let share = if seconds > 0.0 {
            (now - self.since) / seconds
        } else {
            1.0
        };
        if share >= 1.0 {
            self.last = None;
        }
        share.clamp(0.0, 1.0) as f32
    }
}

fn radius(area: Rect, state: &State) -> f32 {
    match state.settings.player.artwork_shape {
        ArtworkShape::Rounded => area.w * 0.14,
        ArtworkShape::Square => 0.0,
        ArtworkShape::Circle => area.w / 2.0,
    }
}

/// A line around large artwork that is hardly to be seen. Without it, a black
/// cover has no edge on a black panel.
fn edge(ui: &mut Ui, area: Rect, radius: f32) {
    let large = ((area.w - 40.0) / 40.0).clamp(0.0, 1.0);
    if large > 0.0 {
        let shape = Shape::Rounded(area, radius.into());
        let color = ui.look.text.faded(0.1 * large);
        ui.canvas.outline(shape, 0.5, color);
    }
}

/// Draws the artwork while it moves and grows.
pub(crate) fn carry(ui: &mut Ui, area: Rect, state: &State, covers: &Covers) {
    let radius = radius(area, state);
    ui.exactly(|ui| {
        match &covers.current {
            Some(cover) => ui.canvas.growing_picture(area, radius, &cover.picture),
            None => placeholder(ui, area, radius),
        }
        edge(ui, area, radius);
    });
}

/// Draws the artwork, or a sign that there is none.
pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, covers: &mut Covers) {
    let radius = radius(area, state);
    let glow = state.settings.player.artwork_glow / 100.0;
    if area.w > 40.0 && glow > 0.0 && ui.is_painting() {
        let accent = state.cover.as_ref().and_then(|cover| cover.accent());
        let color = accent.unwrap_or(Color::BLACK).faded(glow * 0.8);
        ui.canvas
            .shadow(Shape::Rounded(area, radius.into()), 14.0, color);
    }
    let (now, pace) = (ui.now(), ui.look.pace);
    let progress = covers.progress(now, pace);
    let mut show = |cover: &Option<Arc<Cover>>| match cover {
        Some(cover) => ui.canvas.picture(area, radius, &cover.picture),
        None => placeholder(ui, area, radius),
    };
    if progress < 1.0 {
        show(&covers.last);
        ui.faded(progress, |ui| match &covers.current {
            Some(cover) => ui.canvas.picture(area, radius, &cover.picture),
            None => placeholder(ui, area, radius),
        });
        ui.redraw_at(now + FRAME, area);
    } else {
        show(&covers.current);
    }
    edge(ui, area, radius);
}

fn placeholder(ui: &mut Ui, area: Rect, radius: f32) {
    let look = ui.look;
    ui.canvas
        .rounded(area, radius, look.background.mix(look.text, 0.12));
    let size = area.w * 0.42;
    ui.canvas.icon(
        area.centered(size, size),
        Icon::MusicNote,
        look.icons,
        look.dim,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::{Picture, Pixmap, Size};

    fn cover(color: u32) -> Option<Arc<Cover>> {
        let picture = Picture::new(Pixmap::from_pixels(2, 2, vec![color; 4]));
        Some(Arc::new(Cover {
            ambient: picture.ambient(),
            picture,
            accents: Vec::new(),
        }))
    }

    #[test]
    fn a_new_cover_comes_in_gently() {
        let screen = Screen {
            size: Size { w: 90.0, h: 90.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let (mut covers, mut bench) = (Covers::default(), Bench::new(40, 40));
        let area = Rect::new(0.0, 0.0, 40.0, 40.0);
        let mut red = |state: &State, seconds: f64| {
            bench.now += seconds;
            covers.follow(state, bench.now);
            bench.target.clear(bench.target.bounds());
            bench.paint(|ui| draw(ui, area, state, &mut covers));
            (
                bench.target.row(20)[20] >> 16 & 0xFF,
                bench.memory.wakes.is_empty(),
            )
        };
        state.cover = cover(0xFFFF_0000);
        red(&state, 0.0);
        assert_eq!(red(&state, 9.0), (255, true));
        state.cover = cover(0xFF00_0000);
        red(&state, 9.0);
        let (halfway, rests) = red(&state, CHANGE / 2.0);
        assert!((100..160).contains(&halfway) && !rests, "{halfway}");
        assert_eq!(red(&state, CHANGE), (0, true));
    }
}
