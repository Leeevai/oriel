//! Why nobody can see the panel.

use crate::SystemEvent;

/// What keeps people from seeing it. Several things can at the same time, so that a dark
/// screen that lights up may still be locked.
#[derive(Clone, Copy, Default)]
pub(crate) struct Rest {
    pub asleep: bool,
    pub dark: bool,
    pub locked: bool,
    /// Somebody else uses the computer.
    pub away: bool,
}

impl Rest {
    fn any(self) -> bool {
        self.asleep || self.dark || self.locked || self.away
    }

    /// Takes in what is different. Returns what to tell the program, if that matters to it.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) -> Option<SystemEvent> {
        let before = self.any();
        change(self);
        let now = self.any();
        let event = if now {
            SystemEvent::Resting
        } else {
            SystemEvent::Active
        };
        (now != before).then_some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_lights_up_can_still_be_locked() {
        let mut rest = Rest::default();
        let mut told = |change: fn(&mut Rest)| rest.change(change);
        assert_eq!(told(|rest| rest.locked = true), Some(SystemEvent::Resting));
        assert_eq!(told(|rest| rest.dark = true), None);
        assert_eq!(told(|rest| rest.dark = false), None);
        assert_eq!(told(|rest| rest.locked = false), Some(SystemEvent::Active));
        assert_eq!(told(|rest| rest.locked = false), None);
    }
}
