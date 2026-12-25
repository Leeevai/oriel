//! Drawing the artwork of what is playing.

use crate::{Cover, State, Ui};
use oriel_core::settings::{ArtworkShape, Idle};
use oriel_draw::{Color, Icon, Rect, Shape};
use std::sync::Arc;

/// How long one cover turns into the next, in seconds.
const CHANGE: f64 = 0.35;
/// A cover that comes this soon after the music began was there from the start.
const SOON: f64 = 0.1;

/// The covers between which everything changes that has their colours.
pub(crate) struct Covers {
    current: Option<Arc<Cover>>,
    last: Option<Arc<Cover>>,
    since: f64,
    share: f32,
    /// Whether there is artwork to show at all, and since when.
    there: bool,
    began: f64,
    /// Whether nothing was there before the current one.
    comes: bool,
    /// How much there is of the current one where the artwork is.
    mixed: f32,
}

impl Default for Covers {
    fn default() -> Self {
        Self {
            current: None,
            last: None,
            since: f64::NEG_INFINITY,
            share: 1.0,
            there: false,
            began: f64::NEG_INFINITY,
            comes: false,
            mixed: 1.0,
        }
    }
}

impl Covers {
    /// Takes in which cover there is now. Returns whether it is another one.
    pub fn follow(&mut self, state: &State, now: f64, pace: f32) -> bool {
        let same = match (&self.current, &state.cover) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (None, None) => true,
            _ => false,
        };
        let there = state.media.has_content() || state.settings.player.idle == Idle::Player;
        if there && !self.there {
            self.began = now;
        }
        self.there = there;
        if !same {
            self.last = std::mem::replace(&mut self.current, state.cover.clone());
            self.since = now;
            self.comes = there && now - self.began < SOON;
        }
        let seconds = CHANGE * f64::from(pace);
        self.share = if seconds > 0.0 {
            ((now - self.since) / seconds).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        if self.share >= 1.0 {
            self.last = None;
        }
        // Nothing takes the place of one that goes.
        self.mixed = match &self.current {
            None if !there => 0.0,
            _ if self.comes => 1.0,
            _ => self.share,
        };
        !same
    }

    /// How far the change to the current one went, from 0 to 1.
    pub fn share(&self) -> f32 {
        self.share
    }

    /// Whether nothing was there before the current one.
    pub fn comes(&self) -> bool {
        self.comes
    }

    /// The one that comes or is there, and the one that goes.
    pub fn both(&self) -> [Option<&Cover>; 2] {
        [self.current.as_deref(), self.last.as_deref()]
    }
}

/// How round the corners of the artwork are.
pub(crate) fn radius(area: Rect, state: &State) -> f32 {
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
        show(ui, covers, |ui, cover| match cover {
            Some(cover) => ui.canvas.growing_picture(area, radius, &cover.picture),
            None => placeholder(ui, area, radius),
        });
        edge(ui, area, radius);
    });
}

/// Draws the last cover and the current one above it, as much as there is of them.
fn show(ui: &mut Ui, covers: &Covers, one: impl Fn(&mut Ui, Option<&Cover>)) {
    let [new, last] = covers.both();
    if covers.mixed < 1.0 {
        one(ui, last);
    }
    if covers.mixed > 0.0 {
        ui.faded(covers.mixed, |ui| one(ui, new));
    }
}

/// Draws the artwork, or a sign that there is none.
pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, covers: &Covers) {
    let radius = radius(area, state);
    let glow = state.settings.player.artwork_glow / 100.0;
    if area.w > 40.0 && glow > 0.0 && ui.is_painting() {
        let color = |cover: Option<&Cover>| {
            let accent = cover.and_then(Cover::accent);
            accent.unwrap_or(Color::BLACK)
        };
        let [new, last] = covers.both().map(color);
        let shape = Shape::Rounded(area, radius.into());
        let color = last.mix(new, covers.mixed).faded(glow * 0.8);
        ui.canvas.shadow(shape, 14.0, color);
    }
    show(ui, covers, |ui, cover| match cover {
        Some(cover) => ui.canvas.picture(area, radius, &cover.picture),
        None => placeholder(ui, area, radius),
    });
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
    use oriel_core::{media::MediaState, settings::Settings};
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
            covers.follow(state, bench.now, bench.look.pace);
            bench.target.clear(bench.target.bounds());
            bench.paint(|ui| draw(ui, area, state, &covers));
            (bench.target.row(20)[20] >> 16 & 0xFF, covers.share)
        };
        // The first one is there at once, unless it comes late.
        state.media = MediaState {
            available: true,
            title: "Song".into(),
            ..MediaState::default()
        };
        state.cover = cover(0xFFFF_0000);
        assert_eq!(red(&state, 0.0), (255, 0.0));
        assert_eq!(red(&state, 9.0), (255, 1.0));
        state.cover = cover(0xFF00_0000);
        red(&state, 9.0);
        let (halfway, share) = red(&state, CHANGE / 2.0);
        assert!((100..160).contains(&halfway) && share < 1.0, "{halfway}");
        assert_eq!(red(&state, CHANGE), (0, 1.0));
        // Once nothing plays any more, the last one stays as long as it can be seen.
        state.cover = cover(0xFFFF_0000);
        red(&state, 9.0);
        red(&state, 9.0);
        (state.cover, state.media) = Default::default();
        red(&state, 9.0);
        assert_eq!(red(&state, CHANGE / 2.0).0, 255);
    }
}
