//! How long frames take to paint, for every movement of the panel.
//!
//! The panel is painted without a window, as if a display asked for a frame 120
//! times a second. What a frame costs beyond that is up to the system.

use crate::sample;
use oriel_core::{
    clipboard::ClipContent,
    settings::{Page, Settings},
};
use oriel_draw::{Pixmap, Point};
use oriel_ui::{Event, Shell, State, View};
use std::time::Instant;

/// Frames of a fast display in a second.
const RATE: f64 = 120.0;
const SCALE: f32 = 2.0;

/// Paints every movement and prints what its frames took.
pub fn all() {
    println!(
        "{:28} {:>7} {:>9} {:>9} {:>9} {:>9}",
        "", "frames", "mean ms", "95% ms", "worst ms", "% of core"
    );
    let mut desk = Desk::new();
    desk.play("open, nothing cached", 0.7, |desk| desk.show(Page::Home));
    desk.play("close", 0.7, Desk::close);
    desk.play("open again", 0.7, |desk| desk.show(Page::Home));
    desk.play("rest on the home page", 10.0, |_| {});
    for (name, page) in [
        ("turn to the shelf", Page::Shelf),
        ("turn to the clipboard", Page::Clipboard),
        ("turn to the stats", Page::Stats),
    ] {
        desk.play(name, 0.7, |desk| desk.show(page));
    }
    desk.play("turn to the settings", 0.7, |desk| {
        desk.open(View::Settings);
    });
    desk.show(Page::Clipboard);
    desk.play("scroll the clipboard", 2.0, |desk| desk.scrolling = true);
    desk.play("point at the clipboard", 2.0, |desk| desk.pointing = true);
    desk.play("close again", 0.7, Desk::close);
    desk.play("closed, music playing", 10.0, |_| {});
}

struct Desk {
    state: State,
    shell: Shell,
    target: Pixmap,
    now: f64,
    scrolling: bool,
    pointing: bool,
}

impl Desk {
    fn new() -> Self {
        let mut state = sample::state(Settings::default(), SCALE);
        // A long history, as it is after a few days.
        for number in 0..2000_u32 {
            let text = format!("Line {number} of something that was copied from somewhere");
            let then = state.unix - 1_000 * u64::from(2000 - number);
            state
                .clips
                .push(ClipContent::Text { text }, Some("Notes".into()), then);
        }
        Self {
            shell: Shell::new(&state),
            state,
            target: Pixmap::new(0, 0),
            now: 0.0,
            scrolling: false,
            pointing: false,
        }
    }

    fn open(&mut self, view: View) {
        self.shell.open(&self.state, Some(view), true, self.now);
    }

    fn show(&mut self, page: Page) {
        self.open(View::Page(page));
    }

    fn close(&mut self) {
        self.shell.close(&self.state, self.now);
    }

    /// Starts something and paints for some seconds.
    fn play(&mut self, name: &str, seconds: f64, start: impl FnOnce(&mut Self)) {
        let began = self.now;
        let (mut took, mut all) = (Vec::new(), 0.0);
        let clock = Instant::now();
        start(self);
        let mut extra = clock.elapsed().as_secs_f64();
        let steps = (seconds * RATE) as usize;
        for step in 0..steps {
            self.now = began + step as f64 / RATE;
            let clock = Instant::now();
            self.move_pointer(step);
            let due = self
                .shell
                .next_wake()
                .is_some_and(|at| at <= self.now + 0.004);
            let painted = due
                && !self
                    .shell
                    .paint(&self.state, &mut self.target, self.now)
                    .is_empty();
            let spent = clock.elapsed().as_secs_f64() + std::mem::take(&mut extra);
            all += spent;
            if painted {
                took.push(spent * 1000.0);
            }
        }
        (self.scrolling, self.pointing) = (false, false);
        // Let everything come to rest before the next one.
        for _ in 0..200 {
            self.now += 1.0 / RATE;
            self.shell.paint(&self.state, &mut self.target, self.now);
        }
        took.sort_by(f64::total_cmp);
        let mean = took.iter().sum::<f64>() / took.len().max(1) as f64;
        let at = |share: f64| took.get((took.len() as f64 * share) as usize).copied();
        println!(
            "{name:28} {:7} {mean:9.2} {:9.2} {:9.2} {:9.2}",
            took.len(),
            at(0.95).unwrap_or(0.0),
            took.last().copied().unwrap_or(0.0),
            100.0 * all / seconds,
        );
    }

    /// Two fingers on the trackpad, or a pointer that wanders over the rows.
    fn move_pointer(&mut self, step: usize) {
        let body = self.shell.body(self.now);
        let middle = Point::new(body.x + body.w * 0.4, body.y + body.h * 0.6);
        let event = if self.scrolling {
            if step == 0 {
                Event::Moved(middle)
            } else {
                Event::Scrolled {
                    dx: 0.0,
                    dy: -14.0,
                    exact: true,
                }
            }
        } else if self.pointing {
            let along = (step as f32 * 0.05).sin();
            Event::Moved(Point::new(middle.x, middle.y + along * body.h * 0.25))
        } else {
            return;
        };
        self.shell.handle(&self.state, Some(event), self.now);
    }
}
