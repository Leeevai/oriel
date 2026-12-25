//! The connection to the X server, and what is needed with it all the time.

use std::{cell::Cell, env};
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, PropMode, Timestamp, Window},
    wrapper::ConnectionExt as _,
    xcb_ffi::{XCBConnection, load_libxcb},
};

x11rb::atom_manager! {
    /// Names that the server has numbers for.
    pub(crate) Atoms: AtomsCookie {
        CLIPBOARD,
        CLIPBOARD_MANAGER,
        INCR,
        ORIEL_DATA,
        SAVE_TARGETS,
        TARGETS,
        UTF8_STRING,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_DESKTOP_VIEWPORT,
        _NET_STARTUP_INFO,
        _NET_STARTUP_INFO_BEGIN,
        _NET_WM_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DND,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_UTILITY,
        XdndActionCopy,
        XdndAware,
        XdndDrop,
        XdndEnter,
        XdndFinished,
        XdndLeave,
        XdndPosition,
        XdndProxy,
        XdndSelection,
        XdndStatus,
        XdndTypeList,
        URIS: b"text/uri-list",
    }
}

pub(crate) struct Link {
    pub conn: XCBConnection,
    /// The number of the screen, of which there is only one these days.
    pub number: usize,
    /// The window behind all others.
    pub root: Window,
    pub atoms: Atoms,
    /// When the person did something last, by the clock of the server.
    pub time: Cell<Timestamp>,
    /// Whether the server is only there for X11 programs in a Wayland session.
    pub guest: bool,
}

impl Link {
    pub fn new() -> Result<Self, String> {
        load_libxcb().map_err(|error| format!("libxcb is missing: {error}"))?;
        let (conn, number) = XCBConnection::connect(None)
            .map_err(|error| format!("cannot reach a window system: {error}"))?;
        let atoms = Atoms::new(&conn).map_err(|error| error.to_string())?;
        let atoms = atoms.reply().map_err(|error| error.to_string())?;
        let root = conn.setup().roots[number].root;
        let guest = env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
        Ok(Self {
            conn,
            number,
            root,
            atoms,
            time: Cell::new(x11rb::CURRENT_TIME),
            guest,
        })
    }

    /// A new number for something on the server.
    pub fn id(&self) -> u32 {
        self.conn.generate_id().unwrap_or_default()
    }

    /// Whether a window belongs to this program.
    pub fn made(&self, window: Window) -> bool {
        let setup = self.conn.setup();
        window & !setup.resource_id_mask == setup.resource_id_base
    }

    /// Gives a window some words about itself.
    pub fn describe(&self, window: Window, property: Atom, kind: impl Into<Atom>, words: &[u32]) {
        self.conn
            .change_property32(PropMode::REPLACE, window, property, kind, words)
            .ok();
    }

    /// Gives a window its name and the program it belongs to.
    pub fn introduce(&self, window: Window) {
        let texts: [(Atom, Atom, &[u8]); 3] = [
            (AtomEnum::WM_NAME.into(), AtomEnum::STRING.into(), b"Oriel"),
            (self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING, b"Oriel"),
            (
                AtomEnum::WM_CLASS.into(),
                AtomEnum::STRING.into(),
                b"oriel\0Oriel\0",
            ),
        ];
        for (property, kind, text) in texts {
            self.conn
                .change_property8(PropMode::REPLACE, window, property, kind, text)
                .ok();
        }
        let process = [std::process::id()];
        self.describe(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, &process);
    }

    /// The numbers in a property of a window, if it has any.
    pub fn numbers(&self, window: Window, property: Atom, kind: impl Into<Atom>) -> Vec<u32> {
        numbers(&self.conn, window, property, kind)
    }
}

/// The numbers in a property of a window, if it has any.
pub(crate) fn numbers(
    conn: &impl Connection,
    window: Window,
    property: Atom,
    kind: impl Into<Atom>,
) -> Vec<u32> {
    let reply = conn
        .get_property(false, window, property, kind, 0, 4096)
        .ok()
        .and_then(|cookie| cookie.reply().ok());
    let values = reply.and_then(|reply| Some(reply.value32()?.collect()));
    values.unwrap_or_default()
}
