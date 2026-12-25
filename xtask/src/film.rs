//! Every movement as a strip of frames, to look at what happens on the way.

use crate::{
    frames::{Desk, MOVEMENTS, Meanwhile, Movement, RATE},
    sample,
    shots::{notch, on_all_cores, on_wallpaper},
};
use oriel_core::settings::{Closing, Opening, Page, Settings, Shape, Turning};
use oriel_draw::{Cache, Canvas, Color, Picture, Pixmap, Rect, Size};
use oriel_ui::{State, View};
use std::{fs, io, path::Path};

/// Frames of a movement beside each other and below each other.
const GRID: (usize, usize) = (3, 4);
/// Seconds between two of them.
const STEP: f64 = 0.035;
/// The part of the screen that is shown.
const VIEW: Size = Size { w: 620.0, h: 360.0 };
const GAP: f32 = 6.0;
/// Frames of one way to do something, and how many of them are beside each other.
const WAY: (usize, usize) = (8, 4);
/// When somebody changes their mind on the way.
const TURNS: f64 = 0.09;

type Change = fn(&mut State);

/// Where a panel can be, and how wide.
const PLACES: [(&str, Change); 6] = [
    ("plain", |_| {}),
    ("notch", notch),
    ("island", island),
    ("plain-narrow", narrow),
    ("notch-narrow", |state| {
        notch(state);
        narrow(state);
    }),
    ("island-narrow", |state| {
        island(state);
        narrow(state);
    }),
];

fn island(state: &mut State) {
    state.settings.panel.shape = Shape::Island;
}

fn narrow(state: &mut State) {
    state.settings.panel.width = 280.0;
}

/// Frames of something that moves, on one sheet or on more of them.
struct Strip {
    name: String,
    columns: usize,
    sheets: Box<dyn Fn() -> Vec<Vec<Pixmap>> + Sync>,
}

/// Draws a strip for every movement that is over soon, and some for each where something is
/// pulled, or only for those whose names start with `name`.
pub fn all(folder: &Path, name: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut strips = strips();
    strips.retain(|strip| strip.name.starts_with(name));
    let drawn = on_all_cores(&strips, |strip| {
        for (at, frames) in (strip.sheets)().into_iter().enumerate() {
            let title = match at {
                0 => strip.name.clone(),
                _ => format!("{}-{at}", strip.name),
            };
            let picture = sheet(frames, strip.columns);
            fs::write(folder.join(format!("{title}.png")), picture.to_png())?;
        }
        Ok(())
    });
    drawn.into_iter().collect()
}

fn strips() -> Vec<Strip> {
    let mut strips = Vec::new();
    for (index, movement) in MOVEMENTS.iter().enumerate() {
        strips.push(Strip {
            name: movement.name.replace([' ', ','], "-"),
            columns: GRID.0,
            sheets: Box::new(move || one(index)),
        });
    }
    let ways = Opening::OPTIONS.iter().zip(Closing::OPTIONS);
    for ((opening, _), (closing, _)) in ways {
        for (place, change) in PLACES {
            strips.push(Strip {
                name: format!("way-{opening}-{place}"),
                columns: WAY.1,
                sheets: Box::new(move || vec![way(opening, closing, change)]),
            });
        }
    }
    for (turning, _) in Turning::OPTIONS {
        strips.push(Strip {
            name: format!("page-{turning}"),
            columns: WAY.1,
            sheets: Box::new(move || vec![turn(turning)]),
        });
    }
    strips.push(Strip {
        name: "choice".into(),
        columns: WAY.1,
        sheets: Box::new(|| vec![choice()]),
    });
    strips
}

/// How many sheets are filled by something that has just begun.
fn sheets(desk: &Desk, movement: &Movement) -> usize {
    match desk.meanwhile {
        Meanwhile::Pull(_) => (movement.seconds / STEP) as usize / (GRID.0 * GRID.1),
        _ if movement.seconds < 1.0 => 1,
        _ => 0,
    }
}

/// One of the movements, after all that come before it.
fn one(index: usize) -> Vec<Vec<Pixmap>> {
    let mut desk = Desk::new(sample::state(Settings::default(), 1.0));
    let sheet = GRID.0 * GRID.1;
    for before in &MOVEMENTS[..index] {
        (before.start)(&mut desk);
        // One frame in four is enough for what follows from what was painted.
        for step in 0..sheets(&desk, before) * sheet {
            desk.go_on(4 * step);
            desk.now += 4.0 / RATE;
            desk.paint();
        }
        desk.meanwhile = Meanwhile::Nothing;
        desk.rest();
    }
    let movement = &MOVEMENTS[index];
    (movement.start)(&mut desk);
    let mut frames = Vec::new();
    let count = sheets(&desk, movement) * sheet;
    film(&mut desk, count, STEP, VIEW, &mut frames);
    frames.chunks(sheet).map(<[Pixmap]>::to_vec).collect()
}

/// Somebody chooses in the settings how the panel opens.
fn choice() -> Vec<Pixmap> {
    let mut desk = Desk::new(sample::state(Settings::default(), 1.0));
    desk.open(View::Settings);
    desk.rest();
    desk.change(|state| state.settings.appearance.opening = Opening::Drop);
    let mut frames = Vec::new();
    film(&mut desk, 20, 0.07, VIEW, &mut frames);
    frames
}

/// The panel opens, closes, and closes before it is open.
fn way(opening: &str, closing: &str, change: Change) -> Vec<Pixmap> {
    let mut state = sample::state(Settings::default(), 1.0);
    change(&mut state);
    for (path, option) in [
        ("appearance.opening", opening),
        ("appearance.closing", closing),
    ] {
        assert!(state.settings.set(path, &option.into()));
    }
    let view = Size {
        w: state.settings.panel.width + 80.0,
        ..VIEW
    };
    let mut desk = Desk::new(state);
    desk.rest();
    let mut frames = Vec::new();
    desk.show(Page::Home);
    film(&mut desk, WAY.0, STEP, view, &mut frames);
    desk.rest();
    desk.close();
    film(&mut desk, WAY.0, STEP, view, &mut frames);
    desk.rest();
    desk.show(Page::Home);
    desk.wait(TURNS);
    desk.close();
    film(&mut desk, WAY.0, STEP, view, &mut frames);
    frames
}

/// Another page comes, the first one comes back, and it does so before the other is there.
fn turn(turning: &str) -> Vec<Pixmap> {
    let mut state = sample::state(Settings::default(), 1.0);
    assert!(state.settings.set("appearance.turning", &turning.into()));
    let mut desk = Desk::new(state);
    desk.show(Page::Home);
    desk.rest();
    let mut frames = Vec::new();
    for page in [Page::Stats, Page::Home] {
        desk.show(page);
        film(&mut desk, WAY.0, STEP, VIEW, &mut frames);
        desk.rest();
    }
    desk.show(Page::Stats);
    desk.wait(TURNS);
    desk.show(Page::Home);
    film(&mut desk, WAY.0, STEP, VIEW, &mut frames);
    frames
}

/// Keeps a number of frames of what happens from now on, with `step` seconds between them.
fn film(desk: &mut Desk, count: usize, step: f64, view: Size, frames: &mut Vec<Pixmap>) {
    let (start, mut kept) = (desk.now, 0);
    // Time goes on as it would on a display, also between the frames that are kept.
    for passed in 0.. {
        if kept == count {
            break;
        }
        desk.go_on(passed);
        desk.paint();
        if desk.now - start >= kept as f64 * step {
            let window = desk.shell.window(&desk.state, desk.now);
            let screen = &desk.state.screen;
            frames.push(on_wallpaper(desk.target.clone(), window, view, screen));
            kept += 1;
        }
        desk.now += 1.0 / 120.0;
    }
}

/// Puts frames on one picture, row by row.
fn sheet(frames: Vec<Pixmap>, columns: usize) -> Pixmap {
    let view = frames.first().map_or(VIEW, |frame| Size {
        w: frame.width() as f32,
        h: frame.height() as f32,
    });
    let size = |count: usize, length: f32| count as f32 * (length + GAP) + GAP;
    let rows = frames.len().div_ceil(columns);
    let (w, h) = (size(columns, view.w), size(rows, view.h));
    let mut target = Pixmap::new(w as usize, h as usize);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
    canvas.rect(Rect::new(0.0, 0.0, w, h), Color::rgb(24, 24, 28));
    for (i, frame) in frames.into_iter().enumerate() {
        let (x, y) = (size(i % columns, view.w), size(i / columns, view.h));
        let place = Rect::new(x, y, view.w, view.h);
        canvas.picture(place, 0.0, &Picture::new(frame));
    }
    target
}
