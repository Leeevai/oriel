//! Which screen somebody works on. Nothing in Wayland says that, but a window that asks for
//! no screen gets the right one. So here is one of a single pixel that nobody can see, for
//! as long as it takes to find out.

use super::Globals;
use crate::linux::memory::Memory;
use std::os::fd::AsFd;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::WlOutput,
        wl_region::WlRegion,
        wl_shm::Format,
        wl_shm_pool::WlShmPool,
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

/// How often the compositor is waited for, at most.
const PATIENCE: usize = 4;

#[derive(Default)]
struct Probe {
    ready: bool,
    screen: Option<WlOutput>,
}

/// Asks the compositor for the screen that a new window would be on.
pub(super) fn find(conn: &Connection, globals: &Globals) -> Option<WlOutput> {
    let (mut probe, mut queue) = (Probe::default(), conn.new_event_queue());
    let handle = queue.handle();
    let surface = globals.compositor.create_surface(&handle, ());
    let name = "oriel-probe".into();
    // Below others, some compositors would not say where it is.
    let layer =
        (globals.layers).get_layer_surface(&surface, None, Layer::Overlay, name, &handle, ());
    layer.set_size(1, 1);
    layer.set_anchor(Anchor::Top | Anchor::Left);
    layer.set_exclusive_zone(-1);
    // It takes no clicks.
    let nothing = globals.compositor.create_region(&handle, ());
    surface.set_input_region(Some(&nothing));
    surface.commit();
    let pixel = pixel(globals, &handle);
    let mut shown = false;
    for _ in 0..PATIENCE {
        if queue.roundtrip(&mut probe).is_err() || probe.screen.is_some() {
            break;
        }
        if probe.ready && !std::mem::replace(&mut shown, true) {
            surface.attach(pixel.as_ref().map(|(buffer, _)| buffer), 0, 0);
            surface.damage_buffer(0, 0, 1, 1);
            surface.commit();
        }
    }
    layer.destroy();
    surface.destroy();
    nothing.destroy();
    if let Some((buffer, _)) = pixel {
        buffer.destroy();
    }
    conn.flush().ok();
    probe.screen
}

/// A picture that can be seen through.
fn pixel(globals: &Globals, queue: &QueueHandle<Probe>) -> Option<(WlBuffer, Memory)> {
    let (memory, file) = Memory::new(1)?;
    let pool = globals.shm.create_pool(file.as_fd(), 4, queue, ());
    let buffer = pool.create_buffer(0, 1, 1, 4, Format::Argb8888, queue, ());
    pool.destroy();
    Some((buffer, memory))
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Probe {
    fn event(
        probe: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
            layer.ack_configure(serial);
            probe.ready = true;
        }
    }
}

impl Dispatch<WlSurface, ()> for Probe {
    fn event(
        probe: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::Enter { output } = event {
            probe.screen = Some(output);
        }
    }
}

delegate_noop!(Probe: WlRegion);
delegate_noop!(Probe: WlShmPool);
delegate_noop!(Probe: ignore WlBuffer);
