//! When the panel opens and closes.

use oriel_core::settings::{OpenOn, Panel};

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

/// Decides when the panel opens and closes.
#[derive(Debug, Default)]
pub struct Presence {
    stage: Stage,
    /// What is about to happen, unless the pointer goes somewhere else.
    due: Option<(f64, Stage)>,
    /// Whether the pointer is on it.
    inside: bool,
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

    /// Says where the pointer is. While it is `busy` with something, such as
    /// typing or dragging, the panel does not close.
    pub fn point(&mut self, inside: bool, busy: bool, panel: &Panel, now: f64) {
        let came = inside && !self.inside;
        self.inside = inside;
        let after = |milliseconds: u32| now + f64::from(milliseconds) / 1000.0;
        match self.stage {
            Stage::Closed | Stage::Peek if came && panel.open_on == OpenOn::Hover => {
                self.due = Some((after(panel.open_delay), Stage::Open));
            }
            Stage::Closed if !inside => self.due = None,
            Stage::Peek if !inside => self.due = Some((self.until, Stage::Closed)),
            Stage::Open if inside => {
                self.due = None;
                self.stays = false;
            }
            Stage::Open if busy || self.stays => self.due = None,
            Stage::Open if self.due.is_none() => {
                self.due = Some((after(panel.close_delay), Stage::Closed));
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
        self.due = None;
    }

    /// Keeps it open until the pointer was there, if that is somewhere else.
    pub fn stay(&mut self) {
        self.stays = !self.inside;
        self.due = None;
    }

    pub fn close(&mut self) {
        self.stage = Stage::Closed;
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
        presence.point(true, false, &panel(), 0.0);
        assert!(!presence.tick(false, 0.05));
        presence.point(true, false, &panel(), 0.06);
        assert!(
            presence.tick(false, 0.1),
            "moving on it does not start the time again"
        );
        assert!(presence.is_open());
    }

    #[test]
    fn passing_by_does_not_open_it() {
        let mut presence = Presence::default();
        presence.point(true, false, &panel(), 0.0);
        presence.point(false, false, &panel(), 0.05);
        assert!(!presence.tick(false, 1.0) && presence.due().is_none());
    }

    #[test]
    fn closes_a_moment_after_the_pointer_left() {
        let mut presence = Presence::default();
        presence.point(true, false, &panel(), 0.0);
        presence.tick(false, 0.1);
        presence.point(false, false, &panel(), 1.0);
        presence.point(false, false, &panel(), 1.2);
        assert!(!presence.tick(false, 1.25));
        presence.point(true, false, &panel(), 1.26);
        assert!(!presence.tick(false, 5.0), "it came back in time");
        presence.point(false, false, &panel(), 6.0);
        assert!(presence.tick(false, 6.3) && !presence.is_open());
    }

    #[test]
    fn stays_open_while_it_is_used() {
        let mut presence = Presence::default();
        presence.open(false);
        presence.point(false, true, &panel(), 1.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(false, false, &panel(), 10.0);
        assert!(!presence.tick(true, 10.3), "it began to be used since");
        presence.point(false, false, &panel(), 11.0);
        assert!(presence.tick(false, 11.3));
    }

    #[test]
    fn a_shortcut_keeps_it_open_until_the_pointer_was_there() {
        let mut presence = Presence::default();
        presence.open(true);
        presence.point(false, false, &panel(), 1.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(true, false, &panel(), 10.0);
        presence.point(false, false, &panel(), 11.0);
        assert!(presence.tick(false, 12.0));
    }

    #[test]
    fn it_can_be_kept_open_for_somebody_who_is_elsewhere() {
        let mut presence = Presence::default();
        presence.open(false);
        presence.point(true, false, &panel(), 0.0);
        presence.point(false, false, &panel(), 1.0);
        presence.stay();
        presence.point(false, false, &panel(), 2.0);
        assert!(!presence.tick(false, 9.0));
        presence.point(true, false, &panel(), 10.0);
        presence.stay();
        presence.point(false, false, &panel(), 11.0);
        assert!(presence.tick(false, 12.0), "it was there already");
    }

    #[test]
    fn clicks_open_it_and_close_it_from_outside() {
        let click = Panel {
            open_on: OpenOn::Click,
            ..panel()
        };
        let mut presence = Presence::default();
        presence.point(true, false, &click, 0.0);
        assert!(!presence.tick(false, 9.0));
        assert!(presence.press() && presence.is_open());
        assert!(!presence.press(), "clicks inside go to the page");
        presence.point(false, false, &click, 1.0);
        assert!(presence.press() && !presence.is_open());
    }

    #[test]
    fn a_notice_goes_by_itself() {
        let mut presence = Presence::default();
        assert!(presence.peek(2.0, 0.0));
        assert!(presence.peek(2.0, 1.0), "another one starts the time again");
        presence.point(false, false, &panel(), 1.5);
        assert!(!presence.tick(false, 2.5) && presence.tick(false, 3.0));
        assert_eq!(presence.stage(), Stage::Closed);
    }

    #[test]
    fn pointing_at_a_notice_opens_the_panel() {
        let mut presence = Presence::default();
        presence.peek(2.0, 0.0);
        presence.point(true, false, &panel(), 0.5);
        assert!(presence.tick(false, 0.6) && presence.is_open());
        assert!(!presence.peek(2.0, 1.0), "there is no room for one now");
        presence.close();
        presence.point(false, false, &panel(), 2.0);
        presence.peek(2.0, 3.0);
        presence.point(true, false, &panel(), 3.1);
        presence.point(false, false, &panel(), 3.15);
        assert!(!presence.tick(false, 4.9), "only passing by");
        assert!(presence.tick(false, 5.0) && !presence.is_open());
    }
}
