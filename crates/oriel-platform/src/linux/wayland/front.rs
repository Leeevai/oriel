//! What the windows of other programs do, as far as the compositor tells.

use super::State;
use crate::{Message, SystemEvent, linux::desktop::News};
use std::sync::{Arc, Mutex, PoisonError};
use wayland_client::{
    Connection, Dispatch, QueueHandle, event_created_child, globals::GlobalList,
    protocol::wl_output::WlOutput,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// Numbers for what a window is.
const ACTIVE: u32 = zwlr_foreign_toplevel_handle_v1::State::Activated as u32;
const FULL: u32 = zwlr_foreign_toplevel_handle_v1::State::Fullscreen as u32;

/// The id of the program whose window is in front, for other threads.
pub(crate) type Front = Arc<Mutex<String>>;

#[derive(Default)]
pub(super) struct Fronts {
    manager: Option<ZwlrForeignToplevelManagerV1>,
    windows: Vec<Window>,
    pub front: Front,
    /// The screen that the panel was on when this last looked.
    screen: Option<WlOutput>,
    /// Whether the window in front has the whole of it.
    full: bool,
}

struct Window {
    handle: ZwlrForeignToplevelHandleV1,
    /// The id of the program.
    app: String,
    /// The screens it is on.
    screens: Vec<WlOutput>,
    /// Whether it is in front, and whether it has the whole screen.
    active: bool,
    full: bool,
}

impl Fronts {
    pub fn new(list: &GlobalList, queue: &QueueHandle<State>) -> Self {
        Self {
            manager: list.bind(queue, 2..=3, ()).ok(),
            ..Self::default()
        }
    }

    /// Whether the compositor tells of other windows at all.
    pub fn tells(&self) -> bool {
        self.manager.is_some()
    }

    fn find(&mut self, handle: &ZwlrForeignToplevelHandleV1) -> Option<&mut Window> {
        let mut windows = self.windows.iter_mut();
        windows.find(|window| window.handle == *handle)
    }
}

impl State {
    /// Finds out which window is in front, and whether it has the whole screen of
    /// the panel.
    fn look_front(&mut self) {
        let front = self.fronts.windows.iter().find(|window| window.active);
        let app = front.map_or("", |window| &window.app);
        let mut last = self
            .fronts
            .front
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *last != app {
            app.clone_into(&mut last);
        }
        drop(last);
        let screen = self.panel.home(&self.screens).map(|on| &on.output);
        self.fronts.screen = screen.cloned();
        let full = self.fronts.windows.iter().any(|window| {
            let here = screen.is_none_or(|screen| window.screens.contains(screen));
            window.active && window.full && here
        });
        if std::mem::replace(&mut self.fronts.full, full) != full {
            let event = SystemEvent::FullScreen(full);
            self.news.push(News::Message(Message::System(event)));
        }
    }

    /// Looks again if the panel went to another screen.
    pub(super) fn follow_panel(&mut self) {
        let screen = self.panel.home(&self.screens).map(|on| &on.output);
        if screen != self.fronts.screen.as_ref() {
            self.look_front();
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.fronts.windows.push(Window {
                handle: toplevel,
                app: String::new(),
                screens: Vec::new(),
                active: false,
                full: false,
            });
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let Some(window) = state.fronts.find(handle) else {
            return;
        };
        match event {
            Event::AppId { app_id } => window.app = app_id,
            Event::OutputEnter { output } => window.screens.push(output),
            Event::OutputLeave { output } => window.screens.retain(|other| *other != output),
            Event::State { state: bytes } => {
                let (numbers, _) = bytes.as_chunks();
                let has = |wanted: u32| numbers.iter().any(|n| u32::from_ne_bytes(*n) == wanted);
                (window.active, window.full) = (has(ACTIVE), has(FULL));
            }
            Event::Done => state.look_front(),
            Event::Closed => {
                state
                    .fronts
                    .windows
                    .retain(|window| window.handle != *handle);
                handle.destroy();
                state.look_front();
            }
            _ => {}
        }
    }
}
