//! The one window. It is above all others, and a click does not give it the
//! keyboard.

use super::surface::Surface;
use crate::runtime::{Runtime, with};
use oriel_draw::{Pixmap, PxRect};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, KillTimer, MA_NOACTIVATE,
            PostMessageW, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCoalescableTimer, SetWindowPos, ShowWindow,
            WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
            WM_MOUSEACTIVATE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::{Error, Result, w},
};

/// Another thread sent something.
pub(crate) const DELIVER: u32 = WM_APP;
/// The screen is about to show another frame.
pub(crate) const FRAME: u32 = WM_APP + 1;
/// The timer for what happens later.
const LATER: usize = 1;

pub(crate) struct Window {
    handle: HWND,
    surface: Surface,
    /// Whether it is on the screen.
    shown: bool,
}

impl Window {
    /// Makes a window that is not on the screen yet.
    pub fn new() -> Result<Self> {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(answer),
            hInstance: unsafe { GetModuleHandleW(None) }?.into(),
            lpszClassName: w!("Oriel"),
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&class) } == 0 {
            return Err(Error::from_thread());
        }
        // Tool windows are not in the taskbar, and on every virtual desktop.
        let kind = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let handle = unsafe {
            CreateWindowExW(
                kind,
                class.lpszClassName,
                w!("Oriel"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(class.hInstance),
                None,
            )
        }?;
        Ok(Self {
            handle,
            surface: Surface::new(),
            shown: false,
        })
    }

    pub fn handle(&self) -> HWND {
        self.handle
    }

    /// Puts the window at a place among the pixels of all screens, and shows its
    /// pixels. Those in `changed` are different from the last time.
    pub fn show(&mut self, at: POINT, pixels: &Pixmap, changed: &[PxRect]) {
        if changed.is_empty() {
            Surface::place(self.handle, at);
        } else {
            self.surface.show(self.handle, at, pixels, changed);
        }
        if !std::mem::replace(&mut self.shown, true) {
            unsafe { ShowWindow(self.handle, SW_SHOWNOACTIVATE) }
                .ok()
                .ok();
            self.raise();
        }
    }

    /// Takes the window off the screen.
    pub fn hide(&mut self) {
        if std::mem::replace(&mut self.shown, false) {
            unsafe { ShowWindow(self.handle, SW_HIDE) }.ok().ok();
        }
    }

    /// Puts the window above others that want to be above all others too.
    pub fn raise(&self) {
        let only_order = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.handle, Some(HWND_TOPMOST), 0, 0, 0, 0, only_order) }.ok();
    }

    /// Asks for a wake-up in this many seconds, in place of an earlier one.
    pub fn set_timer(&self, wait: f64) {
        let wait = wait.max(0.0) * 1000.0;
        // The system may group this with other work, to wake up less often.
        let tolerance = (wait * 0.1).clamp(1.0, 250.0) as u32;
        let wait = wait.ceil().min(f64::from(i32::MAX)) as u32;
        unsafe { SetCoalescableTimer(Some(self.handle), LATER, wait, None, tolerance) };
    }

    pub fn stop_timer(&self) {
        // It fails if there is none.
        unsafe { KillTimer(Some(self.handle), LATER) }.ok();
    }

    /// Asks the window to go away, and the program to end with it.
    pub fn close(&self) {
        unsafe { PostMessageW(Some(self.handle), WM_CLOSE, WPARAM(0), LPARAM(0)) }.ok();
    }
}

/// Answers what the system says to the window.
unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        DELIVER => with(Runtime::deliver),
        FRAME => with(Runtime::frame),
        WM_TIMER => with(|runtime| {
            // It would come again and again.
            runtime.host.window.stop_timer();
            runtime.wake();
        }),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with(Runtime::find_screens),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => {
            with(|runtime| runtime.handler.stop(&mut runtime.host));
            unsafe { DestroyWindow(window) }.ok();
        }
        // The person logs off, unless that was called off. There may be no time
        // for anything after this.
        WM_ENDSESSION if wparam.0 != 0 => {
            with(|runtime| runtime.handler.stop(&mut runtime.host));
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
