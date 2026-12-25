//! The icon of the program: a notch in the light of the morning.

use oriel_draw::{Cache, Canvas, Color, Paint, Path as Outline, Pixmap, Point, Ramp, Rect, Shape};
use std::{fs, io, path::Path};

/// The sizes that Windows shows, at its usual scales.
const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// Those of macOS, and what they are called.
const MAC_SIZES: [(usize, &[u8; 4]); 5] = [
    (32, b"ic11"),
    (64, b"ic12"),
    (128, b"ic07"),
    (256, b"ic08"),
    (512, b"ic09"),
];
/// It is drawn this wide and high, in units.
const SIDE: f32 = 128.0;

/// How it is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// It takes most of the room.
    Plain,
    /// It is as large as those of all other applications on a Mac, with a shadow.
    Mac,
}

/// Writes the icon for every system below a folder.
pub(crate) fn all(folder: &Path) -> io::Result<()> {
    write(&folder.join("macos/oriel.icns"), &icns())?;
    write(
        &folder.join("linux/oriel.png"),
        &draw(256, Style::Plain).to_png(),
    )?;
    write(&folder.join("windows/oriel.ico"), &ico())
}

fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, bytes)
}

/// The file with all sizes that a bundle for macOS has in it.
fn icns() -> Vec<u8> {
    let mut all = Vec::new();
    let mut part = |name: &[u8; 4], bytes: &[u8]| {
        all.extend(name);
        all.extend((bytes.len() as u32 + 8).to_be_bytes());
        all.extend(bytes);
    };
    for (side, name) in MAC_SIZES {
        part(name, &draw(side, Style::Mac).to_png());
    }
    let length = (all.len() as u32 + 8).to_be_bytes();
    [b"icns", length.as_slice(), &all].concat()
}

/// The file with all sizes that a program for Windows has in it.
fn ico() -> Vec<u8> {
    let pictures = SIZES.map(|side| draw(side, Style::Plain).to_png());
    let mut all = Vec::new();
    for number in [0, 1, SIZES.len() as u16] {
        all.extend(number.to_le_bytes());
    }
    let mut start = all.len() + SIZES.len() * 16;
    for (side, picture) in SIZES.iter().zip(&pictures) {
        // The largest does not fit into a byte, and has a 0 there.
        all.extend([*side as u8, *side as u8, 0, 0]);
        // One plane with 32 bits for each pixel.
        all.extend(1_u16.to_le_bytes());
        all.extend(32_u16.to_le_bytes());
        all.extend((picture.len() as u32).to_le_bytes());
        all.extend((start as u32).to_le_bytes());
        start += picture.len();
    }
    all.extend(pictures.concat());
    all
}

/// Draws it with as many pixels on each side.
fn draw(side: usize, style: Style) -> Pixmap {
    let mut pixels = Pixmap::new(side, side);
    let (area, mut cache) = (pixels.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut pixels, &mut cache, side as f32 / SIDE, area);
    canvas.set_corner_smoothing(0.6);
    let color = |hex: &str| Color::from_hex(hex).unwrap();
    // Small ones need all the room there is.
    let small = side < 40;
    let edge = match style {
        Style::Mac => 12.5,
        Style::Plain if small => 0.0,
        Style::Plain => 6.0,
    };
    let body = Rect::new(0.0, 0.0, SIDE, SIDE).inset(edge);
    let sky = ["#1c1b4d", "#4b3bb8", "#b45ad6", "#ff9a6b"].map(color);
    let radius = body.w * if style == Style::Mac { 0.225 } else { 0.235 };
    let whole = Shape::Rounded(body, radius.into());
    if style == Style::Mac {
        let below = Shape::Rounded(body.shifted(0.0, 1.0), radius.into());
        let shadow = Color::BLACK.faded(0.4);
        canvas.shadow(below, 5.0, shadow);
        // It is half as strong at the edge.
        canvas.fill(below, shadow.faded(0.5));
    }
    canvas.fill(whole, Paint::vertical(body, &sky));
    let light = color("#ffe7c2");
    let clear = Color { a: 0, ..light };
    let sun = Point::new(body.x + body.w / 2.0, body.bottom());
    canvas.fill(
        whole,
        Paint::Radial {
            center: sun,
            radius: body.w * 0.62,
            ramp: Ramp::new(&[
                (0.0, light),
                (0.35, Color { a: 120, ..light }),
                (1.0, clear),
            ]),
        },
    );
    // What is in it is as large as it is itself.
    let part = body.w / (SIDE - 12.0);
    let (w, h) = match style {
        Style::Plain if small => (72.0, 56.0),
        _ => (64.0 * part, 46.0 * part),
    };
    let notch = Rect::new(body.x + (body.w - w) / 2.0, body.y, w, h);
    let flare = if small { 4.0 } else { 9.0 * part };
    canvas.fill_path_within(&hanging(notch, flare, h * 0.46), whole, Color::BLACK);
    // Music plays in it, where there is room for that.
    if side >= 24 {
        let (wide, apart) = match style {
            Style::Plain if small => (8.0, 16.0),
            _ => (6.0 * part, 13.0 * part),
        };
        let middle = notch.y + h * 0.46;
        for (place, share) in [(-1.0, 0.42), (0.0, 0.8), (1.0, 0.56)] {
            let high = h * 0.62 * share;
            let x = notch.x + (w - wide) / 2.0 + place * apart;
            let bar = Rect::new(x, middle - high / 2.0, wide, high);
            canvas.rounded(bar, wide / 2.0, Paint::vertical(bar, &[light, sky[3]]));
        }
    }
    pixels
}

/// The outline of the panel. What is past the corners of the icon is cut off later.
fn hanging(body: Rect, flare: f32, radius: f32) -> Outline {
    /// How far the points that bend a curve are from its corner.
    const BEND: f32 = 0.4;
    let (left, right, top, bottom) = (body.x, body.right(), body.y, body.bottom());
    let (wide, bend) = (flare * BEND, radius * BEND);
    let at = Point::new;
    let mut path = Outline::new();
    path.move_to(at(left - flare, top))
        .curve_to(
            at(left - wide, top),
            at(left, top + wide),
            at(left, top + flare),
        )
        .line_to(at(left, bottom - radius))
        .curve_to(
            at(left, bottom - bend),
            at(left + bend, bottom),
            at(left + radius, bottom),
        )
        .line_to(at(right - radius, bottom))
        .curve_to(
            at(right - bend, bottom),
            at(right, bottom - bend),
            at(right, bottom - radius),
        )
        .line_to(at(right, top + flare))
        .curve_to(
            at(right, top + wide),
            at(right + wide, top),
            at(right + flare, top),
        )
        .close();
    path
}
