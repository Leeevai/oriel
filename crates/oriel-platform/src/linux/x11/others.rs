//! What the windows of other programs do.

use super::{
    link::Link,
    scout::Scout,
    screens::{Place, Screens},
    window::Panel,
};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, MapState,
    PropertyNotifyEvent, Window,
};

/// Looks after the window in front.
#[derive(Default)]
pub(crate) struct Others {
    pub front: Window,
    /// Whether that is on another screen than the panel, or there is none.
    away: bool,
    /// The one on top of the panel's screen then.
    behind: Window,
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
        let front = others.find_front(link);
        others.follow(link, front, x11rb::NONE);
        others
    }

    /// Whether something changed that is told here.
    pub fn concerns(&self, link: &Link, event: &PropertyNotifyEvent) -> bool {
        let (atoms, atom) = (&link.atoms, event.atom);
        if event.window == link.root {
            let order = atom == atoms._NET_CLIENT_LIST_STACKING;
            return atom == atoms._NET_ACTIVE_WINDOW
                || (order && (self.away || self.scout.is_some()))
                || (self.away && atom == atoms._NET_CURRENT_DESKTOP);
        }
        [self.front, self.behind].contains(&event.window) && atom == atoms._NET_WM_STATE
    }

    /// Looks again. The answer is whether something has the whole screen now, if
    /// that changed.
    pub fn look(&mut self, link: &Link, panel: &Panel, screen: Place) -> Option<bool> {
        let front = self.find_front(link);
        if front != self.front {
            // Some window managers put the front window above everything.
            panel.raise(link);
        }
        // While windows change, there may be none.
        self.away = !is_on(link, front, screen);
        let behind = self.away.then(|| top(link, screen)).flatten();
        self.follow(link, front, behind.unwrap_or(x11rb::NONE));
        self.screen = Some(screen);
        let scouted = self.scout.as_mut();
        let scouted = scouted.is_some_and(|scout| scout.sees_full(link, screen));
        let full = scouted || is_full(link, if self.away { self.behind } else { front });
        (full != self.full).then(|| {
            self.full = full;
            full
        })
    }

    /// The display with the window in front. The desktop is everywhere.
    pub fn display(&self, link: &Link, screens: &Screens) -> Option<usize> {
        let atoms = &link.atoms;
        let kind = link.numbers(self.front, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        if kind.contains(&atoms._NET_WM_WINDOW_TYPE_DESKTOP) {
            return None;
        }
        let (x, y) = middle(link, self.front)?;
        screens.at(x, y)
    }

    fn find_front(&self, link: &Link) -> Window {
        let front = link.numbers(link.root, link.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW);
        let front = front.first().copied().unwrap_or_default();
        // Something of this program is only in front while the panel is typed in.
        // To listen to it here as well would end the news about its keys.
        if link.made(front) { self.front } else { front }
    }

    /// Asks the server to tell about these windows, and no longer about others.
    fn follow(&mut self, link: &Link, front: Window, behind: Window) {
        let (before, now) = ([self.front, self.behind], [front, behind]);
        let some = |window: &Window| *window != x11rb::NONE;
        for window in before.into_iter().filter(some) {
            if !now.contains(&window) {
                listen(link, window, EventMask::NO_EVENT);
            }
        }
        for window in now.into_iter().filter(some) {
            if !before.contains(&window) {
                listen(link, window, EventMask::PROPERTY_CHANGE);
            }
        }
        [self.front, self.behind] = now;
    }
}

/// Chooses what this program is told about a window. Others are told on their own.
fn listen(link: &Link, window: Window, events: EventMask) {
    let aux = ChangeWindowAttributesAux::new().event_mask(events);
    link.conn.change_window_attributes(window, &aux).ok();
}

/// Whether a window is in full screen.
fn is_full(link: &Link, window: Window) -> bool {
    let atoms = &link.atoms;
    window != x11rb::NONE
        && link
            .numbers(window, atoms._NET_WM_STATE, AtomEnum::ATOM)
            .contains(&atoms._NET_WM_STATE_FULLSCREEN)
}

/// The pixel in the middle of a window, if there is such a window.
fn middle(link: &Link, window: Window) -> Option<(i32, i32)> {
    if window == x11rb::NONE {
        return None;
    }
    let size = link.conn.get_geometry(window).ok()?.reply().ok()?;
    let at = link.conn.translate_coordinates(window, link.root, 0, 0);
    let at = at.ok()?.reply().ok()?;
    let (width, height) = (i32::from(size.width), i32::from(size.height));
    Some((
        i32::from(at.dst_x) + width / 2,
        i32::from(at.dst_y) + height / 2,
    ))
}

/// Whether there is such a window, and its middle is on a screen.
fn is_on(link: &Link, window: Window, screen: Place) -> bool {
    middle(link, window).is_some_and(|(x, y)| screen.has(x, y))
}

/// The window on top of a screen, apart from those that always are.
fn top(link: &Link, screen: Place) -> Option<Window> {
    let atoms = &link.atoms;
    let root = |property, kind| link.numbers(link.root, property, kind);
    let current = root(atoms._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL);
    let corners = root(atoms._NET_DESKTOP_VIEWPORT, AtomEnum::CARDINAL);
    let order = root(atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW);
    let is_top = |window: &Window| {
        let numbers = |property, kind| link.numbers(*window, property, kind);
        let state = numbers(atoms._NET_WM_STATE, AtomEnum::ATOM);
        let kind = numbers(atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let desktop = numbers(atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL);
        let attributes = link.conn.get_window_attributes(*window).ok();
        let attributes = attributes.and_then(|asked| asked.reply().ok());
        !link.made(*window)
            && !state.contains(&atoms._NET_WM_STATE_ABOVE)
            && !state.contains(&atoms._NET_WM_STATE_HIDDEN)
            && !kind.contains(&atoms._NET_WM_WINDOW_TYPE_DOCK)
            && !kind.contains(&atoms._NET_WM_WINDOW_TYPE_DESKTOP)
            && is_shown(desktop.first(), current.first(), &corners)
            && attributes.is_some_and(|known| known.map_state == MapState::VIEWABLE)
            && is_on(link, *window, screen)
    };
    order.into_iter().rev().find(is_top)
}

/// Whether one can see the desktop of a window. Most window managers show a single
/// one on all screens. Others have one for every screen, and say where they begin.
fn is_shown(desktop: Option<&u32>, current: Option<&u32>, corners: &[u32]) -> bool {
    let (Some(&desktop), Some(&current)) = (desktop, current) else {
        return true;
    };
    let corner = |desktop: u32| corners.as_chunks::<2>().0.get(desktop as usize);
    let apart = corner(desktop).is_some_and(|at| corner(current).is_some_and(|other| at != other));
    // The highest number stands for all of them.
    desktop == current || desktop == u32::MAX || apart
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_is_shown_on_every_screen_or_on_its_own() {
        let one_place = [0; 6];
        let side_by_side = [0, 0, 1920, 0, 0, 0];
        for (desktop, corners, shown) in [
            (Some(0), &one_place[..], true),
            (Some(1), &one_place, false),
            (Some(1), &[], false),
            (Some(u32::MAX), &one_place, true),
            (None, &one_place, true),
            (Some(1), &side_by_side, true),
            (Some(2), &side_by_side, false),
            (Some(3), &side_by_side, false),
        ] {
            let answer = is_shown(desktop.as_ref(), Some(&0), corners);
            assert_eq!(answer, shown, "{desktop:?} of {corners:?}");
        }
        assert!(is_shown(Some(&1), None, &[]));
    }
}
