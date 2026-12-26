//! Pictures of the panel for the documentation, drawn without a window.

pub mod heard;
mod looks;
mod sheets;

pub(crate) use looks::notch;

use crate::sample;
use oriel_core::settings::{Page, Settings};
use oriel_draw::{Cache, Canvas, Color, Paint, Picture, Pixmap, Point, Radii, Ramp, Rect, Size};
use oriel_ui::{Screen, Shell, State, View};
use std::{
    fs, io,
    num::NonZero,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

const SCALE: f32 = 2.0;

/// One picture of the panel.
#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    /// Height of the part of the screen that is shown.
    height: f32,
    view: Option<View>,
    /// What is special about it.
    change: fn(&mut State),
    /// What people do once it is open.
    act: fn(&mut Shell, &State, f64),
    scale: f32,
}

impl Shot {
    const fn new(name: &'static str, height: f32, view: Option<View>) -> Self {
        Self {
            name,
            height,
            view,
            change: |_| {},
            act: |_, _, _| {},
            scale: SCALE,
        }
    }

    const fn with(self, change: fn(&mut State)) -> Self {
        Self { change, ..self }
    }

    const fn then(self, act: fn(&mut Shell, &State, f64)) -> Self {
        Self { act, ..self }
    }

    const fn scaled(self, scale: f32) -> Self {
        Self { scale, ..self }
    }
}

const HOME: Option<View> = Some(View::Page(Page::Home));
const SHELF: Option<View> = Some(View::Page(Page::Shelf));
const CLIPBOARD: Option<View> = Some(View::Page(Page::Clipboard));
const LAUNCHER: Option<View> = Some(View::Page(Page::Launcher));
const CALENDAR: Option<View> = Some(View::Page(Page::Calendar));
const NOTES: Option<View> = Some(View::Page(Page::Notes));
const STATS: Option<View> = Some(View::Page(Page::Stats));
const TIMERS: Option<View> = Some(View::Page(Page::Timers));
const COUNTERS: Option<View> = Some(View::Page(Page::Counters));
const TRANSLATE: Option<View> = Some(View::Page(Page::Translate));
const MIRROR: Option<View> = Some(View::Page(Page::Mirror));
const SETTINGS: Option<View> = Some(View::Settings);
const WELCOME: Option<View> = Some(View::Welcome);

/// The pictures of the documentation.
const SHOTS: &[Shot] = &[
    Shot::new("closed", 60.0, None),
    Shot::new("home", 200.0, HOME),
    Shot::new("clipboard", 300.0, CLIPBOARD),
    Shot::new("shelf", 200.0, SHELF),
    Shot::new("launcher", 310.0, LAUNCHER),
    Shot::new("calendar", 280.0, CALENDAR),
    Shot::new("notes", 310.0, NOTES),
    Shot::new("stats", 280.0, STATS),
    Shot::new("timers", 240.0, TIMERS),
    Shot::new("counters", 240.0, COUNTERS),
    Shot::new("translate", 280.0, TRANSLATE)
        .with(|state| looks::translated(state, "de", "en", looks::ENGLISH))
        .then(|shell, state, now| looks::write(shell, state, looks::GERMAN, now)),
    Shot::new("mirror", 330.0, MIRROR).with(looks::smile),
    Shot::new("settings", 360.0, SETTINGS)
        .then(|shell, state, now| looks::section(shell, state, "appearance", now)),
];

/// Draws the pictures of the documentation into a folder.
pub fn all(folder: &Path) -> io::Result<()> {
    draw(SHOTS.iter().collect(), folder)?;
    fs::write(folder.join("themes.png"), sheets::themes().to_png())?;
    let closed = sheets::closed(SHOTS);
    fs::write(folder.join("closed-shapes.png"), closed.to_png())
}

/// Draws the panel in many other situations, to look for mistakes. With a `name`,
/// only those that start with it.
pub fn looks(folder: &Path, name: &str) -> io::Result<()> {
    let shots = looks::LOOKS.iter();
    let shots = shots.filter(|shot| shot.name.starts_with(name));
    draw(shots.collect(), folder)
}

/// Draws every page with settings at their limits, also to look for mistakes.
pub fn limits(folder: &Path, name: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut wanted = Vec::new();
    for (limit, change) in looks::LIMITS {
        let more = looks::LOOKS.iter();
        let more = more.filter(|shot| looks::LIMITED.contains(&shot.name));
        for shot in SHOTS.iter().chain(more) {
            let file = format!("{limit}-{}", shot.name);
            if file.starts_with(name) {
                wanted.push((file, shot, change));
            }
        }
    }
    let drawn = on_all_cores(&wanted, |(file, shot, change)| {
        let path = folder.join(format!("{file}.png"));
        fs::write(path, picture(shot, change).to_png())
    });
    drawn.into_iter().collect()
}

fn draw(shots: Vec<&Shot>, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let drawn = on_all_cores(&shots, |shot| {
        let path = folder.join(format!("{}.png", shot.name));
        fs::write(path, picture(shot, |_| {}).to_png())
    });
    drawn.into_iter().collect()
}

/// Does some work on each of these things, as many at once as the processor has cores.
/// What comes out is in the order of the things.
pub fn on_all_cores<T: Sync, R: Send>(things: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let next = AtomicUsize::new(0);
    let some = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(thing) = things.get(index) else {
                return done;
            };
            done.push((index, work(thing)));
        }
    };
    let mut done: Vec<(usize, R)> = thread::scope(|scope| {
        let hands: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let parts = hands.into_iter().map(|hand| hand.join());
        parts.flat_map(|part| part.expect("it tells why")).collect()
    });
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

/// The panel once everything on it has come to rest, what it knows and looks like, and
/// the time then. It is drawn whenever so many seconds have passed.
fn at_rest(shot: &Shot, more: impl Fn(&mut State), step: f64) -> (Shell, State, Pixmap, f64) {
    let mut state = sample::state(Settings::default(), shot.scale);
    (shot.change)(&mut state);
    more(&mut state);
    let mut shell = Shell::new(&state);
    if shot.view.is_some() {
        shell.open(&state, shot.view, 0.0);
    }
    let (mut panel, mut now) = (Pixmap::new(0, 0), 10.0);
    // Give everything time to come to rest, before and after.
    let mut rest = |shell: &mut Shell, now: &mut f64| {
        let end = *now + 100.0 / 60.0;
        while *now < end {
            shell.paint(&state, &mut panel, *now);
            *now += step;
        }
        // Some letters are only there once the installed fonts are.
        while shell.is_loading() || shell.next_wake() == Some(0.0) {
            shell.paint(&state, &mut panel, *now);
        }
    };
    rest(&mut shell, &mut now);
    (shot.act)(&mut shell, &state, now);
    rest(&mut shell, &mut now);
    (shell, state, panel, now)
}

fn picture(shot: &Shot, more: impl Fn(&mut State)) -> Pixmap {
    let (mut shell, state, panel, now) = at_rest(shot, more, 1.0 / 60.0);
    let window = shell.window(&state, now);
    // Large panels and large text need more of the screen, and so do pages that put
    // things below each other for want of room.
    let (place, text) = (&state.settings.panel, state.settings.appearance.font_size);
    let below = if place.width < 340.0 { 1.3 } else { 1.0 };
    let size = Size {
        w: place.width.max(540.0) + 120.0,
        h: shot.height * below * (place.height / 100.0).max(1.0) * (text / 100.0).max(1.0),
    };
    on_wallpaper(panel, window, size, &state.screen)
}

/// Puts a window on the upper part of a screen, and cuts out its middle.
pub(crate) fn on_wallpaper(window: Pixmap, place: Rect, size: Size, screen: &Screen) -> Pixmap {
    on_desktop(window, place, size, screen, |_| {})
}

/// The same with something on the desktop, below the window. It is measured from the left
/// edge of what is cut out.
pub(crate) fn on_desktop(
    window: Pixmap,
    place: Rect,
    size: Size,
    screen: &Screen,
    desktop: impl FnOnce(&mut Canvas),
) -> Pixmap {
    let scale = screen.scale;
    let pixels = |length: f32| (length * scale) as usize;
    let mut target = Pixmap::new(pixels(size.w), pixels(size.h));
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, scale, area);
    let colors = ["#27506f", "#5c6f9c", "#c38a9a"].map(|hex| Color::from_hex(hex).unwrap());
    canvas.rect(
        Rect::new(0.0, 0.0, size.w, size.h),
        Paint::Linear {
            from: Point::new(0.0, 0.0),
            to: Point::new(size.w * 0.7, size.w * 0.7),
            ramp: Ramp::even(&colors),
        },
    );
    desktop(&mut canvas);
    canvas.shift((size.w - screen.size.w) / 2.0, 0.0);
    canvas.picture(place, 0.0, &Picture::new(window));
    if let Some(notch) = screen.notch {
        // Nothing can be seen there.
        let radii = Radii {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: 9.0,
            bottom_left: 9.0,
        };
        canvas.rounded(notch, radii, Color::from_hex("#202020").unwrap());
    }
    target
}
