//! The frames of the display, which movements keep pace with.

use super::link::Link;
use rustix::time::{ClockId, clock_gettime};
use std::time::{Duration, Instant};
use x11rb::{
    connection::Connection,
    protocol::{
        present::{CompleteNotifyEvent, ConnectionExt as _, EventMask},
        randr::ConnectionExt as _,
        xproto::Window,
    },
};

/// How many frames most displays show in a second.
const USUAL: f64 = 60.0;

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
            period: 1.0 / rate(link),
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
            self.due = Some(Instant::now() + self.pause());
        }
    }

    /// Asks the server to tell about the next frame, unless it was asked already.
    pub fn ask(&mut self, link: &Link) {
        if self.on && self.tells && !std::mem::replace(&mut self.asked, true) {
            let next = self.last.map_or(0, |(number, _)| number + 1);
            link.conn
                .present_notify_msc(self.window, 0, next, 1, 0)
                .and_then(|_| link.conn.flush())
                .ok();
        }
    }

    /// How long a frame takes.
    fn pause(&self) -> Duration {
        Duration::from_secs_f64(self.period)
    }

    /// The display has shown a frame. The answer is in how many seconds the one
    /// that is painted now will be seen.
    pub fn shown(&mut self, event: &CompleteNotifyEvent) -> Option<f64> {
        self.asked = false;
        if !self.on {
            return None;
        }
        if let Some((number, time)) = self.last {
            if event.msc <= number || event.ust <= time {
                // Some servers in Wayland sessions answer at once, and always with
                // the same frame.
                self.tells = false;
                self.due = Some(Instant::now() + self.pause());
                return None;
            }
            let took = (event.ust - time) as f64 / (event.msc - number) as f64 / 1e6;
            if (0.001..0.1).contains(&took) {
                // The clock of the server is not exact to the microsecond.
                self.period += (took - self.period) * 0.2;
            }
        }
        self.last = Some((event.msc, event.ust));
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
        let period = self.pause();
        // After a long pause, it goes on from now.
        self.due = Some((due + period).max(now + period / 2));
        Some(self.period)
    }
}

/// How many frames the main screen shows in a second.
fn rate(link: &Link) -> f64 {
    let screen = link.conn.randr_get_screen_info(link.root).ok();
    let screen = screen.and_then(|cookie| cookie.reply().ok());
    let rate = screen.map(|reply| f64::from(reply.rate));
    rate.filter(|rate| (20.0..1000.0).contains(rate))
        .unwrap_or(USUAL)
}
