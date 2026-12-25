//! The menu of the icon in the menu bar or tray, and the icon itself.

use crate::Request;
use oriel_core::settings::Page;
use oriel_draw::{Cache, Canvas, Color, Pixmap, Rect};
use oriel_ui::View;

/// What the menu offers, in order. Without a name, it is a line between others.
pub(crate) const ITEMS: &[Option<&str>] = &[
    Some("Open Oriel"),
    Some("Clipboard"),
    Some("Settings"),
    None,
    Some("Quit Oriel"),
];

/// What an item asks for, by its place in the menu.
pub(crate) fn request(place: usize) -> Option<Request> {
    Some(match place {
        0 => Request::Toggle,
        1 => Request::Show(View::Page(Page::Clipboard)),
        2 => Request::Show(View::Settings),
        4 => Request::Quit,
        _ => return None,
    })
}

/// Draws a small notch, which is 18 units wide and high.
pub(crate) fn icon(scale: f32, color: Color) -> Pixmap {
    let side = (18.0 * scale).round() as usize;
    let mut pixels = Pixmap::new(side, side);
    let mut cache = Cache::new();
    let area = pixels.bounds();
    let mut canvas = Canvas::new(&mut pixels, &mut cache, scale, area);
    canvas.rounded(Rect::new(1.0, 4.0, 16.0, 3.0), 1.5, color);
    canvas.rounded(Rect::new(5.0, 6.0, 8.0, 5.0), 2.5, color);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_does_something() {
        for (place, name) in ITEMS.iter().enumerate() {
            assert_eq!(request(place).is_some(), name.is_some(), "{name:?}");
        }
        assert_eq!(request(ITEMS.len()), None);
    }

    #[test]
    fn the_icon_has_one_color() {
        let icon = icon(2.0, Color::WHITE);
        assert_eq!((icon.width(), icon.height()), (36, 36));
        assert_eq!(icon.row(16)[18], 0xFFFF_FFFF);
        assert_eq!(icon.row(35)[0], 0);
    }
}
