//! Icons that glide when they get another place, because there is room for more or fewer.

use super::Row;
use crate::{
    Ui, View,
    motion::{FRAME, Tween},
};
use oriel_draw::Rect;

/// How long that takes, in seconds.
const SECONDS: f32 = 0.26;

/// An icon in the row: one of a page, or "…" for those that have none.
pub(super) type Mark = Option<View>;

/// Where everything in the row was when it was painted last.
#[derive(Default)]
pub(crate) struct Glides {
    /// The number of that frame.
    frame: Option<u32>,
    /// How the icons were spread over the two sides of a notch.
    spread: (usize, usize),
    icons: Vec<Glide>,
    /// The icon that the light is behind, and how far it is from there.
    pub(super) lit: Option<(Mark, Tween)>,
}

struct Glide {
    mark: Mark,
    /// Its number in the row.
    at: usize,
    /// Whether it goes along with the right edge of the row, or else with the left one.
    right: bool,
    /// How far its place is from that edge.
    along: f32,
    /// How far it is from its place.
    aside: Tween,
}

impl Glide {
    fn x(&self, area: Rect, now: f64) -> f32 {
        let edge = if self.right { area.right() } else { area.x };
        edge + self.along + self.aside.at(now)
    }
}

impl Glides {
    /// Takes in which icons there are, and which of them has the light. They are where they
    /// were, and glide to their places from now on.
    pub(super) fn follow(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        row: &Row,
        marks: &[Mark],
        lit: Option<Mark>,
    ) {
        if !ui.is_painting() {
            return;
        }
        let (now, frame) = (ui.now(), ui.memory.frame);
        if self.frame.map(|last| last.wrapping_add(1)) != Some(frame) {
            // The row has just appeared.
            *self = Self::default();
        }
        self.frame = Some(frame);
        let seconds = SECONDS * ui.look.pace;
        let glide = |from: f32| {
            let mut aside = Tween::resting(from);
            aside.go(0.0, seconds, now);
            aside
        };
        let light = self.light(area, now);
        let spread = (row.places.len(), row.first);
        let other = std::mem::replace(&mut self.spread, spread) != spread;
        for (at, (mark, place)) in marks.iter().zip(&row.places).enumerate() {
            let (x, right) = (place.center().x, at >= row.first);
            let along = x - if right { area.right() } else { area.x };
            let known = self.icons.iter_mut().find(|icon| icon.mark == *mark);
            let aside = known.as_ref().map_or(Tween::default(), |icon| {
                if other || icon.at != at {
                    glide(icon.x(area, now) - x)
                } else {
                    icon.aside
                }
            });
            let icon = Glide {
                mark: *mark,
                at,
                right,
                along,
                aside,
            };
            match known {
                Some(known) => *known = icon,
                None => self.icons.push(icon),
            }
        }
        // Without an icon to be behind, the light fades where it is.
        if let Some((mark, x)) = lit.and_then(|mark| Some((mark, self.x(mark, area, now)?))) {
            let aside = match (self.lit, light) {
                (Some((on, aside)), _) if on == mark => aside,
                (_, Some(before)) => glide(before - x),
                _ => Tween::default(),
            };
            self.lit = Some((mark, aside));
        }
        let asides = self.icons.iter().map(|icon| icon.aside);
        let mut asides = asides.chain(self.lit.map(|(_, aside)| aside));
        if !asides.all(|aside| aside.is_done(now)) {
            ui.redraw_at(now + FRAME, area);
        }
    }

    /// The middle of an icon that is in the row, or was there a moment ago.
    pub(super) fn x(&self, mark: Mark, area: Rect, now: f64) -> Option<f32> {
        let icon = self.icons.iter().find(|icon| icon.mark == mark)?;
        Some(icon.x(area, now))
    }

    /// How far an icon is from its place.
    pub(super) fn aside(&self, mark: Mark, now: f64) -> f32 {
        let icon = self.icons.iter().find(|icon| icon.mark == mark);
        icon.map_or(0.0, |icon| icon.aside.at(now))
    }

    /// The middle of the light. It is behind its icon, wherever that is, or on its way there.
    pub(super) fn light(&self, area: Rect, now: f64) -> Option<f32> {
        let (mark, aside) = self.lit?;
        Some(self.x(mark, area, now)? + aside.at(now))
    }

    /// Lets go of an icon that nobody sees any more.
    pub(super) fn forget(&mut self, mark: Mark) {
        self.icons.retain(|icon| icon.mark != mark);
    }
}
