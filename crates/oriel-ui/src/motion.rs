//! Movement over time.

/// The time between two frames of a movement, in seconds.
pub const FRAME: f64 = 1.0 / 60.0;

/// A value on its way to another one: quick at first, then slower.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tween {
    from: f32,
    to: f32,
    start: f64,
    seconds: f32,
}

impl Tween {
    /// A value that rests.
    pub fn resting(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            ..Self::default()
        }
    }

    /// Where it is going.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Turns towards another value, starting from where it is now.
    pub fn go(&mut self, to: f32, seconds: f32, now: f64) {
        *self = Self {
            from: self.at(now),
            to,
            start: now,
            seconds,
        };
    }

    pub fn at(&self, now: f64) -> f32 {
        let left = 1.0 - self.share(now);
        self.to + (self.from - self.to) * left * left * left
    }

    pub fn is_done(&self, now: f64) -> bool {
        self.from == self.to || self.share(now) >= 1.0
    }

    fn share(&self, now: f64) -> f32 {
        if self.seconds <= 0.0 {
            return 1.0;
        }
        ((now - self.start) as f32 / self.seconds).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tween_goes_from_one_value_to_another() {
        let mut tween = Tween::resting(1.0);
        assert!(tween.is_done(5.0));
        tween.go(3.0, 2.0, 10.0);
        assert_eq!(
            (tween.at(10.0), tween.at(12.0), tween.at(99.0)),
            (1.0, 3.0, 3.0)
        );
        assert!(tween.at(11.0) > 2.0, "most of the way is done early");
        assert!(!tween.is_done(11.0) && tween.is_done(12.0));
    }

    #[test]
    fn a_tween_that_turns_does_not_jump() {
        let mut tween = Tween::resting(0.0);
        tween.go(1.0, 1.0, 0.0);
        let before = tween.at(0.3);
        tween.go(0.0, 1.0, 0.3);
        assert_eq!(tween.at(0.3), before);
        assert_eq!(tween.target(), 0.0);
    }

    #[test]
    fn without_time_it_is_there_at_once() {
        let mut tween = Tween::resting(0.0);
        tween.go(1.0, 0.0, 4.0);
        assert_eq!(tween.at(4.0), 1.0);
        assert!(tween.is_done(4.0));
    }
}
