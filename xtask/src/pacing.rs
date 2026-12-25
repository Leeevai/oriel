//! How evenly the frames of every movement come on a real display.

use crate::{
    frames::{Desk, MOVEMENTS, Meanwhile},
    sample,
};
use oriel_core::settings::Settings;
use oriel_platform::{Event, Frame, Handler, Host, Message};
use std::time::{Duration, Instant};

/// Seconds between two movements, to let everything come to rest.
const PAUSE: f64 = 0.4;
/// Seconds after which it gives up, because the display does not ask for frames.
const PATIENCE: u64 = 60;

/// Plays every movement in a window and prints how their frames came.
pub fn run() -> Result<(), String> {
    println!(
        "{:28} {:>7} {:>9} {:>9} {:>7} {:>9}",
        "", "frames", "mean ms", "worst ms", "missed", "work ms"
    );
    oriel_platform::run(Pacing {
        desk: Desk::new(sample::state(Settings::default(), 2.0)),
        next: 0,
        began: 0.0,
        steps: 0,
        seen: Vec::new(),
        work: 0.0,
    })
}

struct Pacing {
    desk: Desk,
    /// The movement that comes after this one.
    next: usize,
    /// When this one began.
    began: f64,
    steps: usize,
    /// When each of its frames was seen.
    seen: Vec<f64>,
    /// Seconds that went into painting and showing them.
    work: f64,
}

impl Pacing {
    fn report(&self) {
        let gaps: Vec<f64> = self
            .seen
            .windows(2)
            .map(|pair| (pair[1] - pair[0]) * 1000.0)
            .collect();
        let count = gaps.len().max(1) as f64;
        let least = gaps.iter().copied().fold(f64::MAX, f64::min);
        let missed: f64 = gaps.iter().map(|gap| (gap / least).round() - 1.0).sum();
        println!(
            "{:28} {:7} {:9.2} {:9.2} {:7} {:9.2}",
            MOVEMENTS[self.next - 1].name,
            self.seen.len(),
            gaps.iter().sum::<f64>() / count,
            gaps.iter().copied().fold(0.0, f64::max),
            missed,
            self.work * 1000.0 / self.seen.len().max(1) as f64,
        );
    }

    fn show(&mut self, host: &mut dyn Host) {
        let desk = &mut self.desk;
        let window = desk.shell.window(&desk.state, desk.now);
        let changed = desk.shell.paint(&desk.state, &mut desk.target, desk.now);
        host.present(&Frame {
            display: 0,
            area: window,
            body: desk.shell.body(desk.now),
            beside: desk.shell.beside(desk.now),
            pixels: &desk.target,
            changed: &changed,
        });
    }
}

impl Handler for Pacing {
    fn start(&mut self, host: &mut dyn Host) {
        let proxy = host.proxy();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(PATIENCE));
            proxy.send(Message::Note("the display does not ask for frames".into()));
        });
        if let Some(display) = host.displays().first() {
            self.desk.state.screen = display.screen;
        }
        self.began = host.now();
        host.wake_at(Some(self.began));
    }

    fn wake(&mut self, host: &mut dyn Host) {
        let now = host.now();
        self.desk.now = now;
        let lasted = now - self.began;
        let current = self.next.checked_sub(1).map(|at| &MOVEMENTS[at]);
        let seconds = current.map_or(0.0, |movement| movement.seconds);
        if lasted < seconds {
            let clock = Instant::now();
            self.desk.go_on(self.steps);
            self.show(host);
            self.work += clock.elapsed().as_secs_f64();
            self.seen.push(now);
            self.steps += 1;
        } else if lasted < seconds + PAUSE {
            self.show(host);
        } else {
            if current.is_some() {
                self.report();
            }
            let Some(movement) = MOVEMENTS.get(self.next) else {
                host.quit();
                return;
            };
            self.next += 1;
            (self.began, self.steps, self.work) = (now, 0, 0.0);
            self.seen.clear();
            self.desk.meanwhile = Meanwhile::Nothing;
            (movement.start)(&mut self.desk);
        }
        // Frames are asked for all the time, to see whether one is missing.
        host.wake_at(Some(now));
    }

    fn message(&mut self, host: &mut dyn Host, message: Message) {
        if let Message::Note(note) = message {
            eprintln!("{note}");
            host.quit();
        }
    }

    fn event(&mut self, _host: &mut dyn Host, _event: Event) {}

    fn displays_changed(&mut self, _host: &mut dyn Host) {}

    fn stop(&mut self, _host: &mut dyn Host) {}
}
