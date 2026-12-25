//! Wayland, in sessions that have a place for panels: KDE Plasma, Sway, Hyprland,
//! COSMIC and others.

mod buffers;
pub(crate) mod clipboard;
mod cursor;
mod drag;
mod front;
mod outside;
mod panel;
mod pointer;
mod probe;
mod screens;
mod typing;

use super::desktop::{Desktop, News};
use crate::{Display, Frame, Request};
use drag::Dragging;
use front::{Front, Fronts};
use oriel_core::keys::Chord;
use oriel_ui::{Button, Event, Keyboard, Pointer};
use outside::Outside;
use panel::Panel;
use pointer::Pointing;
use screens::Screens;
use std::{
    io::ErrorKind,
    os::fd::{AsFd, BorrowedFd},
    time::Instant,
};
use typing::Typing;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::WaylandError,
    delegate_noop,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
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
        activation::v1::client::{
            xdg_activation_token_v1::{self, XdgActivationTokenV1},
            xdg_activation_v1::XdgActivationV1,
        },
        xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};

pub(crate) struct Wayland {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
}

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
    /// The last answer to a question for one.
    token: Option<String>,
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

impl Wayland {
    /// Connects to the compositor of this session, if there is one and it has a
    /// place for panels.
    pub fn connect() -> Option<Self> {
        let conn = Connection::connect_to_env().ok()?;
        let (list, mut queue) = registry_queue_init::<State>(&conn).ok()?;
        let handle = queue.handle();
        let globals = Globals::bind(&list, &handle)?;
        let mut state = State {
            news: Vec::new(),
            screens: Screens::new(&list, &handle, &globals),
            fronts: Fronts::new(&list, &handle),
            panel: Panel::default(),
            outside: Outside::default(),
            pointing: Pointing::new(&conn),
            // Before version 4, one has it for oneself or not at all.
            typing: Typing::new(globals.layers.version() < 4),
            globals,
            dragging: Dragging::default(),
            token: None,
        };
        state.panel.above_all = state.fronts.tells();
        if let (Some(data), Some(seat)) = (&state.globals.data, &state.globals.seat) {
            state.dragging.device = Some(data.get_data_device(seat, &handle, ()));
        }
        // First it says which screens and devices there are, then what they are like.
        for _ in 0..2 {
            queue.roundtrip(&mut state).ok()?;
        }
        state.news.clear();
        (!state.screens.displays.is_empty()).then_some(Self { conn, queue, state })
    }

    /// Which program has the window in front.
    pub fn front(&self) -> Front {
        self.state.fronts.front.clone()
    }

    /// Lets the compositor know whether the panel needs the keyboard.
    fn sync_keys(&mut self) {
        self.state.sync_keys(&self.queue.handle());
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
        // In front of all windows, it would also be in front of a panel that is no
        // higher than that. Then that one cannot be clicked any more.
        let fits = |place: &Layer| *place == Layer::Bottom || self.panel.above_all;
        let place = self.typing.watches().filter(fits);
        let place = place.filter(|_| self.outside.wanted);
        self.outside.show(&self.globals, queue, display.zip(place));
    }

    /// Whether a surface is the panel.
    fn is_panel(&self, surface: &WlSurface) -> bool {
        self.panel.surface().is_some_and(|own| own == surface)
    }
}

impl Desktop for Wayland {
    fn wire(&self) -> BorrowedFd<'_> {
        self.queue.as_fd()
    }

    fn read(&mut self, news: &mut Vec<News>) -> Result<(), String> {
        let state = &mut self.state;
        hear(&self.conn, &mut self.queue, state)?;
        state.settle_keys(&self.queue.handle());
        state.typing.repeat(&mut state.news);
        state.panel.tick(&mut state.news);
        state.follow_panel();
        self.conn.flush().ok();
        news.append(&mut state.news);
        Ok(())
    }

    fn due(&self) -> Option<Instant> {
        let times = [self.state.typing.due(), self.state.panel.due()];
        times.into_iter().flatten().min()
    }

    fn displays(&self) -> &[Display] {
        &self.state.screens.displays
    }

    fn corner(&self, _display: usize) -> Option<(i32, i32)> {
        None
    }

    fn present(&mut self, frame: &Frame) {
        let (state, queue) = (&mut self.state, self.queue.handle());
        state
            .panel
            .present(&self.conn, &state.globals, &state.screens, &queue, frame);
        self.conn.flush().ok();
    }

    fn hide(&mut self, display: usize) {
        self.state.panel.display = display;
        self.state.panel.hide();
        self.state.pointing.forget();
        self.sync_keys();
        self.conn.flush().ok();
    }

    fn follow_front(&mut self, on: bool) {
        self.state.fronts.follows = on;
        self.state.fronts.last = self.state.front();
    }

    fn front_display(&mut self) -> Option<usize> {
        let state = &self.state;
        let front = state.front().map(|(_, display)| display);
        front.or_else(|| {
            let screen = probe::find(&self.conn, &state.globals)?;
            state.screens.number(&screen)
        })
    }

    /// Only the window under the pointer hears of it.
    fn pointer_display(&mut self) -> Option<usize> {
        None
    }

    fn animate(&mut self, on: bool) {
        let (state, queue) = (&mut self.state, self.queue.handle());
        state.panel.animate(&self.conn, &state.globals, &queue, on);
        self.conn.flush().ok();
    }

    fn show_pointer(&mut self, pointer: Pointer) {
        let queue = self.queue.handle();
        let scale = self.state.panel.scale();
        self.state
            .pointing
            .show(&self.state.globals, &queue, scale, pointer);
        self.conn.flush().ok();
    }

    fn take_keys(&mut self, needed: Keyboard) {
        let queue = self.queue.handle();
        self.state.typing.take(&queue, needed);
        self.sync_keys();
        self.conn.flush().ok();
    }

    fn watch_clicks(&mut self, on: bool) {
        self.state.outside.wanted = on;
        self.sync_keys();
        self.conn.flush().ok();
    }

    fn drag(&mut self, paths: &[String]) {
        let (state, queue) = (&mut self.state, self.queue.handle());
        let Some(serial) = state.pointing.pressed else {
            return;
        };
        let scale = state.panel.scale();
        let Some(surface) = state.panel.surface() else {
            return;
        };
        let started = state
            .dragging
            .start(&state.globals, &queue, surface, serial, paths, scale);
        if started {
            // The compositor has the pointer now, until the button comes up.
            state.pointing.let_go();
            for event in [Event::Released(Button::Primary), Event::Left] {
                state.news.push(News::Event(event));
            }
        }
        self.conn.flush().ok();
    }

    /// Only the desktop itself can do that here.
    fn shortcuts(&mut self, _wanted: &[(Request, Chord)]) -> Option<Vec<Chord>> {
        None
    }

    fn token(&mut self) -> Option<String> {
        let queue = self.queue.handle();
        let state = &mut self.state;
        let activation = state.globals.activation.as_ref()?;
        let question = activation.get_activation_token(&queue, ());
        if let (Some(serial), Some(seat)) = (state.pointing.pressed, &state.globals.seat) {
            question.set_serial(serial, seat);
        }
        if let Some(surface) = state.panel.surface() {
            question.set_surface(surface);
        }
        question.commit();
        state.token = None;
        self.queue.roundtrip(state).ok()?;
        question.destroy();
        state.token.take()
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

impl Dispatch<XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            state.token = Some(token);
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
