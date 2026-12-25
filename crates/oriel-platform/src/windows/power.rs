//! Following the computer: sleep, the screens, the lock, the charger, and what fills a
//! screen.

use super::window;
use crate::{Message, SystemEvent, runtime::Runtime, runtime::with};
use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    System::{
        Power::{
            HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
            UnregisterPowerSettingNotification,
        },
        RemoteDesktop::{
            NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
            WTSUnRegisterSessionNotification,
        },
        SystemServices::GUID_SESSION_DISPLAY_STATUS,
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Shell::{ABM_NEW, ABM_REMOVE, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::{
            DEVICE_NOTIFY_WINDOW_HANDLE, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GWL_STYLE, GetAncestor,
            GetClassNameW, GetClientRect, GetWindowLongPtrW, IsZoomed, PBT_APMPOWERSTATUSCHANGE,
            PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, WINEVENT_OUTOFCONTEXT,
            WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT,
            WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
            WindowFromPoint,
        },
    },
};

/// Windows of the system that cover a screen, but are not an application: the
/// desktop, the Start menu, and what shows all windows.
const OWN: [&str; 5] = [
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
];

/// What the system is asked to tell the window. Dropping it stops that.
pub(crate) struct Observer {
    window: HWND,
    screens: Option<HPOWERNOTIFY>,
    front: HWINEVENTHOOK,
    rest: Rest,
    /// Whether an application has the whole screen that the panel is on.
    full: bool,
}

/// Why nobody can see the panel.
#[derive(Clone, Copy, Default)]
struct Rest {
    asleep: bool,
    dark: bool,
    locked: bool,
    away: bool,
}

impl Rest {
    fn any(self) -> bool {
        self.asleep || self.dark || self.locked || self.away
    }
}

impl Observer {
    pub fn start(window: HWND) -> Self {
        let front = EVENT_SYSTEM_FOREGROUND;
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let observer = unsafe {
            WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION).ok();
            Self {
                window,
                screens: RegisterPowerSettingNotification(
                    HANDLE(window.0),
                    &GUID_SESSION_DISPLAY_STATUS,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
                .ok(),
                front: SetWinEventHook(front, front, None, Some(came_to_front), 0, 0, flags),
                rest: Rest::default(),
                full: false,
            }
        };
        observer.watch_taskbar();
        observer
    }

    /// The taskbar knows best when an application takes a whole screen or gives it
    /// back. It tells those that want to be bars like itself, which this window
    /// only says. A new taskbar has to be told again.
    pub fn watch_taskbar(&self) {
        self.tell_taskbar(ABM_NEW);
    }

    fn tell_taskbar(&self, what: u32) {
        let mut bar = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.window,
            uCallbackMessage: window::TASKBAR,
            ..Default::default()
        };
        unsafe { SHAppBarMessage(what, &mut bar) };
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.tell_taskbar(ABM_REMOVE);
        unsafe {
            UnhookWinEvent(self.front).ok().ok();
            if let Some(screens) = self.screens {
                UnregisterPowerSettingNotification(screens).ok();
            }
            WTSUnRegisterSessionNotification(self.window).ok();
        }
    }
}

/// Another window is in front now.
unsafe extern "system" fn came_to_front(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    with(Runtime::screen_taken);
}

/// Whether the screens are off, from a message about power.
pub(crate) fn is_dark(event: u32, lparam: LPARAM) -> Option<bool> {
    if event != PBT_POWERSETTINGCHANGE {
        return None;
    }
    let setting = unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() }?;
    // One is on, and two is on with less light.
    (setting.PowerSetting == GUID_SESSION_DISPLAY_STATUS).then(|| setting.Data[0] == 0)
}

impl Runtime {
    /// The computer goes to sleep, wakes up, or turns its screens on or off, or the charger
    /// comes or goes.
    pub(crate) fn power_changed(&mut self, event: u32, dark: Option<bool>) {
        if event == PBT_APMPOWERSTATUSCHANGE {
            self.message(Message::System(SystemEvent::Power));
        }
        self.rest(|rest| match (event, dark) {
            (PBT_APMSUSPEND, _) => rest.asleep = true,
            (PBT_APMRESUMEAUTOMATIC, _) => rest.asleep = false,
            (_, Some(dark)) => rest.dark = dark,
            _ => {}
        });
    }

    /// The person locks the computer, comes back, or somebody else uses it.
    pub(crate) fn session_changed(&mut self, event: u32) {
        self.rest(|rest| match event {
            WTS_SESSION_LOCK => rest.locked = true,
            WTS_SESSION_UNLOCK => rest.locked = false,
            WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => rest.away = true,
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => rest.away = false,
            _ => {}
        });
    }

    fn rest(&mut self, change: impl FnOnce(&mut Rest)) {
        let rest = &mut self.host.observer.rest;
        let before = rest.any();
        change(rest);
        let now = rest.any();
        if now != before {
            let event = if now {
                SystemEvent::Resting
            } else {
                SystemEvent::Active
            };
            self.message(Message::System(event));
        }
    }

    /// An application may have taken the whole screen that the panel is on, or
    /// given it back.
    pub(crate) fn screen_taken(&mut self) {
        let display = self.host.placed.map_or(0, |(display, _)| display);
        let Some(full) = self.host.places.get(display).and_then(|on| is_full(*on)) else {
            return;
        };
        if std::mem::replace(&mut self.host.observer.full, full) != full {
            self.message(Message::System(SystemEvent::FullScreen(full)));
        }
    }
}

/// Whether an application has the whole of a screen. If the panel is in the way,
/// nobody knows.
fn is_full(screen: RECT) -> Option<bool> {
    let middle = POINT {
        x: screen.left.midpoint(screen.right),
        y: screen.top.midpoint(screen.bottom),
    };
    let window = unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) };
    if window.is_invalid() {
        return Some(false);
    }
    let mut name = [0; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    let name = String::from_utf16_lossy(&name[..length as usize]);
    if name == window::CLASS {
        return None;
    }
    let all = content(window).is_some_and(|content| covers(content, screen));
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
    // Where the taskbar hides itself, other windows can be as large as the screen.
    let titled = unsafe { IsZoomed(window) }.as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0;
    Some(all && !titled && !OWN.contains(&name.as_str()))
}

/// Where a window has its content. An application that gives the screen back may
/// have its title first and its size a moment later, and the taskbar does not wait
/// for that.
fn content(window: HWND) -> Option<RECT> {
    let (mut size, mut corner) = (RECT::default(), POINT::default());
    unsafe {
        GetClientRect(window, &mut size).ok()?;
        ClientToScreen(window, &mut corner).ok().ok()?;
    }
    Some(RECT {
        left: corner.x,
        top: corner.y,
        right: corner.x + size.right,
        bottom: corner.y + size.bottom,
    })
}

/// Whether one area is all over another.
fn covers(area: RECT, screen: RECT) -> bool {
    area.left <= screen.left
        && area.top <= screen.top
        && area.right >= screen.right
        && area.bottom >= screen.bottom
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_POPUP,
        },
        core::w,
    };

    fn area(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_full_screen_has_nothing_else_on_it() {
        let screen = area(0, 0, 1920, 1080);
        assert!(covers(screen, screen));
        assert!(covers(area(-8, -8, 1928, 1088), screen));
        assert!(!covers(area(-8, -8, 1928, 1048), screen), "the taskbar");
        assert!(!covers(area(1920, 0, 3840, 1080), screen), "the other one");
    }

    #[test]
    fn a_title_leaves_no_window_the_whole_screen() {
        let screen = area(0, 0, 640, 480);
        for (style, whole) in [(WS_POPUP, true), (WS_OVERLAPPEDWINDOW, false)] {
            let kind = w!("Static");
            let plain = WINDOW_EX_STYLE::default();
            let window = unsafe {
                CreateWindowExW(
                    plain, kind, None, style, 0, 0, 660, 540, None, None, None, None,
                )
            };
            let window = window.unwrap();
            let content = content(window).unwrap();
            unsafe { DestroyWindow(window) }.unwrap();
            assert_eq!(covers(content, screen), whole, "{content:?}");
        }
    }

    #[test]
    fn it_rests_as_long_as_there_is_any_reason() {
        let mut rest = Rest::default();
        assert!(!rest.any());
        rest.locked = true;
        rest.dark = true;
        rest.dark = false;
        assert!(rest.any(), "it is still locked");
    }
}
