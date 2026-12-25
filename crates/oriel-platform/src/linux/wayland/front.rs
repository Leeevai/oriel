//! What the windows of other programs do, as far as the compositor tells.

use super::State;
use crate::{Message, SystemEvent, linux::desktop::News};
use std::sync::{Arc, Mutex, PoisonError};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, backend::ObjectId, event_created_child,
    globals::GlobalList, protocol::wl_output::WlOutput,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// Numbers for what a window is.
const ACTIVE: u32 = zwlr_foreign_toplevel_handle_v1::State::Activated as u32;
const FULL: u32 = zwlr_foreign_toplevel_handle_v1::State::Fullscreen as u32;
const MINIMIZED: u32 = zwlr_foreign_toplevel_handle_v1::State::Minimized as u32;

/// The id of the program whose window is in front, for other threads.
pub(crate) type Front = Arc<Mutex<String>>;

#[derive(Default)]
pub(super) struct Fronts {
    manager: Option<ZwlrForeignToplevelManagerV1>,
    windows: Vec<Window>,
    pub front: Front,
    /// The screen that the panel was on when this last looked.
    screen: Option<WlOutput>,
    /// Whether a window has the whole of it.
    full: bool,
    /// How often a window came to the front.
    turns: u32,
    /// Whether to tell when somebody goes to another window, the one that they were in
    /// last, and its display.
    pub follows: bool,
    pub last: Option<(ObjectId, usize)>,
}

struct Window {
    handle: ZwlrForeignToplevelHandleV1,
    /// The id of the program.
    app: String,
    state: Known<WlOutput>,
}

/// What the compositor said about a window.
struct Known<S> {
    /// The screens it is on, and the one that it left last.
    screens: Vec<S>,
    left: Option<S>,
    /// Whether it is in front, whether it has the whole screen, and whether it is
    /// minimized.
    active: bool,
    full: bool,
    away: bool,
    /// Whatever came to the front later has a higher number.
    turn: u32,
}

impl<S: PartialEq> Known<S> {
    fn new() -> Self {
        Self {
            screens: Vec::new(),
            left: None,
            active: false,
            full: false,
            away: false,
            turn: 0,
        }
    }

    fn leave(&mut self, screen: S) {
        self.screens.retain(|other| *other != screen);
        self.left = Some(screen);
    }

    /// The one screen that it is on. In full screen, Sway takes windows off all of them.
    fn screen(&self, exists: impl Fn(&S) -> bool) -> Option<&S> {
        let mut on = self.screens.iter().filter(|on| exists(on));
        match (on.next(), on.next()) {
            (None, _) => self.left.as_ref().filter(|left| exists(left)),
            (one, None) => one,
            // It is on its way from one to the other.
            _ => None,
        }
    }

    /// Whether it is on a screen, as far as anybody can tell. In full screen, Sway
    /// takes windows off all of them, so the last one counts. A window that starts
    /// like that was never on any, and can be anywhere.
    fn is_on(&self, screen: &S, exists: impl Fn(&S) -> bool) -> bool {
        let mut on = self.screens.iter().filter(|on| exists(on)).peekable();
        if on.peek().is_some() {
            return on.any(|on| on == screen);
        }
        let left = self.left.as_ref().filter(|left| exists(left));
        left.is_none_or(|left| left == screen)
    }
}

/// Whether a window has the whole of a screen. That is still so while somebody works
/// on another one. If nothing is in front, they went to an empty workspace.
fn is_taken<'a, S: PartialEq + 'a>(
    windows: impl Iterator<Item = &'a Known<S>> + Clone,
    screen: Option<&S>,
    exists: impl Fn(&S) -> bool,
) -> bool {
    let here = |window: &&Known<S>| {
        !window.away && screen.is_none_or(|screen| window.is_on(screen, &exists))
    };
    let last = windows
        .clone()
        .filter(here)
        .max_by_key(|window| window.turn);
    let any = windows.clone().any(|window| window.active);
    any && last.is_some_and(|window| window.full && window.turn > 0)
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
    /// Finds out which window is in front, and whether one has the whole screen of
    /// the panel.
    fn look_front(&mut self) {
        let windows = self.fronts.windows.iter();
        let front = windows.clone().find(|window| window.state.active);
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
        let known = windows.map(|window| &window.state);
        let full = is_taken(known, screen, |other| self.screens.has(other));
        self.fronts.screen = screen.cloned();
        if std::mem::replace(&mut self.fronts.full, full) != full {
            let event = SystemEvent::FullScreen(full);
            self.news.push(News::Message(Message::System(event)));
        }
        self.look_for_front();
    }

    /// The window in front, and which display it is on.
    pub(super) fn front(&self) -> Option<(ObjectId, usize)> {
        let mut windows = self.fronts.windows.iter();
        let window = windows.find(|window| window.state.active)?;
        let screen = window.state.screen(|screen| self.screens.has(screen))?;
        Some((window.handle.id(), self.screens.number(screen)?))
    }

    /// Tells if somebody went to another window, or took theirs to another screen.
    pub(super) fn look_for_front(&mut self) {
        let front = self.front().filter(|_| self.fronts.follows);
        if let Some((_, display)) = front.as_ref().filter(|_| front != self.fronts.last) {
            let went = SystemEvent::Went(*display);
            self.news.push(News::Message(Message::System(went)));
            self.fronts.last = front;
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
                state: Known::new(),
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
        let turn = state.fronts.turns + 1;
        let Some(window) = state.fronts.find(handle) else {
            return;
        };
        match event {
            Event::AppId { app_id } => window.app = app_id,
            Event::OutputEnter { output } => window.state.screens.push(output),
            Event::OutputLeave { output } => window.state.leave(output),
            Event::State { state: bytes } => {
                let (numbers, _) = bytes.as_chunks();
                let has = |wanted: u32| numbers.iter().any(|n| u32::from_ne_bytes(*n) == wanted);
                let known = &mut window.state;
                let before = std::mem::replace(&mut known.active, has(ACTIVE));
                (known.full, known.away) = (has(FULL), has(MINIMIZED));
                if known.active && !before {
                    known.turn = turn;
                    state.fronts.turns = turn;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: char = 'L';
    const RIGHT: char = 'R';

    /// Windows on these screens that came to the front in this order.
    fn windows<const N: usize>(screens: [char; N]) -> [Known<char>; N] {
        let mut turn = 0;
        screens.map(|screen| {
            turn += 1;
            let mut window = Known::new();
            window.screens.push(screen);
            window.active = turn == N as u32;
            window.turn = turn;
            window
        })
    }

    fn taken(windows: &[Known<char>], screen: char) -> bool {
        is_taken(windows.iter(), Some(&screen), |other| {
            [LEFT, RIGHT].contains(other)
        })
    }

    #[test]
    fn a_window_in_full_screen_has_the_screen_that_it_is_on() {
        let mut all = windows([RIGHT]);
        assert!(!taken(&all, RIGHT));
        all[0].full = true;
        assert!(taken(&all, RIGHT));
        assert!(!taken(&all, LEFT));
    }

    #[test]
    fn it_is_on_one_screen_or_on_its_way() {
        let exists = |screen: &char| [LEFT, RIGHT].contains(screen);
        let [mut window] = windows([LEFT]);
        assert_eq!(window.screen(exists), Some(&LEFT));
        window.screens.push(RIGHT);
        assert_eq!(window.screen(exists), None);
        window.leave(LEFT);
        assert_eq!(window.screen(exists), Some(&RIGHT));
        window.leave(RIGHT);
        assert_eq!(window.screen(exists), Some(&RIGHT), "it fills that");
        window.leave('?');
        assert_eq!(window.screen(exists), None, "that was unplugged");
    }

    #[test]
    fn it_is_where_it_was_last_if_nobody_says_more() {
        let [mut film] = windows([RIGHT]);
        film.full = true;
        // Sway says this right after the window got the whole screen.
        film.leave(RIGHT);
        assert!(taken(std::slice::from_ref(&film), RIGHT));
        assert!(!taken(std::slice::from_ref(&film), LEFT));
        // The screen was unplugged, or the window started in full screen.
        for left in [Some('?'), None] {
            film.left = left;
            assert!(taken(std::slice::from_ref(&film), RIGHT), "{left:?}");
            assert!(taken(std::slice::from_ref(&film), LEFT), "{left:?}");
        }
    }

    #[test]
    fn it_keeps_the_screen_while_somebody_works_on_another() {
        let mut all = windows([RIGHT, LEFT]);
        all[0].full = true;
        assert!(taken(&all, RIGHT));
        assert!(!taken(&all, LEFT));
        // Another window came to the front there.
        let mut all = windows([RIGHT, RIGHT, LEFT]);
        all[0].full = true;
        assert!(!taken(&all, RIGHT));
        // That one is minimized now, and then the other one, too.
        all[1].away = true;
        assert!(taken(&all, RIGHT));
        all[0].away = true;
        assert!(!taken(&all, RIGHT));
        // Nothing is in front on an empty workspace.
        let mut all = windows([RIGHT]);
        (all[0].full, all[0].active) = (true, false);
        assert!(!taken(&all, RIGHT));
    }
}
