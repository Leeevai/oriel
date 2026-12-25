//! What files look like while they are dragged.

use oriel_draw::{Cache, Canvas, Color, Icon, IconStyle, Pixmap, Rect};

/// How wide and high the picture is, in logical units.
pub(crate) const SIDE: f32 = 52.0;

/// A card with a sheet of paper on it, or several cards for several files.
pub(crate) fn picture(count: usize, scale: f32) -> Pixmap {
    let side = (SIDE * scale).round() as usize;
    let mut pixels = Pixmap::new(side, side);
    let mut cache = Cache::new();
    let area = pixels.bounds();
    let mut canvas = Canvas::new(&mut pixels, &mut cache, scale, area);
    let back = Color::rgb(0x2C, 0x2C, 0x2E);
    let behind = count.clamp(1, 3) - 1;
    for place in (0..=behind).rev() {
        let aside = 5.0 * place as f32;
        let card = Rect::new(2.0 + aside, 12.0 - aside, 38.0, 38.0);
        canvas.rounded(card, 9.0, back.mix(Color::BLACK, 0.25 * place as f32));
        canvas.rounded(
            card.inset(1.0),
            8.0,
            Color::WHITE.faded(if place == 0 { 0.14 } else { 0.08 }),
        );
    }
    let icon = if count == 1 { Icon::File } else { Icon::Files };
    let front = Rect::new(2.0, 12.0, 38.0, 38.0).centered(24.0, 24.0);
    canvas.icon(front, icon, IconStyle::Filled, Color::WHITE);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_files_look_like_more_than_one() {
        let (one, many) = (picture(1, 2.0), picture(12, 2.0));
        assert_eq!((one.width(), one.height()), (104, 104));
        let solid = |pixels: &Pixmap| {
            let pixels = pixels.pixels().iter();
            pixels.filter(|pixel| *pixel >> 24 == 0xFF).count()
        };
        assert!(solid(&many) > solid(&one));
    }
}
