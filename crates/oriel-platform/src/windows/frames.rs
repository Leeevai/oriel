//! Frames that come in step with the screen, while something moves.

use super::window::FRAME;
use std::{
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo},
    System::Performance::QueryPerformanceFrequency,
    UI::WindowsAndMessaging::PostMessageW,
};

/// How long a frame takes on most screens, in seconds.
const USUAL: f64 = 1.0 / 60.0;

/// What the main thread shares with the one that waits for the screen.
#[derive(Default)]
struct Shared {
    /// How long a frame takes, while frames are wanted.
    wanted: Mutex<Option<Duration>>,
    changed: Condvar,
    /// Whether the main thread has yet to paint the frame it was asked for.
    asked: AtomicBool,
    /// When the system last put everything on the screen.
    shown: Mutex<Option<Instant>>,
}

/// Asks for a frame each time the system has put everything on the screen. The
/// thread for that sleeps while no frames are wanted.
pub(crate) struct Frames {
    window: HWND,
    shared: Arc<Shared>,
    /// Whether the thread exists.
    started: bool,
    /// How long a frame takes, while frames are wanted.
    period: Option<Duration>,
}

impl Frames {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            shared: Arc::default(),
            started: false,
            period: None,
        }
    }

    /// Starts asking for frames, or stops doing so.
    pub fn run(&mut self, on: bool) {
        if on == self.period.is_some() {
            return;
        }
        // The screen may be another one by now.
        self.period = on.then(period);
        if on && !self.started {
            let (shared, window) = (self.shared.clone(), self.window.0 as isize);
            let thread = thread::Builder::new().name("frames".into());
            self.started = thread.spawn(move || ask(&shared, window)).is_ok();
        }
        *lock(&self.shared.wanted) = self.period;
        self.shared.changed.notify_one();
    }

    /// Takes a frame that was asked for. Says in how many seconds it will be seen,
    /// or nothing if frames are not wanted any more.
    pub fn take(&self) -> Option<f64> {
        self.shared.asked.store(false, Ordering::Release);
        let since = lock(&self.shared.shown).map_or(Duration::ZERO, |shown| shown.elapsed());
        Some(self.period?.saturating_sub(since).as_secs_f64())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks the main thread for frames, for as long as the program runs.
fn ask(shared: &Shared, window: isize) {
    let window = HWND(window as *mut _);
    let mut last = Instant::now();
    loop {
        let period = {
            let mut wanted = lock(&shared.wanted);
            loop {
                match *wanted {
                    Some(period) => break period,
                    None => {
                        let changed = shared.changed.wait(wanted);
                        wanted = changed.unwrap_or_else(PoisonError::into_inner);
                    }
                }
            }
        };
        let waited = unsafe { DwmFlush() }.is_ok();
        // It comes back at once when there is nothing to wait for, such as while
        // the screen is dark.
        let since = last.elapsed();
        if !waited || since < period / 2 {
            thread::sleep(period.saturating_sub(since));
        }
        last = Instant::now();
        *lock(&shared.shown) = Some(last);
        // One at a time is enough, however long it takes to paint.
        if !shared.asked.swap(true, Ordering::AcqRel) {
            let sent = unsafe { PostMessageW(Some(window), FRAME, WPARAM(0), LPARAM(0)) };
            if sent.is_err() {
                shared.asked.store(false, Ordering::Release);
            }
        }
    }
}

/// How long there is between two frames.
fn period() -> Duration {
    let mut timing = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let mut ticks = 0;
    let known = unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut timing).is_ok()
            && QueryPerformanceFrequency(&mut ticks).is_ok()
    };
    let period = timing.qpcRefreshPeriod as f64 / ticks as f64;
    let sound = known && (0.001..0.1).contains(&period);
    Duration::from_secs_f64(if sound { period } else { USUAL })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_only_taken_while_they_are_wanted() {
        // Nobody gets messages for this window, so nothing is asked for.
        let mut frames = Frames::new(HWND::default());
        assert_eq!(frames.take(), None);
        frames.run(true);
        let ahead = frames.take().unwrap();
        assert!((0.0..0.1).contains(&ahead), "{ahead}");
        // The thread needs a while to begin when the computer is busy.
        let end = Instant::now() + Duration::from_secs(20);
        while lock(&frames.shared.shown).is_none() {
            assert!(Instant::now() < end, "the screen goes on");
            thread::sleep(Duration::from_millis(5));
        }
        frames.run(false);
        assert_eq!(frames.take(), None);
    }
}
