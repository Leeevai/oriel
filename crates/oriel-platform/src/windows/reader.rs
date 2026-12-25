//! What the window says to screen readers, which ask it with a message.

use super::window::WISH;
use crate::reader;
use accesskit::{ActionHandler, ActionRequest};
use accesskit_windows::Adapter;
use std::sync::{Mutex, PoisonError};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Accessibility::UiaRootObjectId,
        Input::KeyboardAndMouse::GetFocus,
        WindowsAndMessaging::{OBJID_CLIENT, PostMessageW},
    },
};

/// What screen readers want and did not get yet.
static WISHES: Mutex<Vec<ActionRequest>> = Mutex::new(Vec::new());

/// Has the thread of the window do what a screen reader wants. It asks on another one.
struct Later(isize);

impl ActionHandler for Later {
    fn do_action(&mut self, request: ActionRequest) {
        let mut wishes = WISHES.lock().unwrap_or_else(PoisonError::into_inner);
        wishes.push(request);
        let window = HWND(self.0 as *mut _);
        unsafe { PostMessageW(Some(window), WISH, WPARAM(0), LPARAM(0)) }.ok();
    }
}

/// Does what screen readers want.
pub(crate) fn grant() {
    // Others can go on wishing while these are granted.
    let wishes = std::mem::take(&mut *WISHES.lock().unwrap_or_else(PoisonError::into_inner));
    for wish in wishes {
        reader::act(wish);
    }
}

fn adapter(window: HWND) -> Adapter {
    let has_keys = unsafe { GetFocus() } == window;
    Adapter::new(window, has_keys, Later(window.0 as isize))
}

/// Has everything ready before a screen reader asks.
pub(crate) fn prepare(window: HWND) {
    reader::asked(|| adapter(window), |_, _| {});
}

/// Answers a screen reader, unless it asks for something that the system knows.
pub(crate) fn asked(window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    // Below zero are the parts of any window. Many programs ask for its cursor.
    let part = lparam.0 as i32;
    if part < 0 && part != UiaRootObjectId && part != OBJID_CLIENT.0 {
        return None;
    }
    let answer = reader::asked(
        || adapter(window),
        |adapter, first| adapter.handle_wm_getobject(wparam, lparam, first),
    );
    // The system asks for more while it is given this.
    Some(answer??.into())
}
