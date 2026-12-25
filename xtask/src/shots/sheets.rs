//! Many small pictures of the panel beside each other, with their names.

use super::{HOME, Shot, looks::LOOKS, picture};
use oriel_core::{settings::Settings, themes::THEMES};
use oriel_draw::{Align, Cache, Canvas, Color, Picture, Pixmap, Rect, Size, TextStyle};

/// How much closer than usual everything is looked at.
const SCALE: f32 = 2.0;
const GAP: f32 = 10.0;
const NAME: f32 = 18.0;

/// What the closed shape can show, and the look with it.
const CLOSED: &[(&str, &str)] = &[
    ("Music, with files on the shelf", "closed"),
    ("A new track", "closed-track"),
    ("Something begins soon", "closed-event"),
    ("A countdown", "closed-timer"),
    ("A countdown while music plays", "closed-timer-music"),
    ("The end of a round of work", "closed-break-news"),
    ("The date, the time and measurements", "closed-glances"),
    ("What comes next, beside music", "closed-glances-music"),
    ("A goal that needs you", "closed-goal"),
];

/// The home page in every theme.
pub fn themes() -> Pixmap {
    let shot = Shot::new("theme", 178.0, HOME).scaled(1.0);
    let cells = THEMES.iter().map(|theme| {
        let wear = |settings: &mut Settings| theme.apply(&mut settings.appearance);
        (theme.name, picture(&shot, wear))
    });
    sheet(3, Size::new(320.0, 86.0), cells.collect())
}

/// What the closed shape can show.
pub fn closed(shots: &[Shot]) -> Pixmap {
    const HEIGHT: f32 = 76.0;
    let cells = CLOSED.iter().map(|(title, name)| {
        let shot = shots.iter().chain(LOOKS).find(|shot| shot.name == *name);
        let shot = Shot {
            height: HEIGHT,
            ..*shot.expect("there is such a picture")
        };
        (*title, picture(&shot, |_| {}))
    });
    sheet(3, Size::new(320.0, HEIGHT), cells.collect())
}

/// Puts pictures into rows. Each one shows the middle of its upper edge.
fn sheet(across: usize, cell: Size, pictures: Vec<(&str, Pixmap)>) -> Pixmap {
    let down = pictures.len().div_ceil(across);
    let (step_x, step_y) = (cell.w + GAP, cell.h + NAME + GAP);
    let pixels = |length: f32| (length * SCALE).round() as usize;
    let size = (
        pixels(across as f32 * step_x - GAP),
        pixels(down as f32 * step_y - GAP),
    );
    let mut target = Pixmap::new(size.0, size.1);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, SCALE, area);
    canvas.rect(
        Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32),
        Color::from_hex("#15151a").expect("a colour"),
    );
    let style = TextStyle {
        align: Align::Center,
        ..TextStyle::new(11.0, Color::WHITE.faded(0.75))
    };
    for (index, (name, picture)) in pictures.into_iter().enumerate() {
        let (column, row) = (index % across, index / across);
        let place = Rect::new(column as f32 * step_x, row as f32 * step_y, cell.w, cell.h);
        canvas.picture(place, 8.0, &Picture::new(middle(&picture, cell)));
        let below = Rect::new(place.x, place.bottom(), cell.w, NAME);
        canvas.text(below, name, &style);
    }
    target
}

/// The middle of the upper edge of a picture, as large as a cell of a sheet.
fn middle(picture: &Pixmap, cell: Size) -> Pixmap {
    let (width, height) = ((cell.w * SCALE) as usize, (cell.h * SCALE) as usize);
    let mut part = Pixmap::new(width, height);
    let (area, mut cache) = (part.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut part, &mut cache, 1.0, area);
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let left = ((width as f32 - w) / 2.0).round();
    canvas.picture(
        Rect::new(left, 0.0, w, h),
        0.0,
        &Picture::new(picture.clone()),
    );
    part
}
