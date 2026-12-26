//! The time that movements go by.

use std::time::Instant;

/// Without a frame for this long, frames do not come by themselves any more.
/// The display may sleep, or be gone.
const LOST: f64 = 0.1;

/// Time since the start. While frames come from the display, it is the time at
/// which the frame that is painted will be seen, and it never goes back.
pub(crate) struct Clock {
    started: Instant,
    seen: f64,
    /// When the last frame was due, while the display asks for them.
    stepped: Option<f64>,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            seen: 0.0,
            stepped: None,
        }
    }

    /// The time that really has passed, in seconds.
    pub fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The time to paint for.
    pub fn now(&self) -> f64 {
        self.elapsed().max(self.seen)
    }

    /// How far that is ahead of the time that really has passed.
    pub fn ahead(&self) -> f64 {
        (self.seen - self.elapsed()).max(0.0)
    }

    /// The display starts asking for frames, or stops.
    pub fn run(&mut self, on: bool) {
        let elapsed = self.elapsed();
        self.stepped = on.then(|| self.stepped.unwrap_or(elapsed));
    }

    /// The display asks for a frame that will be seen `ahead` seconds from now.
    pub fn step(&mut self, ahead: f64) {
        let elapsed = self.elapsed();
        self.stepped = Some(elapsed);
        if (0.0..LOST).contains(&ahead) {
            self.seen = self.seen.max(elapsed + ahead);
        }
    }

    /// Whether the display will ask for the next frame soon.
    pub fn in_step(&self) -> bool {
        self.stepped
            .is_some_and(|last| self.elapsed() - last < LOST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_painted_for_the_time_it_is_seen() {
        let mut clock = Clock::new();
        let before = clock.now();
        clock.step(0.05);
        let now = clock.now();
        assert!(now >= before + 0.05, "{before} {now}");
        assert!(clock.ahead() > 0.0 && clock.ahead() <= 0.05);
        clock.step(0.0);
        assert!(clock.now() >= now, "it does not go back");
        clock.step(30.0);
        assert!(clock.now() < 10.0, "nobody knows what is seen that late");
    }

    #[test]
    fn frames_that_stop_coming_are_not_waited_for() {
        let mut clock = Clock::new();
        assert!(!clock.in_step());
        clock.run(true);
        assert!(clock.in_step());
        clock.started -= std::time::Duration::from_secs(1);
        assert!(!clock.in_step(), "the display went to sleep");
        assert_eq!(clock.ahead(), 0.0);
        clock.step(0.0);
        assert!(clock.in_step());
        clock.run(false);
        assert!(!clock.in_step());
    }
}
