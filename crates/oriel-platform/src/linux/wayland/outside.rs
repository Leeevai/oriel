//! Clicks that are not on the panel. While it has the keyboard, some of them go
//! unnoticed otherwise: a window that covers the screen, and that nobody can see,
//! tells about them.

use super::{Globals, State, buffers::Buffer, screens::Output};
use wayland_client::{QueueHandle, protocol::wl_surface::WlSurface};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

#[derive(Default)]
pub(super) struct Outside {
    /// Whether the program wants to hear of such clicks.
    pub wanted: bool,
    window: Option<Window>,
}

struct Window {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    /// The screen and the layer that it is on.
    place: (u32, Layer),
    /// One pixel, which is as large as the screen.
    pixel: Option<Buffer>,
}

impl Outside {
    /// Watches one layer of a screen, or nothing.
    pub fn show(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        on: Option<(&Output, Layer)>,
    ) {
        let place = on.map(|(output, layer)| (output.number, layer));
        if place == self.window.as_ref().map(|window| window.place) {
            return;
        }
        self.window = None;
        let (Some((output, layer)), Some(viewporter)) = (on, &globals.viewporter) else {
            return;
        };
        let place = (output.number, layer);
        let surface = globals.compositor.create_surface(queue, ());
        let screen = Some(&output.output);
        let name = "oriel-outside".into();
        let layer = globals
            .layers
            .get_layer_surface(&surface, screen, layer, name, queue, ());
        layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
        layer.set_exclusive_zone(-1);
        surface.commit();
        self.window = Some(Window {
            viewport: viewporter.get_viewport(&surface, queue, ()),
            surface,
            layer,
            place,
            pixel: None,
        });
    }

    pub fn is(&self, surface: &WlSurface) -> bool {
        let window = self.window.as_ref();
        window.is_some_and(|window| window.surface == *surface)
    }

    /// Takes in what the compositor says about a window. Says whether it was about
    /// this one.
    pub fn heard(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        layer: &ZwlrLayerSurfaceV1,
        event: &zwlr_layer_surface_v1::Event,
    ) -> bool {
        let Some(window) = self.window.as_mut().filter(|other| other.layer == *layer) else {
            return false;
        };
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer.ack_configure(*serial);
                if window.pixel.is_none() {
                    window.pixel = Buffer::new(globals, queue, 1, 1);
                }
                if let Some(pixel) = &window.pixel {
                    let size = |length: u32| (length as i32).max(1);
                    window.viewport.set_destination(size(*width), size(*height));
                    window.surface.attach(Some(&pixel.buffer), 0, 0);
                    window.surface.damage_buffer(0, 0, 1, 1);
                    window.surface.commit();
                }
            }
            zwlr_layer_surface_v1::Event::Closed => self.window = None,
            _ => {}
        }
        true
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.layer.destroy();
        self.surface.destroy();
    }
}
