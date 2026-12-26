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
    /// How many reasons there are.
    fn count(self) -> usize {
        let reasons = [self.asleep, self.dark, self.locked, self.away];
        reasons.into_iter().filter(|is| *is).count()
    }

    /// Takes in what the system says. Returns what to tell the program, if that matters to
    /// it.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) -> Option<SystemEvent> {
        let before = self.count();
        change(self);
        match self.count() {
            0 => (before > 0).then_some(SystemEvent::Active),
            // Not every system says when somebody is back. The program goes on by itself once
            // the pointer comes, so it has to hear a reason again that is known already.
            now => (now >= before).then_some(SystemEvent::Resting),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_lights_up_can_still_be_locked() {
        let (rests, goes_on) = (Some(SystemEvent::Resting), Some(SystemEvent::Active));
        let mut rest = Rest::default();
        let mut told = |change: fn(&mut Rest)| rest.change(change);
        assert_eq!(told(|rest| rest.locked = true), rests);
        assert_eq!(told(|rest| rest.dark = true), rests);
        assert_eq!(told(|rest| rest.dark = false), None);
        assert_eq!(told(|rest| rest.locked = false), goes_on);
        assert_eq!(told(|rest| rest.locked = false), None);
    }

    #[test]
    fn a_screen_can_get_dark_again_without_a_word_that_it_was_lit() {
        let mut rest = Rest::default();
        for _ in 0..2 {
            let told = rest.change(|rest| rest.dark = true);
            assert_eq!(told, Some(SystemEvent::Resting));
        }
    }
}
