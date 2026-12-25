//! The frames of the display, which movements keep pace with.

use super::link::Link;
use rustix::time::{ClockId, clock_gettime};
use std::time::{Duration, Instant};
use x11rb::protocol::{
    present::{CompleteNotifyEvent, ConnectionExt as _, EventMask},
    xproto::Window,
};

/// How long a frame takes on most displays, in seconds.
const USUAL: f64 = 1.0 / 60.0;

pub(crate) struct Frames {
    window: Window,
    /// Whether the server can tell when the display shows a frame.
    tells: bool,
    on: bool,
    /// Whether the server was asked about the next frame.
    asked: bool,
    /// Number and time of the last frame, in microseconds.
    last: Option<(u64, u64)>,
    /// How long a frame takes, in seconds.
    period: f64,
    /// When the next frame is due, if the server does not tell.
    due: Option<Instant>,
}

impl Frames {
    pub fn new(link: &Link, window: Window) -> Self {
        let version = link.conn.present_query_version(1, 0).ok();
        let tells = version.is_some_and(|cookie| cookie.reply().is_ok());
        if tells {
            let events = EventMask::COMPLETE_NOTIFY;
            link.conn
                .present_select_input(link.id(), window, events)
                .ok();
        }
        Self {
            window,
            tells,
            on: false,
            asked: false,
            last: None,
            period: USUAL,
            due: None,
        }
    }

    pub fn run(&mut self, link: &Link, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if !on {
            // Only frames that follow each other say how long one takes.
            (self.last, self.due) = (None, None);
        } else if self.tells {
            self.ask(link);
        } else {
            self.due = Some(Instant::now() + Duration::from_secs_f64(self.period));
        }
    }

    fn ask(&mut self, link: &Link) {
        if !std::mem::replace(&mut self.asked, true) {
            let next = self.last.map_or(0, |(number, _)| number + 1);
            link.conn
                .present_notify_msc(self.window, 0, next, 1, 0)
                .ok();
        }
    }

    /// The display has shown a frame. The answer is in how many seconds the one
    /// that is painted now will be seen.
    pub fn shown(&mut self, link: &Link, event: &CompleteNotifyEvent) -> Option<f64> {
        self.asked = false;
        if !self.on {
            return None;
        }
        if let Some((number, time)) = self.last
            && event.msc > number
            && event.ust > time
        {
            let took = (event.ust - time) as f64 / (event.msc - number) as f64 / 1e6;
            if (0.001..0.1).contains(&took) {
                // The clock of the server is not exact to the microsecond.
                self.period += (took - self.period) * 0.2;
            }
        }
        self.last = Some((event.msc, event.ust));
        self.ask(link);
        let now = clock_gettime(ClockId::Monotonic);
        let now = now.tv_sec as f64 + now.tv_nsec as f64 / 1e9;
        let ahead = event.ust as f64 / 1e6 + self.period - now;
        // Some servers count from another start.
        let sane = (-self.period..2.0 * self.period).contains(&ahead);
        Some(if sane { ahead.max(0.0) } else { self.period })
    }

    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Whether it is time for a frame that the server does not tell of. The
    /// answer is in how many seconds it will be seen.
    pub fn tick(&mut self) -> Option<f64> {
        let now = Instant::now();
        let due = self.due.filter(|due| *due <= now)?;
        let period = Duration::from_secs_f64(self.period);
        // After a long pause, it goes on from now.
        self.due = Some((due + period).max(now + period / 2));
        Some(self.period)
    }
}
