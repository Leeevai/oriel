//! Pictures of the panel for the documentation, drawn without a window.

use crate::sample;
use oriel_core::settings::{Page, Settings};
use oriel_draw::{Cache, Canvas, Color, Paint, Picture, Pixmap, Point, Ramp, Rect, Size};
use oriel_ui::{Shell, View};
use std::{fs, io, path::Path};

const SCALE: f32 = 2.0;

/// One picture: its name, its height, what is open, and what is special about it.
type Shot = (&'static str, f32, Option<View>, fn(&mut Settings));

const SHOTS: &[Shot] = &[
    ("closed", 60.0, None, |_| {}),
    ("home", 200.0, Some(View::Page(Page::Home)), |_| {}),
    (
        "clipboard",
        300.0,
        Some(View::Page(Page::Clipboard)),
        |_| {},
    ),
    ("shelf", 200.0, Some(View::Page(Page::Shelf)), |_| {}),
    ("stats", 280.0, Some(View::Page(Page::Stats)), |_| {}),
    ("settings", 360.0, Some(View::Settings), |_| {}),
];

/// Draws all pictures into a folder.
pub fn all(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for (name, height, view, change) in SHOTS {
        let picture = shot(*height, *view, *change);
        fs::write(folder.join(format!("{name}.png")), picture.to_png())?;
    }
    Ok(())
}

fn shot(height: f32, view: Option<View>, change: fn(&mut Settings)) -> Pixmap {
    let mut settings = Settings::default();
    change(&mut settings);
    let state = sample::state(settings, SCALE);
    let screen = state.screen.size;
    let mut shell = Shell::new(&state);
    if let Some(view) = view {
        shell.open(&state, Some(view), true, 0.0);
    }
    // Give everything time to come to rest.
    let (mut panel, mut now) = (Pixmap::new(0, 0), 10.0);
    for _ in 0..100 {
        shell.paint(&state, &mut panel, now);
        now += 1.0 / 60.0;
    }
    let window = shell.window(&state, now);
    on_wallpaper(
        panel,
        window,
        Size {
            w: 660.0,
            h: height,
        },
        screen,
        SCALE,
    )
}

/// Puts a window on the upper part of a screen, and cuts out its middle.
pub(crate) fn on_wallpaper(
    window: Pixmap,
    place: Rect,
    size: Size,
    screen: Size,
    scale: f32,
) -> Pixmap {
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
    canvas.shift((size.w - screen.w) / 2.0, 0.0);
    canvas.picture(place, 0.0, &Picture::new(window));
    target
}
