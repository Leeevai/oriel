//! Finds out about full screens where windows of other programs are out of sight.
//!
//! In a Wayland session, programs for X11 are not told about the windows of
//! programs for Wayland. But GNOME puts every dock above the other windows, and
//! below them while something fills the screen that the dock is on. So here are
//! two windows that nobody can see: a dock and another one. Which of them is in
//! front says what happens on the screen.

use super::{link::Link, screens::Place, window};
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, Window,
        },
    },
};

pub(crate) struct Scout {
    dock: Window,
    other: Window,
    /// The top left of the screen that the dock is on.
    at: Option<(i32, i32)>,
    /// Whether the dock was in front once. Before that, the order only says which
    /// of the two came first.
    settled: bool,
}

impl Scout {
    pub fn new(link: &Link) -> Option<Self> {
        let atoms = &link.atoms;
        let other = unseen(link, atoms._NET_WM_WINDOW_TYPE_UTILITY)?;
        let dock = unseen(link, atoms._NET_WM_WINDOW_TYPE_DOCK)?;
        link.conn.map_window(other).ok();
        Some(Self {
            dock,
            other,
            at: None,
            settled: false,
        })
    }

    /// Whether something fills a screen. This is told by a change of the order of
    /// all windows, `_NET_CLIENT_LIST_STACKING`.
    pub fn sees_full(&mut self, link: &Link, screen: Place) -> bool {
        let corner = (screen.x, screen.y);
        if self.at != Some(corner) {
            let to = ConfigureWindowAux::new().x(corner.0).y(corner.1);
            link.conn.configure_window(self.dock, &to).ok();
            link.conn.map_window(self.dock).ok();
            self.at = Some(corner);
        }
        let order = link.atoms._NET_CLIENT_LIST_STACKING;
        let order = link.numbers(link.root, order, AtomEnum::WINDOW);
        self.settled |= is_below(&order, self.other, self.dock);
        self.settled && is_below(&order, self.dock, self.other)
    }
}

/// Whether a window is below another one. The order begins at the bottom.
fn is_below(order: &[Window], one: Window, other: Window) -> bool {
    let place = |window| order.iter().position(|&at| at == window);
    matches!((place(one), place(other)), (Some(one), Some(other)) if one < other)
}

/// Makes a window of one pixel that shows nothing and takes no clicks or keys.
fn unseen(link: &Link, kind: u32) -> Option<Window> {
    let (atoms, conn) = (&link.atoms, &link.conn);
    let window = window::create(link, CreateWindowAux::new()).ok()?;
    link.describe(window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[kind]);
    let hidden = [
        atoms._NET_WM_STATE_SKIP_TASKBAR,
        atoms._NET_WM_STATE_SKIP_PAGER,
    ];
    link.describe(window, atoms._NET_WM_STATE, AtomEnum::ATOM, &hidden);
    // It is there on every workspace.
    let all = [u32::MAX];
    link.describe(window, atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL, &all);
    let bare = [2, 0, 0, 0, 0];
    link.describe(window, atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &bare);
    // The first number says that the second one counts, which is for keys.
    let hints = [1, 0, 0, 0, 0, 0, 0, 0, 0];
    let property = AtomEnum::WM_HINTS;
    link.describe(window, property.into(), property, &hints);
    let (set, input) = (shape::SO::SET, shape::SK::INPUT);
    let nothing = ClipOrdering::UNSORTED;
    conn.shape_rectangles(set, input, nothing, window, 0, 0, &[])
        .ok();
    conn.flush().ok();
    Some(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_windows_are_compared() {
        assert!(is_below(&[7, 1, 2, 9], 1, 2));
        assert!(!is_below(&[7, 2, 1, 9], 1, 2));
        for order in [&[1, 7][..], &[2, 7], &[]] {
            assert!(!is_below(order, 1, 2), "{order:?}");
        }
    }
}
