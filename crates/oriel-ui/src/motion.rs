//! Movement over time.

/// The shortest time between two frames of a movement, in seconds. How many
/// there really are is up to the display.
pub const FRAME: f64 = 1.0 / 240.0;

/// How far something slow may move at once, in logical units. Nobody can see that it
/// does not move all the time.
pub const STEP: f32 = 0.25;

/// When to paint something again that is `at` some place at every time, and rests from
/// `end` on. That is the next frame, or a later one if nobody could see the difference.
pub fn next_frame(now: f64, end: f64, at: impl Fn(f64) -> f32) -> f64 {
    let (here, mut time) = (at(now), now + FRAME);
    while time < end && (at(time) - here).abs() < STEP {
        time += FRAME;
    }
    if time < now + 1.5 * SHARED {
        return time;
    }
    // Things that move at the same time share their frames.
    (time / SHARED).ceil() * SHARED
}

/// The time between frames that slow things share, in seconds.
const SHARED: f64 = 1.0 / 60.0;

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

    /// When it is there.
    pub fn end(&self) -> f64 {
        self.start + f64::from(self.seconds)
    }

    fn share(&self, now: f64) -> f32 {
        if self.seconds <= 0.0 {
            return 1.0;
        }
        ((now - self.start) as f32 / self.seconds).clamp(0.0, 1.0)
    }
}

/// A value pulled to its target by a spring. It keeps its speed when the
/// target changes on the way.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    /// Distance from the target and speed at `start`.
    offset: f32,
    speed: f32,
    target: f32,
    start: f64,
    /// Seconds of one swing.
    period: f32,
    /// 1 settles without passing the target. Less passes it and comes back.
    damping: f32,
}

impl Spring {
    /// A spring at rest.
    pub fn resting(value: f32) -> Self {
        Self {
            offset: 0.0,
            speed: 0.0,
            target: value,
            start: 0.0,
            period: 0.0,
            damping: 1.0,
        }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Pulls towards `target` from now on. A period of 0 gets there at once.
    pub fn pull(&mut self, target: f32, period: f32, damping: f32, now: f64) {
        let (value, speed) = self.state(now);
        let offset = value - target;
        *self = Self {
            offset,
            speed,
            target,
            start: now,
            period,
            damping,
        };
    }

    /// Where it is. Once it is done, that is exactly where it was going, so that
    /// nothing moves any more when it is painted again much later.
    pub fn at(&self, now: f64) -> f32 {
        if self.is_done(now) {
            self.target
        } else {
            self.state(now).0
        }
    }

    /// Whether it stopped, as far as anybody can see.
    pub fn is_done(&self, now: f64) -> bool {
        let (value, speed) = self.state(now);
        (value - self.target).abs() < 0.05 && speed.abs() < 1.5
    }

    /// The exact solution, so it does not matter when frames are drawn.
    fn state(&self, now: f64) -> (f32, f32) {
        let time = (now - self.start).max(0.0) as f32;
        if self.period <= 0.0 {
            return (self.target, 0.0);
        }
        let omega = std::f32::consts::TAU / self.period;
        let (offset, speed) = (self.offset, self.speed);
        let decay = (-self.damping * omega * time).exp();
        if self.damping >= 1.0 {
            let slope = speed + omega * offset;
            let value = (offset + slope * time) * decay;
            (self.target + value, slope * decay - omega * value)
        } else {
            let swing = omega * (1.0 - self.damping * self.damping).sqrt();
            let pull = self.damping * omega;
            let side = (speed + pull * offset) / swing;
            let (sin, cos) = (swing * time).sin_cos();
            let value = (offset * cos + side * sin) * decay;
            let turn = swing * (side * cos - offset * sin) * decay;
            (self.target + value, turn - pull * value)
        }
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
    fn what_is_slow_is_painted_less_often() {
        let frames = |length: f32| {
            let mut tween = Tween::resting(0.0);
            tween.go(1.0, 0.6, 7.0);
            let at = |now: f64| tween.at(now) * length;
            let (mut now, mut frames) = (7.0, 0);
            while !tween.is_done(now) {
                let next = next_frame(now, tween.end(), at);
                assert!(next > now && next < tween.end() + 0.03);
                let moved = at(next) - at(now);
                assert!(moved < length / 40.0 || moved < 3.0 * STEP, "{moved}");
                (now, frames) = (next, frames + 1);
            }
            frames
        };
        assert!(frames(4000.0) > 100, "all frames of something quick");
        assert!((4..=10).contains(&frames(2.0)), "{}", frames(2.0));
        assert_eq!(frames(0.1), 1, "only the last one");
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

    #[test]
    fn springs_reach_their_target() {
        for damping in [1.0, 0.7] {
            let mut spring = Spring::resting(100.0);
            spring.pull(500.0, 0.4, damping, 1.0);
            assert_eq!(spring.at(1.0), 100.0);
            assert!(!spring.is_done(1.05));
            assert!(spring.is_done(2.5), "{damping}: {}", spring.at(2.5));
            let frames = (0..400).map(|frame| 1.0 + f64::from(frame) / 240.0);
            let end = frames.into_iter().find(|now| spring.is_done(*now)).unwrap();
            assert_eq!(spring.at(end), 500.0, "{damping}: the last frame is exact");
            let before = spring.at(end - 1.0 / 240.0);
            assert!((before - 500.0).abs() < 0.1, "{damping}: nothing jumps");
        }
    }

    #[test]
    fn only_loose_springs_pass_their_target() {
        let furthest = |damping: f32| {
            let mut spring = Spring::resting(0.0);
            spring.pull(100.0, 0.4, damping, 0.0);
            (0..100)
                .map(|i| spring.at(f64::from(i) * 0.01))
                .fold(0.0, f32::max)
        };
        assert!(furthest(1.0) <= 100.0);
        assert!((101.0..110.0).contains(&furthest(0.7)), "{}", furthest(0.7));
    }

    #[test]
    fn a_spring_keeps_its_speed_when_it_turns() {
        for damping in [1.0, 0.7] {
            let mut spring = Spring::resting(0.0);
            spring.pull(100.0, 0.5, damping, 0.0);
            let (before, after) = (spring.at(0.099), spring.at(0.1));
            spring.pull(20.0, 0.5, damping, 0.1);
            assert!((spring.at(0.1) - after).abs() < 1e-3);
            let step = spring.at(0.101) - spring.at(0.1);
            assert!((step - (after - before)).abs() < 0.05, "{damping}: {step}");
        }
    }

    #[test]
    fn a_spring_without_a_period_jumps() {
        let mut spring = Spring::resting(0.0);
        spring.pull(7.0, 0.0, 1.0, 3.0);
        assert_eq!(spring.at(3.0), 7.0);
        assert!(spring.is_done(3.0));
    }
}
