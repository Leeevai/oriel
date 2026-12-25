//! Every movement as a strip of frames, to look at what happens on the way.

use crate::{
    frames::{Desk, MOVEMENTS},
    sample,
    shots::on_wallpaper,
};
use oriel_core::settings::Settings;
use oriel_draw::{Cache, Canvas, Color, Picture, Pixmap, Rect, Size};
use std::{fs, io, path::Path};

/// Frames beside each other and below each other.
const GRID: (usize, usize) = (3, 4);
/// Seconds between two of them.
const STEP: f64 = 0.035;
/// The part of the screen that is shown.
const VIEW: Size = Size { w: 620.0, h: 300.0 };
const GAP: f32 = 6.0;

/// Draws a strip for every movement that is over soon.
pub fn all(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut desk = Desk::new(sample::state(Settings::default(), 1.0));
    for movement in MOVEMENTS.iter().filter(|movement| movement.seconds < 1.0) {
        let start = desk.now;
        (movement.start)(&mut desk);
        let mut frames = Vec::new();
        // Time goes on as it would on a display, also between the frames that are kept.
        while frames.len() < GRID.0 * GRID.1 {
            desk.paint();
            if desk.now - start >= frames.len() as f64 * STEP {
                let window = desk.shell.window(&desk.state, desk.now);
                let screen = desk.state.screen.size;
                frames.push(on_wallpaper(desk.target.clone(), window, VIEW, screen, 1.0));
            }
            desk.now += 1.0 / 120.0;
        }
        for _ in 0..200 {
            desk.now += 1.0 / 120.0;
            desk.paint();
        }
        let name = movement.name.replace([' ', ','], "-");
        fs::write(folder.join(format!("{name}.png")), sheet(frames).to_png())?;
    }
    Ok(())
}

/// Puts frames on one picture, row by row.
fn sheet(frames: Vec<Pixmap>) -> Pixmap {
    let size = |count: usize, length: f32| count as f32 * (length + GAP) + GAP;
    let (w, h) = (size(GRID.0, VIEW.w), size(GRID.1, VIEW.h));
    let mut target = Pixmap::new(w as usize, h as usize);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
    canvas.rect(Rect::new(0.0, 0.0, w, h), Color::rgb(24, 24, 28));
    for (i, frame) in frames.into_iter().enumerate() {
        let (x, y) = (size(i % GRID.0, VIEW.w), size(i / GRID.0, VIEW.h));
        let place = Rect::new(x, y, VIEW.w, VIEW.h);
        canvas.picture(place, 0.0, &Picture::new(frame));
    }
    target
}
