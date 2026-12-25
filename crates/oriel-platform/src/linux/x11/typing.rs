//! The keyboard, which the window takes only while something is typed.

use super::{super::keyboard::Keys, link::Link, window};
use oriel_ui::{Event, Keyboard};
use std::sync::Once;
use x11rb::protocol::{
    xkb::{self, ConnectionExt as _, EventType, MapPart, SelectEventsAux},
    xproto::{
        AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
        EventMask, FocusInEvent, InputFocus, KeyPressEvent, NotifyMode, Window,
    },
};

pub(crate) struct Typing {
    /// What the keys mean, once that matters.
    pub keys: Option<Keys>,
    wanted: Keyboard,
    /// Whether keys come here now.
    focused: bool,
    /// Who had the keyboard before.
    before: Option<Window>,
    /// In a Wayland session, only windows that are managed get the keyboard. This
    /// one is there for nothing else.
    stand_in: Option<Window>,
}

impl Typing {
    pub fn new(link: &Link) -> Self {
        let version = link.conn.xkb_use_extension(1, 0).ok();
        version.and_then(|cookie| cookie.reply().ok());
        // A key that is held presses again and again without being released.
        let keyboard = xkb::ID::USE_CORE_KBD.into();
        let repeats = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
        let none = xkb::BoolCtrl::from(0_u32);
        link.conn
            .xkb_per_client_flags(keyboard, repeats, repeats, none, none, none)
            .ok();
        let changes = EventType::NEW_KEYBOARD_NOTIFY | EventType::MAP_NOTIFY;
        select(link, EventType::from(0_u16), changes);
        Self {
            keys: None,
            wanted: Keyboard::Nothing,
            focused: false,
            before: None,
            stand_in: None,
        }
    }

    /// Reads what the keys mean, now or again.
    pub fn read_keys(&mut self, link: &Link) {
        if self.keys.is_none() {
            self.keys = Keys::new();
        }
        // The connection lives as long as the program.
        let connection = link.conn.get_raw_xcb_connection();
        let keys = self.keys.as_mut();
        if !keys.is_some_and(|keys| unsafe { keys.ask(connection) }) {
            static SAID: Once = Once::new();
            SAID.call_once(|| {
                eprintln!("oriel: cannot read the keyboard, which takes libxkbcommon-x11");
            });
        }
    }

    /// What is held has changed.
    pub fn held(&mut self, event: &xkb::StateNotifyEvent) {
        if let Some(keys) = &mut self.keys {
            let bits = |mask| u32::from(u16::from(mask));
            let modifiers = [
                bits(event.base_mods),
                bits(event.latched_mods),
                bits(event.locked_mods),
            ];
            let layouts = [
                event.base_group as u32,
                event.latched_group as u32,
                u32::from(u8::from(event.locked_group)),
            ];
            keys.hold(modifiers, layouts);
        }
    }

    /// Takes the keyboard for the window, or gives it back.
    pub fn take(&mut self, link: &Link, panel: &window::Panel, needed: Keyboard) {
        let had = self.wanted != Keyboard::Nothing;
        self.wanted = needed;
        let wants = needed != Keyboard::Nothing;
        if wants == had {
            return;
        }
        let state = EventType::STATE_NOTIFY;
        let none = EventType::from(0_u16);
        if wants {
            select(link, none, state);
            self.read_keys(link);
            self.focus(link, panel);
        } else {
            select(link, state, none);
            self.leave(link);
        }
    }

    /// The window is on the screen now, so it can have the keyboard.
    pub fn shown(&mut self, link: &Link, panel: &window::Panel) {
        if self.wanted != Keyboard::Nothing && !self.focused {
            self.focus(link, panel);
        }
    }

    fn focus(&mut self, link: &Link, panel: &window::Panel) {
        let Some(place) = panel.place() else {
            return;
        };
        if link.guest {
            if self.stand_in.is_none() {
                self.stand_in = stand_in(link);
            }
            let Some(window) = self.stand_in else {
                return;
            };
            let at = ConfigureWindowAux::new()
                .x(i32::from(place.x) + i32::from(place.width) / 2)
                .y(i32::from(place.y));
            link.conn.configure_window(window, &at).ok();
            link.conn.map_window(window).ok();
            activate(link, window);
            return;
        }
        let before = link.conn.get_input_focus().ok();
        let before = before.and_then(|cookie| cookie.reply().ok());
        self.before = before
            .map(|reply| reply.focus)
            .filter(|&window| window != panel.id);
        give_focus(link, panel.id);
    }

    fn leave(&mut self, link: &Link) {
        if let Some(window) = self.stand_in {
            link.conn.unmap_window(window).ok();
        }
        // If somebody else has the keyboard already, it stays there.
        if let Some(before) = self.before.take()
            && self.focused
        {
            give_focus(link, before);
        }
        self.focused = false;
    }

    /// The keyboard came here.
    pub fn arrived(&mut self) {
        self.focused = true;
    }

    /// The keyboard went somewhere else. The answer is what that means.
    pub fn went(&mut self, event: &FocusInEvent) -> Option<Event> {
        // Shortcuts of the desktop take it for a moment only.
        if [NotifyMode::GRAB, NotifyMode::UNGRAB].contains(&event.mode) {
            return None;
        }
        let had = std::mem::take(&mut self.focused);
        self.before = None;
        (had && self.wanted != Keyboard::Nothing).then_some(Event::PressedOutside)
    }

    pub fn pressed(&mut self, event: &KeyPressEvent) -> Option<Event> {
        let recording = self.wanted == Keyboard::Recording;
        let keys = self.keys.as_mut()?;
        keys.press(u32::from(event.detail), recording)
    }
}

/// Stops and starts events about the keyboard.
fn select(link: &Link, stop: EventType, start: EventType) {
    let keyboard = xkb::ID::USE_CORE_KBD.into();
    let parts = MapPart::KEY_TYPES
        | MapPart::KEY_SYMS
        | MapPart::MODIFIER_MAP
        | MapPart::EXPLICIT_COMPONENTS
        | MapPart::KEY_ACTIONS
        | MapPart::VIRTUAL_MODS
        | MapPart::VIRTUAL_MOD_MAP;
    let details = SelectEventsAux::new();
    link.conn
        .xkb_select_events(keyboard, stop, start, parts, parts, &details)
        .ok();
}

/// If the window is gone by now, nobody has the keyboard until the next click.
fn give_focus(link: &Link, window: Window) {
    let lost = InputFocus::POINTER_ROOT;
    // Not the time of the last click or key here. The panel may be opened by a
    // command after others had the keyboard, and older times do not count then.
    let now = x11rb::CURRENT_TIME;
    link.conn.set_input_focus(lost, window, now).ok();
}

/// A window of one pixel that nobody sees, and that can have the keyboard.
fn stand_in(link: &Link) -> Option<Window> {
    let atoms = &link.atoms;
    let events = EventMask::FOCUS_CHANGE | EventMask::KEY_PRESS | EventMask::KEY_RELEASE;
    let window = window::create(link, CreateWindowAux::new().event_mask(events)).ok()?;
    let kind = [atoms._NET_WM_WINDOW_TYPE_UTILITY];
    link.describe(window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &kind);
    let hidden = [
        atoms._NET_WM_STATE_SKIP_TASKBAR,
        atoms._NET_WM_STATE_SKIP_PAGER,
    ];
    link.describe(window, atoms._NET_WM_STATE, AtomEnum::ATOM, &hidden);
    // No title bar and no borders.
    let bare = [2, 0, 0, 0, 0];
    link.describe(window, atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &bare);
    Some(window)
}

/// Asks the window manager to put a window in front and give it the keyboard.
fn activate(link: &Link, window: Window) {
    // 2 stands for something the person did, not the program, and 0 for now.
    let data = [2, 0, 0, 0, 0];
    let message = ClientMessageEvent::new(32, window, link.atoms._NET_ACTIVE_WINDOW, data);
    let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    link.conn.send_event(false, link.root, to, message).ok();
}
