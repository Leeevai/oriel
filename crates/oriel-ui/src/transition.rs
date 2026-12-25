//! How the panel comes and goes.

use crate::motion::{Spring, Tween};
use oriel_core::settings::Motion;
use oriel_draw::{Rect, Size};

/// How far a spring moves from the closed shape to the open panel. It is about as many
/// units as the edges do, so that it is over when nobody can see them move any more.
const WAY: f32 = 400.0;

/// The seconds that one swing of a spring takes, and how soon it settles.
type Springs = (f32, f32);

/// What pulls the edges of the panel, unless nothing should move.
pub(crate) fn springs(motion: Motion, pace: f32) -> Option<Springs> {
    let (period, damping) = match motion {
        Motion::Smooth => (0.34, 1.0),
        Motion::Snappy => (0.22, 1.0),
        Motion::Bouncy => (0.42, 0.7),
        Motion::Off => return None,
    };
    (pace > 0.0).then_some((period * pace, damping))
}

/// A size that is pulled to another one by springs, and how far its middle is beside the
/// usual one.
pub(crate) struct Extent {
    width: Spring,
    height: Spring,
    aside: Spring,
}

impl Extent {
    pub fn resting(size: Size, aside: f32) -> Self {
        Self {
            width: Spring::resting(size.w),
            height: Spring::resting(size.h),
            aside: Spring::resting(aside),
        }
    }

    pub fn at(&self, now: f64) -> (Size, f32) {
        let size = Size {
            w: self.width.at(now).max(1.0),
            h: self.height.at(now).max(1.0),
        };
        (size, self.aside.at(now))
    }

    pub fn target(&self) -> (Size, f32) {
        let size = Size {
            w: self.width.target(),
            h: self.height.target(),
        };
        (size, self.aside.target())
    }

    /// Goes to another size, without springs at once. Returns whether that can be seen.
    pub fn aim(&mut self, to: (Size, f32), springs: Option<Springs>, now: f64) -> bool {
        if self.target() == to {
            return false;
        }
        let (size, aside) = to;
        let (period, damping) = springs.unwrap_or((0.0, 1.0));
        self.width.pull(size.w, period, damping, now);
        self.height.pull(size.h, period, damping, now);
        self.aside.pull(aside, period, damping, now);
        springs.is_some()
    }

    pub fn is_done(&self, now: f64) -> bool {
        let springs = [&self.width, &self.height, &self.aside];
        springs.iter().all(|spring| spring.is_done(now))
    }
}

/// How far the panel is on its way between closed and open. It can turn at any time, and
/// then it goes back from where it is, with the speed that it has.
pub(crate) struct Passage {
    /// 0 while it is closed, and `WAY` while it is open.
    way: Spring,
    /// How much there is of what the open panel shows, from 0 to 1.
    shown: Tween,
}

impl Default for Passage {
    fn default() -> Self {
        Self {
            way: Spring::resting(0.0),
            shown: Tween::default(),
        }
    }
}

impl Passage {
    /// Whether it leads to the open panel.
    pub fn opens(&self) -> bool {
        self.way.target() > 0.0
    }

    pub fn is_done(&self, now: f64) -> bool {
        self.way.is_done(now) && self.shown.is_done(now)
    }

    /// Goes to the open panel, or back to the closed shape.
    pub fn go(&mut self, open: bool, springs: Option<Springs>, pace: f32, now: f64) {
        let (period, damping) = springs.unwrap_or((0.0, 1.0));
        let (way, shown, seconds) = if open {
            (WAY, 1.0, 0.26)
        } else {
            (0.0, 0.0, 0.14)
        };
        self.way.pull(way, period, damping, now);
        self.shown.go(shown, seconds * pace, now);
    }

    /// How far it is, from 0 to 1. A loose spring also goes a little further.
    pub fn share(&self, now: f64) -> f32 {
        self.way.at(now) / WAY
    }

    /// How much there is of what the open panel shows, from 0 to 1.
    pub fn shown(&self, now: f64) -> f32 {
        self.shown.at(now)
    }

    /// The shape between the closed one and the open panel.
    pub fn body(&self, closed: Rect, open: Rect, now: f64) -> Rect {
        let share = self.share(now);
        if share == 1.0 {
            return open;
        }
        let body = closed.mix(open, share);
        Rect {
            w: body.w.max(1.0),
            h: body.h.max(1.0),
            ..body
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRINGS: Option<Springs> = Some((0.34, 1.0));
    const CLOSED: Rect = Rect::new(400.0, 0.0, 200.0, 30.0);
    const OPEN: Rect = Rect::new(230.0, 0.0, 540.0, 210.0);

    #[test]
    fn it_goes_from_one_shape_to_the_other() {
        let mut passage = Passage::default();
        assert_eq!(passage.body(CLOSED, OPEN, 5.0), CLOSED);
        passage.go(true, SPRINGS, 1.0, 5.0);
        let mut last = CLOSED;
        for frame in 0..60 {
            let now = 5.0 + f64::from(frame) / 60.0;
            let body = passage.body(CLOSED, OPEN, now);
            assert!(body.encloses(last), "it only grows");
            last = body;
        }
        assert!(passage.is_done(6.0) && passage.opens());
        assert_eq!(passage.body(CLOSED, OPEN, 6.0), OPEN);
    }

    #[test]
    fn it_turns_without_a_jump() {
        let mut passage = Passage::default();
        passage.go(true, SPRINGS, 1.0, 0.0);
        let at = |passage: &Passage, now: f64| (passage.share(now), passage.shown(now));
        let before = at(&passage, 0.1);
        let speed = passage.share(0.1) - passage.share(0.099);
        passage.go(false, SPRINGS, 1.0, 0.1);
        assert_eq!(at(&passage, 0.1), before);
        let after = passage.share(0.101) - passage.share(0.1);
        assert!((speed - after).abs() < 0.001, "{speed}, {after}");
        assert_eq!(at(&passage, 2.0), (0.0, 0.0));
    }

    #[test]
    fn without_time_it_is_there_at_once() {
        let mut passage = Passage::default();
        passage.go(true, springs(Motion::Off, 0.0), 0.0, 3.0);
        assert!(passage.is_done(3.0));
        assert_eq!(passage.body(CLOSED, OPEN, 3.0), OPEN);
    }
}
