//! Wayland, in sessions that have a place for panels, piece by piece.

mod buffers;
pub(crate) mod clipboard;
mod cursor;
mod drag;
mod front;
mod outside;
mod panel;
mod pointer;
mod screens;
mod typing;

use super::desktop::News;
use drag::Dragging;
use front::Fronts;
use outside::Outside;
use panel::Panel;
use pointer::Pointing;
use screens::Screens;
use std::io::ErrorKind;
use typing::Typing;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::WaylandError,
    delegate_noop,
    globals::{GlobalList, GlobalListContents},
    protocol::{
        wl_compositor::WlCompositor,
        wl_data_device_manager::WlDataDeviceManager,
        wl_output::WlOutput,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::{self, Capability, WlSeat},
        wl_shm::WlShm,
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    wp::{
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
            wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    xdg::{
        activation::v1::client::xdg_activation_v1::XdgActivationV1,
        xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;

/// Everything that the compositor tells about.
struct State {
    news: Vec<News>,
    globals: Globals,
    screens: Screens,
    panel: Panel,
    outside: Outside,
    pointing: Pointing,
    typing: Typing,
    fronts: Fronts,
    dragging: Dragging,
}

/// What the compositor can do.
struct Globals {
    compositor: WlCompositor,
    shm: WlShm,
    layers: ZwlrLayerShellV1,
    seat: Option<WlSeat>,
    viewporter: Option<WpViewporter>,
    /// Without this, windows have twice or three times as many pixels, but nothing
    /// in between.
    scales: Option<WpFractionalScaleManagerV1>,
    shapes: Option<WpCursorShapeManagerV1>,
    activation: Option<XdgActivationV1>,
    data: Option<WlDataDeviceManager>,
    logical: Option<ZxdgOutputManagerV1>,
}

impl Globals {
    fn bind(list: &GlobalList, queue: &QueueHandle<State>) -> Option<Self> {
        Some(Self {
            compositor: list.bind(queue, 4..=6, ()).ok()?,
            shm: list.bind(queue, 1..=1, ()).ok()?,
            layers: list.bind(queue, 1..=4, ()).ok()?,
            seat: list.bind(queue, 5..=9, ()).ok(),
            viewporter: list.bind(queue, 1..=1, ()).ok(),
            scales: list.bind(queue, 1..=1, ()).ok(),
            shapes: list.bind(queue, 1..=1, ()).ok(),
            activation: list.bind(queue, 1..=1, ()).ok(),
            data: list.bind(queue, 3..=3, ()).ok(),
            logical: list.bind(queue, 2..=3, ()).ok(),
        })
    }

    /// Whether windows can have any number of pixels.
    fn has_fractions(&self) -> bool {
        self.scales.is_some() && self.viewporter.is_some()
    }
}

/// Takes in everything that the compositor has said until now.
fn hear<S: 'static>(
    conn: &Connection,
    queue: &mut EventQueue<S>,
    state: &mut S,
) -> Result<(), String> {
    let gone = |error: &dyn std::fmt::Display| format!("the compositor is gone: {error}");
    let waits = |error: &WaylandError| match error {
        WaylandError::Io(error) => error.kind() == ErrorKind::WouldBlock,
        WaylandError::Protocol(_) => false,
    };
    queue
        .dispatch_pending(state)
        .map_err(|error| gone(&error))?;
    let sent = conn.flush();
    let heard = queue.prepare_read().map_or(Ok(0), |guard| guard.read());
    for error in [sent.err(), heard.err()].into_iter().flatten() {
        if !waits(&error) {
            return Err(gone(&error));
        }
    }
    let all = queue.dispatch_pending(state);
    all.map(drop).map_err(|error| gone(&error))
}

impl State {
    fn sync_keys(&mut self, queue: &QueueHandle<Self>) {
        self.panel.set_keys(self.typing.mode());
        let display = self.panel.output(&self.screens);
        let watch = self.typing.needs_watch() && self.outside.wanted;
        self.outside
            .show(&self.globals, queue, display.filter(|_| watch));
    }

    /// Whether a surface is the panel.
    fn is_panel(&self, surface: &WlSurface) -> bool {
        self.panel.surface().is_some_and(|own| own == surface)
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let globals = &state.globals;
                state.screens.add(registry, queue, globals, name, version);
            }
            wl_registry::Event::GlobalRemove { name } if state.screens.remove(name) => {
                state.news.push(News::Displays);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(can),
        } = event
        {
            let points = can.contains(Capability::Pointer);
            state.pointing.meet(&state.globals, queue, seat, points);
            let types = can.contains(Capability::Keyboard);
            state.typing.meet(queue, seat, types);
        }
    }
}

// These have nothing to say, or nothing that matters here.
delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlRegion);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: WlDataDeviceManager);
delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
delegate_noop!(State: WpFractionalScaleManagerV1);
delegate_noop!(State: WpCursorShapeManagerV1);
delegate_noop!(State: WpCursorShapeDeviceV1);
delegate_noop!(State: XdgActivationV1);
delegate_noop!(State: ZxdgOutputManagerV1);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlSurface);
