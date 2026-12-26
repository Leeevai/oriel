//! Why nobody can see the panel.

use crate::SystemEvent;

/// Something that keeps people from seeing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The computer sleeps.
    Asleep,
    /// The screens are off.
    Dark,
    Locked,
    /// Somebody else uses the computer.
    Away,
}

/// The reasons that there are. Several can be there at the same time, so that a dark screen
/// that lights up may still be locked.
#[derive(Default)]
pub(crate) struct Rest([bool; 4]);

impl Rest {
    /// Takes in what the system says about one of them. Returns what to tell the program, if
    /// that matters to it.
    pub fn tell(&mut self, reason: Reason, is: bool) -> Option<SystemEvent> {
        let was = std::mem::replace(&mut self.0[reason as usize], is);
        if is {
            // Not every system says when somebody is back. The program goes on by itself once
            // the pointer comes, so it has to hear a reason again that is known already.
            return Some(SystemEvent::Resting);
        }
        (was && !self.0.contains(&true)).then_some(SystemEvent::Active)
    }
}

#[cfg(test)]
mod tests {
    use super::{Reason::*, *};

    const RESTS: Option<SystemEvent> = Some(SystemEvent::Resting);
    const GOES_ON: Option<SystemEvent> = Some(SystemEvent::Active);

    #[test]
    fn a_screen_that_lights_up_can_still_be_locked() {
        let mut rest = Rest::default();
        assert_eq!(rest.tell(Locked, true), RESTS);
        assert_eq!(rest.tell(Dark, true), RESTS);
        assert_eq!(rest.tell(Dark, false), None);
        assert_eq!(rest.tell(Locked, false), GOES_ON);
        assert_eq!(rest.tell(Locked, false), None);
    }

    #[test]
    fn a_screen_can_get_dark_again_without_a_word_that_it_was_lit() {
        let mut rest = Rest::default();
        assert_eq!(rest.tell(Dark, true), RESTS);
        // Somebody is back, which nobody has said. Whatever else is over does not matter.
        assert_eq!(rest.tell(Locked, false), None);
        assert_eq!(rest.tell(Away, false), None);
        assert_eq!(rest.tell(Dark, true), RESTS);
        assert_eq!(rest.tell(Dark, false), GOES_ON);
    }
}
