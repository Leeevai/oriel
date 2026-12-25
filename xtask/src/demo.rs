//! A short film of the panel while somebody uses it, for the README.
//!
//! It is written as numbered pictures. Programs such as ffmpeg make one file of them:
//! `ffmpeg -framerate 30 -i target/demo/%03d.png -loop 0 -q:v 80 docs/images/demo.webp`

use crate::{sample, shots::on_wallpaper};
use oriel_core::{media::MediaCommand, settings::Settings};
use oriel_draw::{Cache, Canvas, Color, Path, Picture, Pixmap, Point, Rect, Size};
use oriel_ui::{Action, Button, Event, Key, Modifiers, News, Shell, State};
use std::{fs, io, path::Path as FilePath};

/// Frames of the film in a second.
const RATE: u32 = 30;
/// How often the panel is painted for each of them.
const STEPS: u32 = 4;
const SCALE: f32 = 1.5;
/// The part of the screen that is shown.
const VIEW: Size = Size { w: 660.0, h: 330.0 };
/// How long the pointer takes to get somewhere, and typing a letter, in seconds.
const WAY: f64 = 0.45;
const LETTER: f64 = 0.13;
/// How long the film is, in seconds.
const LENGTH: f64 = 14.0;
/// Where the pointer rests, at the end as at the beginning.
const REST: (f32, f32) = (560.0, 250.0);

enum Act {
    /// Moves the pointer to a point in the view.
    Go(f32, f32),
    Click,
    Type(&'static str),
    Enter,
}

/// What happens, and when, in seconds.
const STORY: &[(f64, Act)] = &[
    (0.6, Act::Go(330.0, 12.0)),
    // The button for the next track.
    (2.1, Act::Go(381.0, 131.0)),
    (2.7, Act::Click),
    // The stats, the clipboard and the launcher.
    (4.3, Act::Go(285.0, 18.0)),
    (4.8, Act::Click),
    (6.4, Act::Go(157.0, 18.0)),
    (6.9, Act::Click),
    (7.4, Act::Go(250.0, 157.0)),
    (8.5, Act::Go(189.0, 18.0)),
    (9.0, Act::Click),
    (9.6, Act::Type("80 + 10%")),
    (10.9, Act::Go(REST.0, REST.1)),
    (11.8, Act::Enter),
];

/// Writes every frame of the film into a folder.
pub fn all(folder: &FilePath) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut scene = Scene::new();
    for frame in 0..(LENGTH * f64::from(RATE)) as u32 {
        for step in 0..STEPS {
            let steps = f64::from(frame * STEPS + step);
            scene.go_on(steps / f64::from(RATE * STEPS));
        }
        fs::write(
            folder.join(format!("{frame:03}.png")),
            scene.show().to_png(),
        )?;
    }
    Ok(())
}

struct Scene {
    state: State,
    shell: Shell,
    window: Pixmap,
    now: f64,
    /// Where the pointer comes from, where it goes, and since when.
    way: (Point, Point, f64),
    /// The next part of the story.
    next: usize,
    /// What is still to be typed, and when the next letter is.
    text: (&'static str, f64),
    /// How often the computer was measured.
    measured: u32,
    /// The time at the beginning.
    unix: u64,
}

impl Scene {
    fn new() -> Self {
        let state = sample::state(Settings::default(), SCALE);
        let place = Point::new(REST.0, REST.1);
        Self {
            shell: Shell::new(&state),
            unix: state.unix,
            state,
            window: Pixmap::new(0, 0),
            now: 0.0,
            way: (place, place, 0.0),
            next: 0,
            text: ("", 0.0),
            measured: 0,
        }
    }

    /// Where the pointer is, in the view.
    fn pointer(&self) -> Point {
        let (from, to, since) = self.way;
        let part = ((self.now - since) / WAY).clamp(0.0, 1.0) as f32;
        let part = part * part * (3.0 - 2.0 * part);
        let mix = |from: f32, to: f32| from + (to - from) * part;
        Point::new(mix(from.x, to.x), mix(from.y, to.y))
    }

    fn tell(&mut self, event: Event) {
        self.shell.handle(&self.state, Some(event), self.now);
    }

    /// Lets time pass until `now`.
    fn go_on(&mut self, now: f64) {
        self.now = now;
        let time = self.unix + (now * 1000.0) as u64;
        self.state.set_time(time, 0);
        while let Some((_, act)) = STORY.get(self.next).filter(|(at, _)| *at <= now) {
            self.next += 1;
            match act {
                Act::Go(x, y) => self.way = (self.pointer(), Point::new(*x, *y), now),
                Act::Type(text) => self.text = (text, now),
                Act::Enter => self.tell(Event::Key {
                    key: Key::Enter,
                    held: Modifiers::default(),
                }),
                Act::Click => {
                    self.tell(Event::Pressed {
                        button: Button::Primary,
                        clicks: 1,
                        held: Modifiers::default(),
                    });
                    self.tell(Event::Released(Button::Primary));
                }
            }
        }
        let mut letters = self.text.0.chars();
        if self.text.1 <= now
            && let Some(letter) = letters.next()
        {
            self.text = (letters.as_str(), now + LETTER);
            self.tell(Event::Typed(letter.into()));
        }
        // The view shows the middle of the screen.
        let at = self.pointer();
        let left = (self.state.screen.size.w - VIEW.w) / 2.0;
        self.tell(Event::Moved(Point::new(left + at.x, at.y)));
        if now >= f64::from(self.measured + 1) * 0.5 {
            self.measured += 1;
            sample::measure(&mut self.state, 60 + self.measured, now);
            self.shell.handle(&self.state, None, now);
        }
        for action in self.shell.take_actions() {
            self.obey(action);
        }
        self.shell.paint(&self.state, &mut self.window, now);
    }

    /// Does what the program would do.
    fn obey(&mut self, action: Action) {
        match action {
            Action::Media(MediaCommand::Next) => {
                sample::play_other(&mut self.state);
                self.shell.handle(&self.state, None, self.now);
            }
            Action::Close => self.shell.close(&self.state, self.now),
            Action::Copy(text) => {
                let copied = News::Copied(text);
                self.shell.tell(&self.state, copied, 1.6, self.now);
            }
            _ => {}
        }
    }

    /// The panel on the screen, with the pointer.
    fn show(&mut self) -> Pixmap {
        let window = self.shell.window(&self.state, self.now);
        let screen = &self.state.screen;
        let panel = on_wallpaper(self.window.clone(), window, VIEW, screen);
        let mut frame = Pixmap::new(panel.width(), panel.height());
        let (area, mut cache) = (frame.bounds(), Cache::new());
        let mut canvas = Canvas::new(&mut frame, &mut cache, SCALE, area);
        let view = Rect::new(0.0, 0.0, VIEW.w, VIEW.h);
        canvas.picture(view, 0.0, &Picture::new(panel));
        let tip = self.pointer();
        canvas.shift(tip.x, tip.y);
        canvas.fill_path(&outline(&ARROW), Color::WHITE);
        canvas.fill_path(&outline(&INSIDE), Color::BLACK);
        frame
    }
}

/// The pointer: an arrow with a light edge.
const ARROW: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 17.0),
    (3.9, 13.4),
    (6.4, 19.2),
    (9.3, 18.0),
    (6.8, 12.3),
    (12.0, 12.3),
];
const INSIDE: [(f32, f32); 7] = [
    (1.1, 2.7),
    (1.1, 14.5),
    (4.3, 11.5),
    (7.0, 17.7),
    (7.9, 17.3),
    (5.2, 11.2),
    (9.4, 11.2),
];

fn outline(corners: &[(f32, f32)]) -> Path {
    let mut path = Path::new();
    path.move_to(Point::new(corners[0].0, corners[0].1));
    for (x, y) in &corners[1..] {
        path.line_to(Point::new(*x, *y));
    }
    path.close();
    path
}
