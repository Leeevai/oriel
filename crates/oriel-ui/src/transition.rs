//! How the panel comes and goes.

use crate::motion::{Spring, Tween};
use oriel_core::settings::{Closing, Motion, Opening, Turning};
use oriel_draw::{Point, Rect, Size};

/// How far a spring moves from the closed shape to the open panel. It is about as many
/// units as the edges do, so that it is over when nobody can see them move any more.
const WAY: f32 = 400.0;

/// How far the shadow of the panel reaches.
const SHADE: f32 = 30.0;

/// The height at which there is room for the corners and the curves of any panel.
const LEAST: f32 = 96.0;

/// What pulls the edges of the panel.
#[derive(Clone, Copy)]
pub(crate) struct Springs {
    /// The seconds that one swing takes.
    period: f32,
    /// How soon they settle.
    damping: f32,
    /// How much longer everything takes than usual.
    pub pace: f32,
}

impl Springs {
    /// The ones that somebody chose, unless nothing should move.
    pub fn new(motion: Motion, pace: f32) -> Option<Self> {
        let (period, damping) = match motion {
            Motion::Smooth => (0.34, 1.0),
            Motion::Snappy => (0.22, 1.0),
            Motion::Bouncy => (0.42, 0.7),
            Motion::Off => return None,
        };
        (pace > 0.0).then_some(Self {
            period: period * pace,
            damping,
            pace,
        })
    }

    pub fn pull(springs: Option<Self>, spring: &mut Spring, to: f32, now: f64) {
        let (period, damping) = springs.map_or((0.0, 1.0), |all| (all.period, all.damping));
        spring.pull(to, period, damping, now);
    }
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
        Springs::pull(springs, &mut self.width, size.w, now);
        Springs::pull(springs, &mut self.height, size.h, now);
        Springs::pull(springs, &mut self.aside, aside, now);
        springs.is_some()
    }

    pub fn is_done(&self, now: f64) -> bool {
        let springs = [&self.width, &self.height, &self.aside];
        springs.iter().all(|spring| spring.is_done(now))
    }
}

/// Slow at both ends, from 0 to 1.
pub(crate) fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// How much of the part between two shares is over, slow at both of its ends.
fn part(share: f32, from: f32, to: f32) -> f32 {
    smooth((share - from) / (to - from))
}

/// A way between the closed shape and the open panel. All of them go in both directions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Way {
    /// The shape gets larger, and what is on it goes along with its edges.
    #[default]
    Grow,
    /// The panel comes out of the edge of the screen, in front of the closed shape.
    Slide,
    /// The shape gets larger, and so does everything on it.
    Zoom,
    /// The shape gets as wide as it will be, and then as high.
    Unfold,
    /// The panel appears where it will be.
    Fade,
}

impl Way {
    /// How the panel opens, if that takes any time.
    pub fn opening(chosen: Opening) -> Option<Self> {
        Some(match chosen {
            Opening::Grow => Self::Grow,
            Opening::Drop => Self::Slide,
            Opening::Zoom => Self::Zoom,
            Opening::Unfold => Self::Unfold,
            Opening::Fade => Self::Fade,
            Opening::Off => return None,
        })
    }

    /// How it closes, if that takes any time.
    pub fn closing(chosen: Closing) -> Option<Self> {
        Some(match chosen {
            Closing::Shrink => Self::Grow,
            Closing::Lift => Self::Slide,
            Closing::Zoom => Self::Zoom,
            Closing::Fold => Self::Unfold,
            Closing::Fade => Self::Fade,
            Closing::Off => return None,
        })
    }

    /// How much longer it takes than growing.
    fn time(self) -> f32 {
        match self {
            Self::Grow | Self::Fade => 1.0,
            Self::Slide | Self::Zoom => 1.15,
            // It has two parts.
            Self::Unfold => 1.35,
        }
    }

    /// Whether anything can be seen of it beyond the closed shape.
    fn swings_back(self) -> bool {
        matches!(self, Self::Grow | Self::Zoom)
    }
}

/// The shapes between which the panel moves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ends {
    pub closed: Rect,
    pub open: Rect,
    /// Whether they hang from the edge of the screen.
    pub hangs: bool,
}

/// What can be seen somewhere on the way. All shares are from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    /// The shape.
    pub body: Rect,
    /// How much of the corners, the colours and the shadow of the open panel it has.
    pub open: f32,
    /// How solid it is.
    pub solid: f32,
    /// The closed shape, where that stays as it is, behind the panel.
    pub behind: Option<Rect>,
    /// How much there is of what the closed shape shows.
    pub closed: f32,
    /// How much there is of what the open panel shows.
    pub page: f32,
    /// The area that the light behind everything is for.
    pub light: Rect,
    /// The panel that this is laid out for.
    pub sheet: Rect,
    /// Where the corner of that is, and how large it is.
    pub corner: Point,
    pub size: f32,
    /// How far the artwork is from the closed shape to the page, if it goes there.
    pub carried: Option<f32>,
}

impl Pose {
    /// The closed shape at rest.
    pub fn closed(closed: Rect, open: Rect) -> Self {
        Self {
            body: closed,
            open: 0.0,
            solid: 1.0,
            behind: None,
            closed: 1.0,
            page: 0.0,
            light: closed,
            sheet: open,
            corner: Point::new(open.x, open.y),
            size: 1.0,
            carried: None,
        }
    }

    /// The open panel at rest.
    pub fn open(open: Rect) -> Self {
        Self {
            body: open,
            open: 1.0,
            closed: 0.0,
            page: 1.0,
            light: open,
            ..Self::closed(open, open)
        }
    }

    /// Everything that can be seen of the panel.
    pub fn covers(&self) -> Rect {
        // Above the edge of the screen, there is nothing of it.
        let y = self.body.y.max(0.0);
        let seen = Rect {
            y,
            h: self.body.bottom() - y,
            ..self.body
        };
        self.behind.map_or(seen, |shape| shape.union(seen))
    }
}

/// What can be seen on a `way` between two ends. `share` is how much of it is over, and
/// a loose spring goes a little further. `shown` is quicker, and quicker still on the way
/// back.
fn pose(way: Way, ends: Ends, share: f32, shown: f32) -> Pose {
    let Ends {
        closed,
        open,
        hangs,
    } = ends;
    let rest = Pose::open(open);
    let mix = |from: f32, to: f32, share: f32| from + (to - from) * share;
    match way {
        Way::Grow => {
            let body = larger(closed.mix(open, share));
            Pose {
                body,
                open: shown,
                closed: 1.0 - shown,
                // It comes once there is enough room for it.
                page: shown * part(share, 0.3, 0.9),
                light: body,
                sheet: Rect { h: open.h, ..body },
                corner: Point::new(body.x, body.y),
                carried: Some(smooth(share)),
                ..rest
            }
        }
        Way::Slide => {
            // It goes on until the edge of the screen hides its shadow, too.
            let bottom = open.bottom() - (open.bottom() + SHADE) * (1.0 - share);
            if bottom < 1.0 - SHADE {
                return Pose::closed(closed, open);
            }
            let left = open.bottom() - bottom;
            let mut body = open.shifted(0.0, -left);
            if hangs {
                // Its curves stay at the edge for as long as there is room for them.
                body.h = open.h.min(bottom.max(LEAST));
                body.y = bottom - body.h;
            }
            let covered = part(bottom, closed.bottom(), 2.0 * closed.bottom());
            Pose {
                body,
                behind: Some(within(closed, open, part(bottom, 0.0, closed.bottom()))),
                // Nobody can see that any more.
                closed: 1.0 - covered,
                light: open.shifted(0.0, -left),
                corner: Point::new(open.x, open.y - left),
                ..rest
            }
        }
        Way::Zoom => {
            let body = larger(closed.mix(open, share));
            Pose {
                body,
                open: part(share, 0.0, 0.7),
                closed: 1.0 - part(share, 0.0, 0.4),
                page: part(share, 0.05, 0.6),
                light: body,
                corner: Point::new(body.x, body.y),
                size: body.w / open.w,
                // It hurries, so that it does not cover what is above it.
                carried: Some(part(share, 0.0, 0.75)),
                ..rest
            }
        }
        Way::Unfold => {
            let across = part(share, 0.0, 0.5);
            let down = ((share - 0.3) / 0.7).max(0.0);
            // Slow at first, and as quick as the spring at the end.
            let down = down * down * (2.0 - down);
            Pose {
                body: Rect {
                    x: mix(closed.x, open.x, across),
                    w: mix(closed.w, open.w, across),
                    y: open.y,
                    h: mix(closed.h, open.h, down),
                },
                open: part(share, 0.0, 0.7),
                closed: 1.0 - part(share, 0.0, 0.3),
                // Its first row comes when there is room for all of it.
                page: part(share, 0.3, 0.6),
                ..rest
            }
        }
        Way::Fade => {
            let solid = smooth(share);
            Pose {
                solid,
                behind: Some(within(closed, open, solid)),
                // Two texts in one place would be hard to look at.
                closed: 1.0 - part(solid, 0.0, 0.4),
                ..rest
            }
        }
    }
}

/// The closed shape on its way behind an open panel, which may be narrower.
fn within(closed: Rect, open: Rect, share: f32) -> Rect {
    let x = closed.x.max(open.x);
    let w = closed.right().min(open.right()) - x;
    closed.mix(Rect { x, w, ..closed }, share)
}

/// Something that has a size in any case.
fn larger(body: Rect) -> Rect {
    Rect {
        w: body.w.max(1.0),
        h: body.h.max(1.0),
        ..body
    }
}

/// How far the panel is on its way between closed and open. It can turn at any time, and
/// then it goes back from where it is, with the speed that it has.
pub(crate) struct Passage {
    way: Way,
    /// 0 while it is closed, and `WAY` while it is open.
    share: Spring,
    /// How much there is of the open panel if it grows, from 0 to 1.
    shown: Tween,
}

impl Default for Passage {
    fn default() -> Self {
        Self {
            way: Way::default(),
            share: Spring::resting(0.0),
            shown: Tween::default(),
        }
    }
}

impl Passage {
    /// Whether it leads to the open panel.
    pub fn opens(&self) -> bool {
        self.share.target() > 0.0
    }

    pub fn is_done(&self, now: f64) -> bool {
        self.share.is_done(now) && self.shown.is_done(now)
    }

    /// Opens or closes the panel in some way, or at once if there is none. If it is on its
    /// way already, it goes back on that.
    pub fn go(&mut self, open: bool, way: Option<Way>, springs: Option<Springs>, now: f64) {
        let (share, shown, seconds) = if open {
            (WAY, 1.0, 0.26)
        } else {
            (0.0, 0.0, 0.14)
        };
        let springs = way.and(springs);
        if let Some(way) = way.filter(|_| self.is_done(now)) {
            self.way = way;
        }
        let springs = springs.map(|springs| Springs {
            period: springs.period * self.way.time(),
            damping: if open || self.way.swings_back() {
                springs.damping
            } else {
                1.0
            },
            ..springs
        });
        Springs::pull(springs, &mut self.share, share, now);
        let pace = springs.map_or(0.0, |springs| springs.pace);
        self.shown.go(shown, seconds * pace, now);
    }

    /// What can be seen of it.
    pub fn pose(&self, ends: Ends, now: f64) -> Pose {
        match (self.is_done(now), self.opens()) {
            (true, true) => Pose::open(ends.open),
            (true, false) => Pose::closed(ends.closed, ends.open),
            _ => {
                let share = self.share.at(now) / WAY;
                pose(self.way, ends, share, self.shown.at(now))
            }
        }
    }
}

/// How a page is seen that comes or leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sight {
    /// How far to the right it is.
    pub shift: f32,
    /// How large it is around its middle.
    pub size: f32,
    pub opacity: f32,
}

impl Sight {
    /// How a page is seen that rests.
    const REST: Self = Self {
        shift: 0.0,
        size: 1.0,
        opacity: 1.0,
    };

    /// How it is seen when it begins to come in some way. From the right, `side` is 1, and
    /// from the left -1. Where it leaves to is the same on the other side.
    fn away(way: Turning, side: f32, width: f32) -> Self {
        let (shift, size, opacity) = match way {
            Turning::Slide => (30.0 * side, 1.0, 0.0),
            Turning::Push => (width * side, 1.0, 1.0),
            // A page further to the right comes from behind.
            Turning::Zoom => (0.0, 1.0 - 0.07 * side, 0.0),
            Turning::Fade | Turning::Off => (0.0, 1.0, 0.0),
        };
        Self {
            shift,
            size,
            opacity,
        }
    }

    fn mix(self, other: Self, share: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * share;
        Self {
            shift: mix(self.shift, other.shift),
            size: mix(self.size, other.size),
            opacity: mix(self.opacity, other.opacity),
        }
    }
}

/// How one page makes room for another.
pub(crate) struct Turn {
    /// How much of it is over, from 0 to 1.
    share: Tween,
    /// How the new page was seen when it began, and how the old one was.
    began: [Sight; 2],
    /// Where the old one goes.
    gone: Sight,
    /// How much of it is over before the new page gets clearer.
    waits: f32,
}

impl Default for Turn {
    fn default() -> Self {
        Self {
            share: Tween::resting(1.0),
            began: [Sight::REST; 2],
            gone: Sight::REST,
            waits: 0.0,
        }
    }
}

impl Turn {
    /// Starts to turn to a page from one `side`: 1 is right, -1 is left. If the new page is
    /// the one that was about to leave, it is `back`.
    pub fn go(&mut self, way: Turning, side: f32, width: f32, back: bool, pace: f32, now: f64) {
        let leaves = self.comes(now);
        let comes = self.leaves(now).filter(|_| back);
        self.began = [comes.unwrap_or(Sight::away(way, side, width)), leaves];
        self.gone = Sight {
            // It fades so soon that nobody can see it get larger.
            size: 1.0,
            ..Sight::away(way, -side, width)
        };
        // If they do not move aside, nobody could read either of two texts in one place.
        self.waits = match way {
            Turning::Zoom | Turning::Fade => 0.3,
            _ => 0.0,
        };
        let seconds = if way == Turning::Off { 0.0 } else { 0.3 };
        self.share = Tween::resting(0.0);
        self.share.go(1.0, seconds * pace, now);
    }

    pub fn is_done(&self, now: f64) -> bool {
        self.share.is_done(now)
    }

    /// How the page that comes is seen, or the one that is there.
    pub fn comes(&self, now: f64) -> Sight {
        let share = self.share.at(now);
        if share == 1.0 {
            return Sight::REST;
        }
        let began = self.began[0];
        let clear = ((share - self.waits) / (1.0 - self.waits)).max(0.0);
        Sight {
            opacity: began.mix(Sight::REST, clear).opacity,
            ..began.mix(Sight::REST, share)
        }
    }

    /// How the page that leaves is seen, as long as there is anything of it.
    pub fn leaves(&self, now: f64) -> Option<Sight> {
        // When it fades, it is quicker, so that the two do not get in each other's way.
        let quick = if self.gone.opacity < 1.0 { 2.2 } else { 1.0 };
        let share = self.share.at(now) * quick;
        (share < 1.0).then(|| self.began[1].mix(self.gone, share))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENDS: Ends = Ends {
        closed: Rect::new(400.0, 0.0, 200.0, 30.0),
        open: Rect::new(230.0, 0.0, 540.0, 210.0),
        hangs: true,
    };
    const WAYS: [Way; 5] = [Way::Grow, Way::Slide, Way::Zoom, Way::Unfold, Way::Fade];

    fn springs(motion: Motion) -> Option<Springs> {
        Springs::new(motion, 1.0)
    }

    /// One that has just begun to open.
    fn opening(way: Way, motion: Motion) -> Passage {
        let mut passage = Passage::default();
        passage.go(true, Some(way), springs(motion), 0.0);
        passage
    }

    #[test]
    fn every_way_leads_from_the_closed_shape_to_the_open_panel() {
        for way in WAYS {
            let passage = opening(way, Motion::Smooth);
            let mut last = passage.pose(ENDS, 0.0);
            assert!(last.covers().encloses(ENDS.closed), "{way:?}");
            for frame in 1..240 {
                let now = f64::from(frame) / 240.0;
                let pose = passage.pose(ENDS, now);
                let (body, before) = (pose.covers(), last.covers());
                assert!(body.inset(-0.01).encloses(before), "{way:?}: it only grows");
                assert_eq!(body.y, 0.0, "{way:?}: there is no gap above it");
                last = pose;
            }
            assert!(passage.is_done(1.0) && passage.opens());
            assert_eq!(last, Pose::open(ENDS.open), "{way:?}");
        }
    }

    #[test]
    fn nothing_jumps() {
        let motions = [Motion::Smooth, Motion::Snappy, Motion::Bouncy];
        for (way, motion) in WAYS
            .iter()
            .flat_map(|way| motions.map(|motion| (*way, motion)))
        {
            let mut passage = opening(way, motion);
            let mut last = passage.pose(ENDS, 0.0);
            // Steps are so small that whatever goes on, however fast, is nearly the same.
            for step in 1..15_000 {
                let now = f64::from(step) / 10_000.0;
                // It turns twice on the way.
                if step == 900 || step == 1300 {
                    passage.go(step == 1300, Some(Way::Grow), springs(motion), now);
                }
                let pose = passage.pose(ENDS, now);
                let far = |one: &[f32], other: &[f32]| {
                    let pairs = one.iter().zip(other);
                    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
                };
                // How much can be seen of the open panel, its page and the closed shape.
                let seen = |pose: &Pose| {
                    let panel = pose.solid * part(pose.body.bottom(), 0.0, 30.0);
                    [panel * pose.open, panel * pose.page, pose.closed]
                };
                let body = |pose: &Pose| [pose.body.x, pose.body.w, pose.body.bottom()];
                let page = |pose: &Pose| [pose.corner.x, pose.corner.y, pose.size * ENDS.open.w];
                let mut moved = 0.0_f32;
                if seen(&pose)[0].min(seen(&last)[0]) > 0.02 {
                    moved = far(&body(&pose), &body(&last));
                }
                if seen(&pose)[1].min(seen(&last)[1]) > 0.02 {
                    moved = moved.max(far(&page(&pose), &page(&last)));
                }
                let changed = far(&seen(&pose), &seen(&last));
                let case = || format!("{way:?}, {motion:?}, {step}: {last:?}, {pose:?}");
                assert!(moved < 2.0 && changed < 0.03, "{}", case());
                last = pose;
            }
            assert_eq!(last, Pose::open(ENDS.open), "{way:?}");
        }
    }

    #[test]
    fn it_turns_with_the_speed_it_has() {
        for way in WAYS {
            let mut passage = opening(way, Motion::Smooth);
            let at = |passage: &Passage, now: f64| (passage.share.at(now), passage.shown.at(now));
            let before = at(&passage, 0.1);
            let speed = before.0 - at(&passage, 0.099).0;
            passage.go(false, Some(Way::Fade), springs(Motion::Smooth), 0.1);
            assert_eq!(passage.way, way, "it goes back on the same way");
            assert_eq!(at(&passage, 0.1), before);
            let after = at(&passage, 0.101).0 - before.0;
            assert!((speed - after).abs() < 0.4, "{speed}, {after}");
            assert_eq!(
                passage.pose(ENDS, 2.0),
                Pose::closed(ENDS.closed, ENDS.open)
            );
        }
    }

    #[test]
    fn without_time_it_is_there_at_once() {
        let nothing = Springs::new(Motion::Off, 0.0);
        for (way, springs) in [(Some(Way::Zoom), nothing), (None, springs(Motion::Smooth))] {
            let mut passage = Passage::default();
            passage.go(true, way, springs, 3.0);
            assert!(passage.is_done(3.0));
            assert_eq!(passage.pose(ENDS, 3.0), Pose::open(ENDS.open));
        }
    }

    #[test]
    fn a_panel_that_slides_leaves_over_the_edge_with_its_shadow() {
        let island = Ends {
            closed: ENDS.closed.shifted(0.0, 6.0),
            open: ENDS.open.shifted(0.0, 6.0),
            hangs: false,
        };
        for ends in [ENDS, island] {
            let rest = Pose::closed(ends.closed, ends.open);
            assert_eq!(pose(Way::Slide, ends, 0.0, 0.0), rest);
            let mut last = -SHADE;
            for step in 5..=1000 {
                let pose = pose(Way::Slide, ends, step as f32 / 1000.0, 0.0);
                let bottom = pose.body.bottom();
                assert!((0.0..1.5).contains(&(bottom - last)), "{last}, {bottom}");
                assert_eq!(
                    (pose.solid, pose.open),
                    (1.0, 1.0),
                    "nothing shines through"
                );
                assert!(
                    !ends.hangs || pose.body.y <= 0.0,
                    "there is no gap above it"
                );
                assert!(pose.closed == 1.0 || bottom > ends.closed.bottom());
                let shape = pose.behind.expect("it stays where it is");
                assert_eq!(shape, ends.closed);
                last = bottom;
            }
            assert_eq!(last, ends.open.bottom());
        }
        let half = pose(Way::Slide, island, 0.5, 0.5);
        assert_eq!(half.body.size(), island.open.size(), "all of it moves");
        assert!(half.body.bottom() > 0.0 && half.body.y < 0.0);
    }

    #[test]
    fn a_wide_closed_shape_does_not_stay_beside_a_narrow_panel() {
        let ends = Ends {
            open: Rect::new(420.0, 0.0, 150.0, 210.0),
            ..ENDS
        };
        for way in [Way::Slide, Way::Fade] {
            let shape = |share: f32| pose(way, ends, share, share).behind;
            let first = shape(0.13).unwrap();
            assert!(first.w > 150.0 && first.w <= 200.0, "{way:?}: {first:?}");
            let last = shape(0.9999).unwrap();
            assert!(ends.open.inset(-0.1).encloses(last), "{way:?}: {last:?}");
        }
    }

    #[test]
    fn a_page_that_comes_back_does_not_jump() {
        for way in Turning::ALL.iter().filter(|way| **way != Turning::Off) {
            let mut turn = Turn::default();
            assert_eq!((turn.comes(1.0), turn.leaves(1.0)), (Sight::REST, None));
            turn.go(*way, 1.0, 500.0, false, 1.0, 1.0);
            assert_eq!(turn.leaves(1.0), Some(Sight::REST), "{way:?}");
            let (new, old) = (turn.comes(1.02), turn.leaves(1.02));
            let both = new.opacity.min(old.map_or(0.0, |old| old.opacity));
            assert!(both < 0.7 || *way == Turning::Push, "{way:?}");
            assert!(new != Sight::REST && old.is_some());
            turn.go(*way, -1.0, 500.0, true, 1.0, 1.02);
            assert_eq!(
                (turn.leaves(1.02), Some(turn.comes(1.02))),
                (Some(new), old)
            );
            assert_eq!((turn.comes(1.4), turn.leaves(1.4)), (Sight::REST, None));
        }
        let mut turn = Turn::default();
        turn.go(Turning::Off, 1.0, 500.0, false, 1.0, 1.0);
        assert!(turn.is_done(1.0) && turn.leaves(1.0).is_none());
    }
}
