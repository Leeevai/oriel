//! The one window. It is above all others, and a click does not give it the
//! keyboard.

use super::{drag, drop, events, power, reader, surface::Surface, tray};
use crate::runtime::{Runtime, with};
use oriel_draw::{Pixmap, PxRect};
use oriel_ui::{Button, Event, Keyboard, Pointer};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            Input::{
                HRAWINPUT,
                Ime::{
                    CANDIDATEFORM, CFS_CANDIDATEPOS, HIMC, IACE_DEFAULT,
                    ISC_SHOWUICOMPOSITIONWINDOW, ImmAssociateContextEx, ImmGetContext,
                    ImmReleaseContext, ImmSetCandidateWindow,
                },
                KeyboardAndMouse::{
                    INPUT, ReleaseCapture, SendInput, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                    TrackMouseEvent,
                },
                RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices,
            },
            Shell::{ABN_FULLSCREENAPP, NIN_SELECT},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetMessagePos,
                GetMessageTime, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_IBEAM, KillTimer,
                LoadCursorW, MA_NOACTIVATE, PostMessageW, PostQuitMessage, RegisterClassExW,
                SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SetCoalescableTimer, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
                WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_CONTEXTMENU,
                WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_GETOBJECT,
                WM_HOTKEY, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_SETCONTEXT,
                WM_IME_STARTCOMPOSITION, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR,
                WM_SETFOCUS, WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
                WM_TIMECHANGE, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_LAYERED,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, Result},
};

/// Another thread sent something.
pub(crate) const DELIVER: u32 = WM_APP;
/// The screen is about to show another frame.
pub(crate) const FRAME: u32 = WM_APP + 1;
/// Files are to be dragged out of the window.
pub(crate) const DRAG: u32 = WM_APP + 2;
/// Something happened to the icon in the taskbar.
pub(crate) const TRAY: u32 = WM_APP + 3;
/// The taskbar says something to all bars.
pub(crate) const TASKBAR: u32 = WM_APP + 4;
/// A screen reader wants something.
pub(crate) const WISH: u32 = WM_APP + 5;
/// The icon was chosen with the keyboard. The system has no name for it here.
const KEY_SELECT: u32 = NIN_SELECT + 1;
/// What windows of this kind are called.
pub(crate) const CLASS: &str = "Oriel";
/// The timer for what happens later.
const LATER: usize = 1;
/// What mice are called among all devices that people use: a page and a number.
const MICE: (u16, u16) = (1, 2);

pub(crate) struct Window {
    handle: HWND,
    surface: Surface,
    /// Whether it is on the screen.
    shown: bool,
    /// Which window had the keyboard before.
    before: Option<HWND>,
}

impl Window {
    /// Makes a window that is not on the screen yet.
    pub fn new() -> Result<Self> {
        let name = HSTRING::from(CLASS);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(answer),
            hInstance: unsafe { GetModuleHandleW(None) }?.into(),
            lpszClassName: PCWSTR(name.as_ptr()),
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
                &name,
                &name,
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
            before: None,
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

    /// Asks to be told when the pointer leaves the window. If it is not there, that
    /// is at once.
    pub fn await_leaving(&self) {
        let mut wish = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.handle,
            dwHoverTime: 0,
        };
        unsafe { TrackMouseEvent(&mut wish) }.ok();
    }

    /// Follows the pointer outside of the window too, or stops doing so.
    pub fn capture(&self, on: bool) {
        if on {
            unsafe { SetCapture(self.handle) };
        } else {
            unsafe { ReleaseCapture() }.ok();
        }
    }

    /// Has the system tell of everything that mice do, also over other windows, or
    /// stop doing so.
    pub fn watch_mice(&self, on: bool) {
        let mice = RAWINPUTDEVICE {
            usUsagePage: MICE.0,
            usUsage: MICE.1,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.handle } else { HWND::default() },
        };
        unsafe { RegisterRawInputDevices(&[mice], size_of::<RAWINPUTDEVICE>() as u32) }.ok();
    }

    /// Takes the keyboard, or gives it back to whoever had it.
    pub fn take_keys(&mut self, needed: Keyboard) {
        let front = unsafe { GetForegroundWindow() };
        if needed == Keyboard::Nothing {
            let before = self.before.take();
            if front != self.handle {
                return;
            }
            let given = before.is_some_and(|before| unsafe { SetForegroundWindow(before) }.into());
            if !given && self.shown {
                // It is gone. The system finds another one when this window goes too.
                unsafe {
                    let _ = ShowWindow(self.handle, SW_HIDE);
                    let _ = ShowWindow(self.handle, SW_SHOWNOACTIVATE);
                }
            }
            return;
        }
        // Input methods would keep the keys that are to be recorded for themselves.
        let methods = match needed {
            Keyboard::Recording => 0,
            _ => IACE_DEFAULT,
        };
        unsafe { ImmAssociateContextEx(self.handle, HIMC::default(), methods) }
            .ok()
            .ok();
        if front == self.handle {
            return;
        }
        self.before = (!front.is_invalid()).then_some(front);
        if !unsafe { SetForegroundWindow(self.handle) }.as_bool() {
            // Only whoever had the last input may come to the front. This is one that
            // does nothing.
            let nothing = [INPUT::default()];
            unsafe {
                SendInput(&nothing, size_of::<INPUT>() as i32);
                let _ = SetForegroundWindow(self.handle);
            }
        }
    }

    /// Has input methods show what else they can write at a place in the window.
    pub fn suggest_at(&self, at: POINT) {
        let form = CANDIDATEFORM {
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: at,
            ..Default::default()
        };
        unsafe {
            let context = ImmGetContext(self.handle);
            let _ = ImmSetCandidateWindow(context, &form);
            let _ = ImmReleaseContext(self.handle, context);
        }
    }

    /// Asks the window to go away, and the program to end with it.
    pub fn close(&self) {
        unsafe { PostMessageW(Some(self.handle), WM_CLOSE, WPARAM(0), LPARAM(0)) }.ok();
    }
}

/// Gives the pointer a shape, until it moves over something else.
pub(crate) fn show_pointer(pointer: Pointer) {
    let shape = match pointer {
        Pointer::Arrow => IDC_ARROW,
        Pointer::Hand => IDC_HAND,
        Pointer::Text => IDC_IBEAM,
    };
    unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
}

/// Two halves of a number that are a place.
fn halves(both: u32) -> POINT {
    POINT {
        x: i32::from(both as i16),
        y: i32::from((both >> 16) as i16),
    }
}

/// The place that comes with a message of the mouse, among the pixels of all
/// screens.
fn place(window: HWND, lparam: LPARAM) -> POINT {
    let mut at = halves(lparam.0 as u32);
    unsafe { ClientToScreen(window, &mut at) }.ok().ok();
    at
}

fn press(button: Button, window: HWND, lparam: LPARAM) {
    let (at, time) = (place(window, lparam), unsafe { GetMessageTime() } as u32);
    let held = events::held();
    with(move |runtime| runtime.pressed(button, at, time, held));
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
        DRAG => drag::run(window),
        WISH => reader::grant(),
        WM_GETOBJECT => {
            if let Some(result) = reader::asked(window, wparam, lparam) {
                return result;
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        TRAY => match lparam.0 as u32 & 0xFFFF {
            NIN_SELECT | KEY_SELECT => with(Runtime::picked),
            WM_CONTEXTMENU => tray::show_menu(window, halves(wparam.0 as u32)),
            _ => {}
        },
        TASKBAR if wparam.0 as u32 == ABN_FULLSCREENAPP => with(Runtime::screen_taken),
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            let dark = power::is_dark(event, lparam);
            with(move |runtime| runtime.power_changed(event, dark));
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => with(move |runtime| runtime.session_changed(wparam.0 as u32)),
        WM_TIMER => with(|runtime| {
            // It would come again and again.
            runtime.host.window.stop_timer();
            runtime.wake();
        }),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with(Runtime::find_screens),
        WM_SETTINGCHANGE | WM_TIMECHANGE => with(Runtime::set_up),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (at, held) = (place(window, lparam), events::held());
            with(move |runtime| runtime.pointed(at, held));
        }
        WM_MOUSELEAVE => with(Runtime::left),
        WM_LBUTTONDOWN => press(Button::Primary, window, lparam),
        WM_RBUTTONDOWN => press(Button::Secondary, window, lparam),
        WM_LBUTTONUP => with(|runtime| runtime.released(Button::Primary)),
        WM_RBUTTONUP => with(|runtime| runtime.released(Button::Secondary)),
        WM_CAPTURECHANGED => with(Runtime::interrupted),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let turned = (wparam.0 >> 16) as i16;
            let event = events::scrolled(turned, message == WM_MOUSEHWHEEL);
            with(move |runtime| runtime.event(event));
        }
        WM_INPUT => {
            if events::is_press(HRAWINPUT(lparam.0 as *mut _)) {
                let at = halves(unsafe { GetMessagePos() });
                with(move |runtime| runtime.pressed_anywhere(at));
            }
            // The system has something to clean up.
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_SETCURSOR if lparam.0 as u16 == HTCLIENT as u16 => {
            with(|runtime| show_pointer(runtime.host.pointer));
            return LRESULT(1);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (code, held) = (wparam.0 as u16, events::held());
            with(move |runtime| {
                runtime.holds(held);
                runtime.key(code, held);
            });
        }
        WM_KEYUP => {
            let held = events::held();
            with(move |runtime| runtime.holds(held));
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_CHAR => {
            let (unit, held) = (wparam.0 as u16, events::held());
            with(move |runtime| runtime.typed(unit, held));
        }
        WM_HOTKEY => with(move |runtime| runtime.asked(wparam.0)),
        // The system would look for a menu.
        WM_SYSKEYUP | WM_SYSCHAR => {}
        WM_SETFOCUS => crate::reader::has_keys(true),
        WM_KILLFOCUS => {
            crate::reader::has_keys(false);
            with(Runtime::lost_keys);
        }
        WM_IME_SETCONTEXT => {
            // What is being composed is shown in the panel, not in a window above it.
            let parts = LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
            return unsafe { DefWindowProcW(window, message, wparam, parts) };
        }
        WM_IME_STARTCOMPOSITION => with(|runtime| runtime.host.suggest()),
        WM_IME_COMPOSITION => {
            for event in events::composed(window, lparam.0 as u32) {
                with(move |runtime| runtime.event(event));
            }
        }
        WM_IME_ENDCOMPOSITION => {
            with(|runtime| runtime.event(Event::Composing(String::new())));
        }
        WM_CLIPBOARDUPDATE => with(|runtime| runtime.host.clipboard.read()),
        WM_CLOSE => {
            with(Runtime::end);
            unsafe { DestroyWindow(window) }.ok();
        }
        // The person logs off, unless that was called off. There may be no time
        // for anything after this.
        WM_ENDSESSION if wparam.0 != 0 => with(Runtime::end),
        WM_DESTROY => {
            drop::forbid(window);
            unsafe { PostQuitMessage(0) };
        }
        _ if message == tray::new_taskbar() => with(Runtime::greet_taskbar),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
