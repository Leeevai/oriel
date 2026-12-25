//! The screens that belong to the desktop.

use super::link::Link;
use crate::Display;
use oriel_draw::Size;
use oriel_ui::Screen;
use x11rb::{
    connection::Connection,
    protocol::{
        randr::{ConnectionExt as _, NotifyMask},
        xproto::ConnectionExt as _,
    },
    resource_manager,
};

/// The dots per inch at which one logical unit is one pixel.
const DPI: f32 = 96.0;

/// Where a screen is, in pixels from the top left of all of them, and how many
/// pixels are one logical unit there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
}

impl Place {
    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct Screens {
    pub displays: Vec<Display>,
    places: Vec<Place>,
}

/// Asks the server to tell when screens change.
pub(crate) fn watch(link: &Link) {
    let changes = NotifyMask::SCREEN_CHANGE | NotifyMask::CRTC_CHANGE | NotifyMask::OUTPUT_CHANGE;
    link.conn.randr_select_input(link.root, changes).ok();
}

impl Screens {
    pub fn read(link: &Link) -> Self {
        let scale = scale(link);
        let mut monitors = monitors(link);
        if monitors.is_empty() {
            let whole = &link.conn.setup().roots[link.number];
            let (width, height) = (whole.width_in_pixels, whole.height_in_pixels);
            let area = [0, 0, i32::from(width), i32::from(height)];
            monitors.push(("Screen".into(), true, area));
        }
        // The main one is the first.
        monitors.sort_by_key(|(_, main, _)| !main);
        monitors[0].1 = true;
        let mut screens = Self::default();
        for (name, main, [x, y, width, height]) in monitors {
            screens.places.push(Place {
                x,
                y,
                width,
                height,
                scale,
            });
            let screen = Screen {
                size: Size::new(width as f32 / scale, height as f32 / scale),
                scale,
                notch: None,
            };
            screens.displays.push(Display { name, screen, main });
        }
        screens
    }

    pub fn place(&self, display: usize) -> Option<Place> {
        self.places.get(display).copied()
    }

    /// The display that has a pixel.
    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        self.places.iter().position(|place| place.has(x, y))
    }
}

/// The name of each screen, whether it is the main one, and where it is.
fn monitors(link: &Link) -> Vec<(String, bool, [i32; 4])> {
    let conn = &link.conn;
    let version = conn.randr_query_version(1, 5).ok();
    let version = version.and_then(|cookie| cookie.reply().ok());
    let version = version.map(|reply| (reply.major_version, reply.minor_version));
    if version.is_none_or(|version| version < (1, 5)) {
        return Vec::new();
    }
    let monitors = conn.randr_get_monitors(link.root, true).ok();
    let monitors = monitors.and_then(|cookie| cookie.reply().ok());
    let monitors = monitors.map(|reply| reply.monitors).unwrap_or_default();
    let real = monitors
        .into_iter()
        .filter(|monitor| monitor.width > 0 && monitor.height > 0);
    let known = real.map(|monitor| {
        let name = conn.get_atom_name(monitor.name).ok();
        let name = name.and_then(|cookie| cookie.reply().ok());
        let name = name.map(|reply| String::from_utf8_lossy(&reply.name).into_owned());
        let area = [
            i32::from(monitor.x),
            i32::from(monitor.y),
            i32::from(monitor.width),
            i32::from(monitor.height),
        ];
        (name.unwrap_or_default(), monitor.primary, area)
    });
    known.collect()
}

/// How many pixels are one logical unit. Every desktop writes it down as the
/// resolution for text.
fn scale(link: &Link) -> f32 {
    let known = resource_manager::new_from_default(&link.conn).ok();
    let dpi = known.and_then(|known| known.get_value::<f32>("Xft.dpi", "Xft.Dpi").ok()?);
    scale_for(dpi)
}

fn scale_for(dpi: Option<f32>) -> f32 {
    let dpi = dpi.filter(|dpi| dpi.is_finite()).unwrap_or(DPI);
    // Odd steps would only blur things.
    ((dpi / DPI * 16.0).round() / 16.0).clamp(1.0, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_follows_the_resolution_for_text() {
        for (dpi, scale) in [
            (None, 1.0),
            (Some(96.0), 1.0),
            (Some(192.0), 2.0),
            (Some(120.0), 1.25),
            (Some(144.0), 1.5),
            (Some(75.0), 1.0),
            (Some(f32::NAN), 1.0),
            (Some(10_000.0), 4.0),
        ] {
            assert_eq!(scale_for(dpi), scale, "{dpi:?}");
        }
    }
}
