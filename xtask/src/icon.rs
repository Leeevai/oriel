//! The icon of the program: a notch in the light of the morning.

use oriel_draw::{Cache, Canvas, Color, Paint, Pixmap, Point, Ramp, Rect, Shape};
use std::{fs, io, path::Path};

/// The sizes that Windows shows, at its usual scales.
const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// It is drawn this wide and high, in units.
const SIDE: f32 = 128.0;

/// Writes the file with all sizes that a program for Windows has in it.
pub(crate) fn ico(file: &Path) -> io::Result<()> {
    let pictures = SIZES.map(|side| draw(side).to_png());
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
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, all)
}

/// Draws it with as many pixels on each side.
fn draw(side: usize) -> Pixmap {
    let mut pixels = Pixmap::new(side, side);
    let (area, mut cache) = (pixels.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut pixels, &mut cache, side as f32 / SIDE, area);
    canvas.set_corner_smoothing(0.6);
    let color = |hex: &str| Color::from_hex(hex).unwrap();
    // Small ones need all the room there is.
    let small = side < 40;
    let body = Rect::new(0.0, 0.0, SIDE, SIDE).inset(if small { 0.0 } else { 6.0 });
    let sky = ["#1c1b4d", "#4b3bb8", "#b45ad6", "#ff9a6b"].map(color);
    let radius = body.w * 0.235;
    canvas.rounded(body, radius, Paint::vertical(body, &sky));
    let light = color("#ffe7c2");
    let clear = Color { a: 0, ..light };
    let sun = Point::new(body.x + body.w / 2.0, body.bottom());
    canvas.rounded(
        body,
        radius,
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
    let (w, h) = if small { (72.0, 56.0) } else { (64.0, 46.0) };
    let notch = Rect::new(body.x + (body.w - w) / 2.0, body.y, w, h);
    canvas.fill(
        Shape::Notch {
            body: notch,
            flare: if small { 4.0 } else { 8.0 },
            radius: h * 0.42,
        },
        Color::BLACK,
    );
    // Music plays in it, where there is room for that.
    if side >= 24 {
        let (wide, apart) = if small { (8.0, 16.0) } else { (6.0, 13.0) };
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
