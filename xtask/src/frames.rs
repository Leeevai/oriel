//! How long frames take to paint, for every movement of the panel.
//!
//! The panel is painted without a window, as if a display asked for a frame 120
//! times a second. What a frame costs beyond that is up to the system.

use crate::sample;
use oriel_core::{
    clipboard::ClipContent,
    counters::Command,
    settings::{self, Closing, Kind, Opening, Page, Settings, Turning, Visualizer},
    timers::{self, Plan, Timers},
    translate::Question,
};
use oriel_draw::{Picture, Pixmap, Point};
use oriel_ui::{Action, Button, Camera, Event, Key, Modifiers, News, Shell, State, View};
use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

/// Frames of a fast display in a second.
pub(crate) const RATE: f64 = 120.0;
const SCALE: f32 = 2.0;
/// Pictures of a camera in a second.
const FILM: f64 = 30.0;

/// Something the panel does, and for how many seconds to watch it.
pub(crate) struct Movement {
    pub name: &'static str,
    pub seconds: f64,
    pub start: fn(&mut Desk),
}

const fn movement(name: &'static str, seconds: f64, start: fn(&mut Desk)) -> Movement {
    Movement {
        name,
        seconds,
        start,
    }
}

/// Everything that moves, one after the other.
pub(crate) const MOVEMENTS: &[Movement] = &[
    movement("open, nothing cached", 0.7, |desk| desk.show(Page::Home)),
    movement("close", 0.7, Desk::close),
    movement("open again", 0.7, |desk| desk.show(Page::Home)),
    movement("rest on the home page", 5.0, |_| {}),
    movement("another track", 0.7, |desk| {
        desk.change(sample::play_other);
    }),
    movement("the first track again", 0.7, |desk| {
        desk.change(sample::play_first);
    }),
    movement("turn to the shelf", 0.7, |desk| desk.show(Page::Shelf)),
    movement("turn to the stats", 0.7, |desk| desk.show(Page::Stats)),
    movement("turn to the settings", 0.7, |desk| {
        desk.open(View::Settings)
    }),
    movement("another section", 0.7, Desk::choose_section),
    movement("change the width", 3.0, |desk| {
        desk.change_size("panel.width", 124.0);
    }),
    movement("change the closed width", 3.0, |desk| {
        desk.change_size("panel.idle_width", 264.0);
    }),
    movement("open a colour picker", 0.7, Desk::pick_color),
    movement("pull a colour", 3.0, |desk| desk.pull(340.0, 150.0)),
    movement("pull its hue", 3.0, |desk| desk.pull(340.0, 218.0)),
    movement("close the colour picker", 0.7, |desk| {
        let (key, held) = (Key::Escape, Modifiers::default());
        desk.send(Event::Key { key, held });
    }),
    movement("turn to the launcher", 0.7, |desk| {
        desk.send(Event::Left);
        desk.show(Page::Launcher);
    }),
    movement("turn to the calendar", 0.7, |desk| {
        desk.show(Page::Calendar);
    }),
    movement("turn to the notes", 0.7, |desk| desk.show(Page::Notes)),
    movement("turn to the timers", 0.7, |desk| desk.show(Page::Timers)),
    movement("start four countdowns", 0.7, Desk::count_down),
    movement("pause the first countdown", 0.7, |desk| {
        desk.change(|state| {
            let plan = Plan::new(&state.settings.timers);
            let id = state.timers.in_order()[0].id;
            let pause = timers::Command::Toggle(id);
            state.timers.obey(pause, state.unix, &plan);
        });
    }),
    movement("turn to the counters", 0.7, |desk| {
        desk.state.timers = Timers::default();
        desk.show(Page::Counters);
    }),
    movement("count something", 0.9, Desk::count),
    movement("turn to the translation", 0.7, |desk| {
        desk.show(Page::Translate);
    }),
    movement("wait for a translation", 2.0, Desk::translate),
    movement("open a long menu", 0.7, Desk::choose_language),
    movement("turn to the clipboard", 0.7, |desk| {
        desk.show(Page::Clipboard);
    }),
    movement("scroll the clipboard", 2.0, |desk| {
        desk.meanwhile = Meanwhile::Scroll;
    }),
    movement("point at the clipboard", 2.0, |desk| {
        desk.meanwhile = Meanwhile::Point;
    }),
    movement("turn to the mirror", 0.7, |desk| desk.show(Page::Mirror)),
    movement("the camera goes on", 0.7, Desk::look),
    movement("look into the mirror", 3.0, |desk| {
        desk.meanwhile = Meanwhile::Look;
    }),
    movement("the camera goes off", 0.7, |desk| {
        desk.change(|state| state.camera = Camera::Off);
    }),
    movement("close again", 0.7, Desk::close),
    movement("closed, music playing", 5.0, |_| {}),
    movement("another track while closed", 0.7, |desk| {
        desk.change(sample::play_other);
    }),
    movement("the music ends while closed", 0.7, Desk::end_music),
    movement("music begins while closed", 0.7, |desk| {
        desk.change(sample::play_first);
    }),
    movement("tell what was copied", 2.5, |desk| {
        let copied = News::Copied("Meet at the pier at six".into());
        desk.shell.tell(&desk.state, copied, 1.5, desk.now);
    }),
    movement("open with waves", 0.7, |desk| {
        desk.state.settings.player.home_visualizer = Visualizer::Wave;
        desk.show(Page::Home);
    }),
    movement("rest with waves", 5.0, |_| {}),
    movement("the music ends", 0.9, Desk::end_music),
    movement("rest without music", 5.0, |_| {}),
    movement("the music comes back", 0.7, |desk| {
        desk.change(sample::play_first);
    }),
    movement("slide up", 0.7, |desk| desk.close_by(Closing::Lift)),
    movement("slide down", 0.7, |desk| desk.open_by(Opening::Drop)),
    movement("zoom out", 0.7, |desk| desk.close_by(Closing::Zoom)),
    movement("zoom in", 0.7, |desk| desk.open_by(Opening::Zoom)),
    movement("fold", 0.7, |desk| desk.close_by(Closing::Fold)),
    movement("unfold", 0.7, |desk| desk.open_by(Opening::Unfold)),
    movement("fade out", 0.7, |desk| desk.close_by(Closing::Fade)),
    movement("fade in", 0.7, |desk| desk.open_by(Opening::Fade)),
    movement("push a page", 0.7, |desk| {
        desk.turn_by(Turning::Push, Page::Stats);
    }),
    movement("zoom to a page", 0.7, |desk| {
        desk.turn_by(Turning::Zoom, Page::Clipboard);
    }),
];

/// Paints every movement and prints what its frames took.
pub fn all() {
    println!(
        "{:28} {:>7} {:>9} {:>9} {:>9} {:>9}",
        "", "frames", "mean ms", "95% ms", "worst ms", "% of core"
    );
    let mut desk = Desk::new(sample::state(Settings::default(), SCALE));
    for movement in MOVEMENTS {
        desk.play(movement);
    }
}

/// What goes on during a movement.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Meanwhile {
    #[default]
    Nothing,
    /// Two fingers scroll.
    Scroll,
    /// The pointer wanders over the rows.
    Point,
    /// The camera sees something else all the time.
    Look,
    /// Somebody pulls something to the left and back a little, and lets go of it.
    Pull(Point),
}

/// The panel and a state to show, without a window.
pub(crate) struct Desk {
    pub state: State,
    pub shell: Shell,
    pub target: Pixmap,
    pub now: f64,
    pub meanwhile: Meanwhile,
    /// What the camera sees in turn.
    film: [Picture; 2],
    /// Which picture of the camera was the last one.
    shown: u64,
    /// What Oriel does on another thread, so that no frame waits for it.
    elsewhere: Duration,
}

impl Desk {
    pub fn new(mut state: State) -> Self {
        // A long history, as it is after a few days.
        for number in 0..2000_u32 {
            let text = format!("Line {number} of something that was copied from somewhere");
            let then = state.unix - 1_000 * u64::from(2000 - number);
            state
                .clips
                .push(ClipContent::plain(text), Some("Notes".into()), then);
        }
        Self {
            shell: Shell::new(&state),
            state,
            target: Pixmap::new(0, 0),
            now: 0.0,
            meanwhile: Meanwhile::Nothing,
            film: [(); 2].map(|()| sample::portrait(1260, 480)),
            shown: 0,
            elsewhere: Duration::ZERO,
        }
    }

    pub fn open(&mut self, view: View) {
        self.shell.open(&self.state, Some(view), self.now);
    }

    pub fn show(&mut self, page: Page) {
        self.open(View::Page(page));
    }

    pub fn close(&mut self) {
        self.shell.close(&self.state, self.now);
    }

    fn open_by(&mut self, way: Opening) {
        self.state.settings.appearance.opening = way;
        self.show(Page::Home);
    }

    fn close_by(&mut self, way: Closing) {
        self.state.settings.appearance.closing = way;
        self.close();
    }

    fn turn_by(&mut self, way: Turning, page: Page) {
        self.state.settings.appearance.turning = way;
        self.show(page);
    }

    /// Changes something as if the computer had said so.
    pub fn change(&mut self, change: fn(&mut State)) {
        let clock = Instant::now();
        change(&mut self.state);
        self.elsewhere = clock.elapsed();
        self.shell.handle(&self.state, None, self.now);
    }

    fn end_music(&mut self) {
        self.change(|state| (state.media, state.cover) = Default::default());
    }

    /// Shows what the camera sees.
    fn look(&mut self) {
        self.state.camera = Camera::On(self.film[0].clone());
        self.shell.handle(&self.state, None, self.now);
    }

    /// Types something to translate, and waits.
    fn translate(&mut self) {
        let text = "Guten Morgen! Wie war die Überfahrt?";
        let question = Question {
            text: text.into(),
            ..Question::default()
        };
        self.state.translation.asked = Some(question);
        let typed = Event::Typed(text.into());
        self.shell.handle(&self.state, Some(typed), self.now);
    }

    /// Clicks on the language that it is translated from.
    fn choose_language(&mut self) {
        self.click(40.0, 58.0);
    }

    /// Goes to the settings of the panel, the third section.
    fn choose_section(&mut self) {
        self.click(60.0, 36.0 + 34.0 + 28.0 * 2.5);
    }

    /// Takes hold of a slider in the settings of the panel, where it is now.
    fn change_size(&mut self, key: &str, y: f32) {
        let value = self.state.settings.get(key);
        let value = value.and_then(|value| value.as_f64());
        let kind = settings::entry(key).map(|entry| entry.kind);
        let (Some(value), Some(Kind::Number { min, max, .. })) = (value, kind) else {
            panic!("{key} has no slider");
        };
        let share = ((value - min) / (max - min)) as f32;
        self.pull(345.0 + 104.0 * share, y);
    }

    /// Opens the picker of the accent colour.
    fn pick_color(&mut self) {
        self.click(90.0, 52.0);
        self.send(Event::Typed("accent colour".into()));
        let width = self.shell.body(self.now).w;
        self.click(width - 43.0, 115.0);
    }

    /// Takes hold of something, to pull it.
    fn pull(&mut self, x: f32, y: f32) {
        let at = self.press(x, y);
        self.meanwhile = Meanwhile::Pull(at);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.press(x, y);
        self.send(Event::Released(Button::Primary));
    }

    /// Has the button go down somewhere on the panel.
    fn press(&mut self, x: f32, y: f32) -> Point {
        let body = self.shell.body(self.now);
        let at = Point::new(body.x + x, body.y + y);
        self.send(Event::Moved(at));
        self.send(Event::Pressed {
            button: Button::Primary,
            clicks: 1,
            held: Modifiers::default(),
        });
        at
    }

    /// Something happens to the window. What that changes in the settings counts at once.
    fn send(&mut self, event: Event) {
        self.shell.handle(&self.state, Some(event), self.now);
        for action in self.shell.take_actions() {
            if let Action::Set(key, value) = action {
                self.state.settings.set(key, &value);
                self.shell.handle(&self.state, None, self.now);
            }
        }
    }

    /// Starts countdowns.
    fn count_down(&mut self) {
        self.change(|state| {
            let plan = Plan::new(&state.settings.timers);
            for (name, minutes) in [("Bread", 45), ("Eggs", 10), ("Laundry", 50), ("Nap", 20)] {
                let (name, length) = (name.into(), minutes * 60_000);
                let add = timers::Command::Add { name, length };
                state.timers.obey(add, state.unix, &plan);
            }
        });
    }

    /// Counts the first thing that is counted one step further.
    fn count(&mut self) {
        let today = self.state.time.date();
        let id = self.state.counters.list[0].id;
        let step = Command::Step { id, back: false };
        self.state.counters.obey(step, today);
        self.shell.handle(&self.state, None, self.now);
    }

    /// Starts a movement and paints for as long as it takes.
    fn play(&mut self, movement: &Movement) {
        let Movement {
            name,
            seconds,
            start,
        } = movement;
        let began = self.now;
        let (mut took, mut all) = (Vec::new(), 0.0);
        let clock = Instant::now();
        start(self);
        let elsewhere = std::mem::take(&mut self.elsewhere);
        let mut extra = (clock.elapsed() - elsewhere).as_secs_f64();
        let steps = (seconds * RATE) as usize;
        for step in 0..steps {
            self.now = began + step as f64 / RATE;
            let clock = Instant::now();
            self.go_on(step);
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
        self.meanwhile = Meanwhile::Nothing;
        self.wait(1.7);
        took.sort_by(f64::total_cmp);
        let mean = took.iter().fold(0.0, |sum, one| sum + one) / took.len().max(1) as f64;
        let at = |share: f64| took.get((took.len() as f64 * share) as usize).copied();
        println!(
            "{name:28} {:7} {mean:9.2} {:9.2} {:9.2} {:9.2}",
            took.len(),
            at(0.95).unwrap_or(0.0),
            took.last().copied().unwrap_or(0.0),
            100.0 * all / seconds,
        );
    }

    /// Paints for some seconds.
    pub fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * RATE) as usize {
            self.now += 1.0 / RATE;
            self.paint();
        }
    }

    /// Goes on when everything has come to rest.
    pub fn rest(&mut self) {
        for _ in 0..3 {
            self.now += 2.0;
            self.paint();
        }
    }

    /// Paints what is due.
    pub fn paint(&mut self) {
        self.shell.paint(&self.state, &mut self.target, self.now);
    }

    /// Does the next step of what goes on.
    pub fn go_on(&mut self, step: usize) {
        let body = self.shell.body(self.now);
        let middle = Point::new(body.x + body.w * 0.4, body.y + body.h * 0.6);
        let event = match self.meanwhile {
            Meanwhile::Nothing => return,
            Meanwhile::Scroll if step == 0 => Event::Moved(middle),
            Meanwhile::Scroll => Event::Scrolled {
                dx: 0.0,
                dy: -14.0,
                exact: true,
            },
            Meanwhile::Point => {
                let along = (step as f32 * 0.05).sin();
                Event::Moved(Point::new(middle.x, middle.y + along * body.h * 0.25))
            }
            Meanwhile::Pull(from) if step < RATE as usize => {
                let along = (step as f32 / RATE as f32 * TAU).sin();
                return self.send(Event::Moved(Point::new(from.x - 30.0 * along, from.y)));
            }
            Meanwhile::Pull(from) => {
                self.meanwhile = Meanwhile::Nothing;
                self.send(Event::Moved(from));
                return self.send(Event::Released(Button::Primary));
            }
            Meanwhile::Look => {
                let number = (self.now * FILM) as u64;
                if std::mem::replace(&mut self.shown, number) != number {
                    let picture = &self.film[number as usize % self.film.len()];
                    self.state.camera = Camera::On(picture.clone());
                    self.shell.refresh(&self.state, self.now);
                }
                return;
            }
        };
        self.shell.handle(&self.state, Some(event), self.now);
    }
}
