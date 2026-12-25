//! When the panel opens and closes.

use oriel_core::settings::{OpenOn, Panel};
use oriel_draw::Point;

/// A pointer that is slower than this, in units a second, does not only pass. Crossing a
/// screen is much faster.
const SLOW: f32 = 300.0;
/// Whoever runs into the edge of the screen may slide along it as fast as this.
const SLIDE: f32 = 900.0;
/// For how many seconds it has to be slow. A mouse may say only 60 times in a second where
/// it is, and miss a time.
const REST: f64 = 0.04;
/// How close to the edge of the screen counts as there.
const EDGE: f32 = 1.5;

/// How much of the panel is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Only the shape at the top of the screen.
    #[default]
    Closed,
    /// A short notice below the shape.
    Peek,
    Open,
}

/// A pointer that came to the closed shape, perhaps only to pass it.
#[derive(Clone, Copy, Debug)]
struct Visit {
    /// When and where it came.
    came: (f64, Point),
    /// Since when it is slow, and where it was then or a little later.
    slow: (f64, Point),
    /// Whether it went up into the edge of the screen, which nobody does to pass.
    aims: bool,
}

impl Visit {
    fn new(at: Point, now: f64) -> Self {
        Self {
            came: (now, at),
            slow: (now, at),
            aims: false,
        }
    }

    fn go(&mut self, at: Point, now: f64) {
        let (_, came) = self.came;
        let aside = (at.x - came.x).abs();
        self.aims |= at.y <= EDGE && came.y - at.y > aside.max(4.0);
        let speed = if self.aims { SLIDE } else { SLOW };
        let (since, last) = self.slow;
        // Nobody passes by going up: the screen ends there.
        let far = (at.x - last.x).hypot((at.y - last.y).max(0.0));
        if far > speed * REST as f32 {
            let slow = far <= speed * (now - since) as f32;
            self.slow = (if slow { now - REST } else { now }, at);
        }
    }

    /// When the panel opens, if the pointer does not go on before.
    fn due(&self, delay: f64) -> f64 {
        // Who wants it to open at once gets that.
        (self.came.0 + delay).max(self.slow.0 + REST.min(delay))
    }
}

/// Decides when the panel opens and closes.
#[derive(Debug, Default)]
pub struct Presence {
    stage: Stage,
    /// What is about to happen, unless the pointer goes somewhere else.
    due: Option<(f64, Stage)>,
    /// Whether the pointer is on it.
    inside: bool,
    /// The pointer that may open it.
    visit: Option<Visit>,
    /// Whether it stays open without the pointer, until that was there once.
    stays: bool,
    /// When the notice goes.
    until: f64,
}

impl Presence {
    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn is_open(&self) -> bool {
        self.stage == Stage::Open
    }

    /// When to call [`tick`](Self::tick).
    pub fn due(&self) -> Option<f64> {
        self.due.map(|(time, _)| time)
    }

    /// Says where the pointer is on it, if it is there. While it is `busy` with something,
    /// such as typing or dragging, the panel does not close.
    pub fn point(&mut self, at: Option<Point>, busy: bool, panel: &Panel, now: f64) {
        let inside = at.is_some();
        let was_inside = std::mem::replace(&mut self.inside, inside);
        let seconds = |milliseconds: u32| f64::from(milliseconds) / 1000.0;
        // One that was there when the panel closed has to come again.
        let opens = panel.open_on == OpenOn::Hover && !self.is_open();
        let came = at.filter(|_| opens && !was_inside);
        self.visit = came.map(|at| Visit::new(at, now)).or(self.visit);
        self.visit = self.visit.filter(|_| opens && inside);
        if let (Some(visit), Some(at)) = (&mut self.visit, at) {
            visit.go(at, now);
            self.due = Some((visit.due(seconds(panel.open_delay)), Stage::Open));
            return;
        }
        match self.stage {
            Stage::Closed if !inside => self.due = None,
            Stage::Peek if !inside => self.due = Some((self.until, Stage::Closed)),
            Stage::Open if inside => {
                self.due = None;
                self.stays = false;
            }
            Stage::Open if busy || self.stays => self.due = None,
            Stage::Open if self.due.is_none() => {
                self.due = Some((now + seconds(panel.close_delay), Stage::Closed));
            }
            _ => {}
        }
    }

    /// The button went down. Returns whether that did something with the panel.
    pub fn press(&mut self) -> bool {
        match (self.stage, self.inside) {
            (Stage::Closed | Stage::Peek, true) => self.open(false),
            (Stage::Open, false) => self.close(),
            _ => return false,
        }
        true
    }

    /// Opens it. If it `stays`, the pointer has to come and go before it closes.
    pub fn open(&mut self, stays: bool) {
        self.stage = Stage::Open;
        self.stays = stays;
        self.visit = None;
        self.due = None;
    }

    /// Keeps it open until the pointer was there, if that is somewhere else.
    pub fn stay(&mut self) {
        self.stays = !self.inside;
        self.due = None;
    }

    pub fn close(&mut self) {
        self.stage = Stage::Closed;
        self.visit = None;
        self.due = None;
    }

    /// Shows a notice for some seconds. Returns whether there is room for it.
    pub fn peek(&mut self, seconds: f64, now: f64) -> bool {
        if self.is_open() {
            return false;
        }
        self.stage = Stage::Peek;
        self.until = now + seconds;
        if self.due.is_none_or(|(_, stage)| stage != Stage::Open) {
            self.due = Some((self.until, Stage::Closed));
        }
        true
    }

    /// Does what is due, but does not close it while it is `busy`. Returns whether
    /// that changed anything.
    pub fn tick(&mut self, busy: bool, now: f64) -> bool {
        match self.due.take_if(|(time, _)| *time <= now) {
            Some((_, Stage::Open)) => self.open(false),
            // Someone began to type after the pointer left.
            Some(_) if busy && self.is_open() => return false,
            Some(_) => self.close(),
            None => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somewhere on the closed shape.
    const ON: Option<Point> = Some(Point::new(500.0, 10.0));

    fn panel() -> Panel {
        Panel {
            open_delay: 100,
            close_delay: 300,
            ..Panel::default()
        }
    }

    #[test]
    fn opens_when_the_pointer_rests_on_it() {
        let mut presence = Presence::default();
        presence.point(ON, false, &panel(), 0.0);
        assert!(!presence.tick(false, 0.05));
        presence.point(ON, false, &panel(), 0.06);
        assert!(
            presence.tick(false, 0.1),
            "moving on it does not start the time again"
        );
        assert!(presence.is_open());
    }

    #[test]
    fn passing_by_does_not_open_it() {
        let mut presence = Presence::default();
        presence.point(ON, false, &panel(), 0.0);
        presence.point(None, false, &panel(), 0.05);
        assert!(!presence.tick(false, 1.0) && presence.due().is_none());
    }

    /// Where a hand has the pointer after a share of the time that it takes from one
    /// place to another. It begins and ends slowly. The screen ends at the top.
    fn hand(from: Point, to: Point, share: f32) -> Point {
        let t = share.clamp(0.0, 1.0);
        let way = t * t * t * (10.0 - 15.0 * t + 6.0 * t * t);
        let y = from.y + (to.y - from.y) * way;
        Point::new(from.x + (to.x - from.x) * way, y.max(0.0))
    }

    /// Moves a pointer that says where it is `rate` times in a second, for as long as it
    /// moves. Returns when it came to a shape around 500 and how long after that the panel
    /// opened, if it did.
    fn cross(width: f32, rate: f64, at: impl Fn(f64) -> Option<Point>) -> (f64, Option<f64>) {
        let shape = oriel_draw::Rect::new(500.0 - width / 2.0, 0.0, width, 32.0);
        let (mut presence, mut came) = (Presence::default(), None);
        // The first time it says something is rarely when it begins to move.
        let times = (0..).map(|step| (f64::from(step) + 0.4) / rate);
        for time in times {
            let place = at(time);
            // Nothing tells that it has stopped, only the time goes on.
            let until = place.map_or(f64::INFINITY, |_| time);
            if let Some(due) = presence.due().filter(|due| *due <= until) {
                assert!(presence.tick(false, due) && presence.is_open());
                return (came.unwrap(), Some(due - came.unwrap()));
            }
            let Some(place) = place else {
                return (came.unwrap_or(0.0), None);
            };
            let on = Some(place).filter(|place| shape.contains(*place));
            if on.is_some() {
                came.get_or_insert(time);
            }
            presence.point(on, false, &Panel::default(), time);
        }
        unreachable!("it never stops")
    }

    const RATES: [f64; 3] = [60.0, 120.0, 1000.0];
    /// The delay without other settings, in seconds.
    const DELAY: f64 = 0.09;

    #[test]
    fn passing_along_the_top_of_the_screen_does_not_open_it() {
        for (rate, y) in RATES
            .into_iter()
            .flat_map(|rate| [(rate, 0.0), (rate, 12.0)])
        {
            // Without anything beside the notch, and with a lot.
            for width in [185.0, 340.0, 620.0] {
                let opened = |speed: f64| {
                    let place = |time: f64| Point::new((time * speed) as f32, y);
                    let ends = 1000.0 / speed;
                    cross(width, rate, |time| (time < ends).then(|| place(time))).1
                };
                for speed in [400.0, 600.0, 1000.0, 1500.0, 2500.0, 4000.0] {
                    let opened = opened(speed);
                    assert_eq!(opened, None, "{speed} at {rate}, {width} wide");
                }
                let slow = opened(150.0).expect("that is no hurry");
                assert!((slow - DELAY).abs() < 1e-6, "{slow} at {rate}");
            }
        }
    }

    #[test]
    fn going_to_something_beside_it_does_not_open_it() {
        for rate in RATES {
            for from in [Point::new(100.0, 8.0), Point::new(200.0, 500.0)] {
                for (beside, seconds) in [(30.0, 0.5), (80.0, 0.6), (300.0, 0.8)] {
                    let to = Point::new(500.0 + 92.5 + beside, 10.0);
                    let place = |time: f64| hand(from, to, (time / seconds) as f32);
                    let (_, opened) =
                        cross(185.0, rate, |time| (time < seconds).then(|| place(time)));
                    assert_eq!(opened, None, "{from:?}, {beside} beside it at {rate}");
                }
            }
        }
    }

    #[test]
    fn aiming_at_it_opens_it_as_soon_as_ever() {
        // Slowly and quickly, from below and at an angle, into the shape and beyond the
        // edge of the screen.
        for rate in RATES {
            for (aside, seconds) in [(0.0, 0.3), (0.0, 0.9), (100.0, 0.4), (-200.0, 0.6)] {
                for beyond in [16.0, 0.0, -30.0, -60.0] {
                    let from = Point::new(500.0 - aside, 500.0);
                    let to = Point::new(510.0, beyond);
                    let place = |time: f64| hand(from, to, (time / seconds) as f32);
                    let (_, opened) =
                        cross(185.0, rate, |time| (time < seconds).then(|| place(time)));
                    let opened = opened.expect("it was aimed at");
                    assert!(
                        (opened - DELAY).abs() < 1e-6,
                        "{opened} at {rate}, {aside} aside to {beyond}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_pointer_that_stops_on_its_way_opens_it() {
        for rate in RATES {
            // It comes from the side at a constant speed, and stops without a word.
            let place = |time: f64| Point::new((time * 1200.0) as f32, 8.0);
            let (came, opened) = cross(185.0, rate, |time| (time < 0.45).then(|| place(time)));
            let after = came + opened.expect("it rests") - 0.45;
            assert!((0.0..=REST).contains(&after), "{after} at {rate}");
        }
    }

    #[test]
    fn without_a_delay_it_opens_at_once() {
        let mut presence = Presence::default();
        let at_once = Panel {
            open_delay: 0,
            ..Panel::default()
        };
        presence.point(ON, false, &at_once, 5.0);
        assert!(presence.tick(false, 5.0));
    }

    #[test]
    fn a_pointer_that_was_there_when_it_closed_has_to_come_again() {
        let mut presence = Presence::default();
        presence.open(false);
        presence.point(ON, false, &panel(), 0.0);
        presence.close();
        presence.point(ON, false, &panel(), 1.0);
        assert_eq!(presence.due(), None);
        presence.point(None, false, &panel(), 2.0);
        presence.point(ON, false, &panel(), 3.0);
        assert!(presence.tick(false, 3.1) && presence.is_open());
    }

    #[test]
    fn closes_a_moment_after_the_pointer_left() {
        let mut presence = Presence::default();
        presence.point(ON, false, &panel(), 0.0);
        presence.tick(false, 0.1);
        presence.point(None, false, &panel(), 1.0);
        presence.point(None, false, &panel(), 1.2);
        assert!(!presence.tick(false, 1.25));
        presence.point(ON, false, &panel(), 1.26);
        assert!(!presence.tick(false, 5.0), "it came back in time");
        presence.point(None, false, &panel(), 6.0);
        assert!(presence.tick(false, 6.3) && !presence.is_open());
    }

    #[test]
    fn stays_open_while_it_is_used() {
        let mut presence = Presence::default();
        presence.open(false);
        presence.point(None, true, &panel(), 1.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(None, false, &panel(), 10.0);
        assert!(!presence.tick(true, 10.3), "it began to be used since");
        presence.point(None, false, &panel(), 11.0);
        assert!(presence.tick(false, 11.3));
    }

    #[test]
    fn a_shortcut_keeps_it_open_until_the_pointer_was_there() {
        let mut presence = Presence::default();
        presence.open(true);
        presence.point(None, false, &panel(), 1.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(ON, false, &panel(), 10.0);
        presence.point(None, false, &panel(), 11.0);
        assert!(presence.tick(false, 12.0));
    }

    #[test]
    fn it_can_be_kept_open_for_somebody_who_is_elsewhere() {
        let mut presence = Presence::default();
        presence.open(false);
        presence.point(ON, false, &panel(), 0.0);
        presence.point(None, false, &panel(), 1.0);
        presence.stay();
        presence.point(None, false, &panel(), 2.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(ON, false, &panel(), 10.0);
        presence.stay();
        presence.point(None, false, &panel(), 11.0);
        assert!(presence.tick(false, 12.0), "it was there already");
    }

    #[test]
    fn clicks_open_it_and_close_it_from_outside() {
        let click = Panel {
            open_on: OpenOn::Click,
            ..panel()
        };
        let mut presence = Presence::default();
        presence.point(ON, false, &click, 0.0);
        assert!(!presence.tick(false, 9.0));
        assert!(presence.press() && presence.is_open());
        assert!(!presence.press(), "clicks inside go to the page");
        presence.point(None, false, &click, 1.0);
        assert!(presence.press() && !presence.is_open());
    }

    #[test]
    fn a_notice_goes_by_itself() {
        let mut presence = Presence::default();
        assert!(presence.peek(2.0, 0.0));
        assert!(presence.peek(2.0, 1.0), "another one starts the time again");
        presence.point(None, false, &panel(), 1.5);
        assert!(!presence.tick(false, 2.5) && presence.tick(false, 3.0));
        assert_eq!(presence.stage(), Stage::Closed);
    }

    #[test]
    fn pointing_at_a_notice_opens_the_panel() {
        let mut presence = Presence::default();
        presence.peek(2.0, 0.0);
        presence.point(ON, false, &panel(), 0.5);
        assert!(presence.tick(false, 0.6) && presence.is_open());
        assert!(!presence.peek(2.0, 1.0), "there is no room for one now");
        presence.close();
        presence.point(None, false, &panel(), 2.0);
        presence.peek(2.0, 3.0);
        presence.point(ON, false, &panel(), 3.1);
        presence.point(None, false, &panel(), 3.15);
        assert!(!presence.tick(false, 4.9), "only passing by");
        assert!(presence.tick(false, 5.0) && !presence.is_open());
    }
}
