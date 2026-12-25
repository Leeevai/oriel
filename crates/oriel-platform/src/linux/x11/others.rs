//! What the windows of other programs do.

use super::{link::Link, scout::Scout, screens::Place, window::Panel};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, PropertyNotifyEvent, Window,
};

/// Looks after the window in front.
#[derive(Default)]
pub(crate) struct Others {
    front: Window,
    /// Who knows about windows that cannot be seen from here, if there are any.
    scout: Option<Scout>,
    /// The screen that the panel was on when this last looked.
    pub screen: Option<Place>,
    /// Whether something has the whole of it.
    full: bool,
}

impl Others {
    /// Finds the window in front, and asks the server to tell when that changes.
    pub fn new(link: &Link) -> Self {
        listen(link, link.root, EventMask::PROPERTY_CHANGE);
        let mut others = Self {
            scout: link.guest.then(|| Scout::new(link)).flatten(),
            ..Self::default()
        };
        others.find_front(link);
        others
    }

    /// Whether something changed that is told here.
    pub fn concerns(&self, link: &Link, event: &PropertyNotifyEvent) -> bool {
        let atoms = &link.atoms;
        if event.window == link.root {
            let order = event.atom == atoms._NET_CLIENT_LIST_STACKING;
            return event.atom == atoms._NET_ACTIVE_WINDOW || (order && self.scout.is_some());
        }
        event.window == self.front && event.atom == atoms._NET_WM_STATE
    }

    /// Looks again. The answer is whether something has the whole screen now, if
    /// that changed.
    pub fn look(&mut self, link: &Link, panel: &Panel, screen: Place) -> Option<bool> {
        if self.find_front(link) {
            // Some window managers put the front window above everything.
            panel.raise(link);
        }
        self.screen = Some(screen);
        let scouted = self.scout.as_mut();
        let scouted = scouted.is_some_and(|scout| scout.sees_full(link, screen));
        let full = scouted || self.is_full(link, screen).unwrap_or(false);
        (full != self.full).then(|| {
            self.full = full;
            full
        })
    }

    /// Says whether another window is in front.
    fn find_front(&mut self, link: &Link) -> bool {
        let front = link.numbers(link.root, link.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW);
        let front = front.first().copied().unwrap_or_default();
        // Something of this program is only in front while the panel is typed in.
        // To listen to it here as well would end the news about its keys.
        if front == self.front || link.made(front) {
            return false;
        }
        if self.front != x11rb::NONE {
            listen(link, self.front, EventMask::NO_EVENT);
        }
        if front != x11rb::NONE {
            listen(link, front, EventMask::PROPERTY_CHANGE);
        }
        self.front = front;
        true
    }

    fn is_full(&self, link: &Link, screen: Place) -> Option<bool> {
        let atoms = &link.atoms;
        if self.front == x11rb::NONE {
            return None;
        }
        let state = link.numbers(self.front, atoms._NET_WM_STATE, AtomEnum::ATOM);
        if !state.contains(&atoms._NET_WM_STATE_FULLSCREEN) {
            return Some(false);
        }
        let conn = &link.conn;
        let size = conn.get_geometry(self.front).ok()?.reply().ok()?;
        let at = conn.translate_coordinates(self.front, link.root, 0, 0);
        let at = at.ok()?.reply().ok()?;
        let (x, y) = (i32::from(at.dst_x), i32::from(at.dst_y));
        let (width, height) = (i32::from(size.width), i32::from(size.height));
        let middle = (x + width / 2 - screen.x, y + height / 2 - screen.y);
        Some((0..screen.width).contains(&middle.0) && (0..screen.height).contains(&middle.1))
    }
}

/// Chooses what this program is told about a window. Others are told on their own.
fn listen(link: &Link, window: Window, events: EventMask) {
    let aux = ChangeWindowAttributesAux::new().event_mask(events);
    link.conn.change_window_attributes(window, &aux).ok();
}
