//! Shapes of the pointer, for compositors that do not draw them.

use super::{Globals, State};
use oriel_ui::Pointer;
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_pointer::WlPointer, wl_surface::WlSurface},
};
use wayland_cursor::CursorTheme;

/// What the shapes are called, in new themes and in old ones.
const NAMES: [[&str; 2]; 3] = [
    ["default", "left_ptr"],
    ["pointer", "hand2"],
    ["text", "xterm"],
];

pub(super) struct Cursors {
    conn: Connection,
    /// The pictures, and for how many pixels in a logical unit they are.
    theme: Option<(CursorTheme, i32)>,
    surface: Option<WlSurface>,
}

impl Cursors {
    pub fn new(conn: &Connection) -> Self {
        Self {
            conn: conn.clone(),
            theme: None,
            surface: None,
        }
    }

    pub fn show(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        pointer: &WlPointer,
        serial: u32,
        scale: f32,
        shape: Pointer,
    ) {
        let scale = scale.ceil() as i32;
        if self.theme.as_ref().is_none_or(|(_, other)| *other != scale) {
            let size = std::env::var("XCURSOR_SIZE").ok();
            let size = size.and_then(|size| size.parse().ok()).unwrap_or(24_u32);
            let size = size * scale as u32;
            let theme = CursorTheme::load(&self.conn, globals.shm.clone(), size);
            self.theme = theme.ok().map(|theme| (theme, scale));
        }
        let Some((theme, _)) = &mut self.theme else {
            return;
        };
        let names = NAMES[match shape {
            Pointer::Arrow => 0,
            Pointer::Hand => 1,
            Pointer::Text => 2,
        }];
        let known = names.iter().find(|name| theme.get_cursor(name).is_some());
        let Some(cursor) = known.and_then(|name| theme.get_cursor(name)) else {
            return;
        };
        let picture = &cursor[0];
        let surface = self
            .surface
            .get_or_insert_with(|| globals.compositor.create_surface(queue, ()));
        let ((width, height), (x, y)) = (picture.dimensions(), picture.hotspot());
        surface.set_buffer_scale(scale);
        surface.attach(Some(picture), 0, 0);
        surface.damage_buffer(0, 0, width as i32, height as i32);
        surface.commit();
        pointer.set_cursor(serial, Some(surface), x as i32 / scale, y as i32 / scale);
    }
}
