//! The icon in the taskbar, and its menu.

use super::{registry, window};
use crate::{Message, menu, runtime::with};
use oriel_draw::Color;
use std::sync::OnceLock;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NIM_SETVERSION, NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
                NOTIFYICONDATAW_0, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, GetForegroundWindow, HICON,
                LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, RegisterWindowMessageW,
                SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenuEx,
            },
        },
    },
    core::{HSTRING, Owned, PCWSTR, w},
};

/// Which colours the person chose.
const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
/// The width of icons in the taskbar, in logical units.
const SIDE: f32 = 16.0;
/// The version of icons that the system knows by now.
const VERSION: u32 = 0x0003_0000;

pub(crate) struct Tray {
    window: HWND,
    look: Look,
    icon: Option<Owned<HICON>>,
}

/// What the icon has to fit to.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    /// Its width in pixels.
    side: i32,
    /// Whether the taskbar is light.
    light: bool,
}

impl Look {
    fn now(scale: f32) -> Self {
        Self {
            side: (SIDE * scale).round() as i32,
            light: registry::number(THEME, w!("SystemUsesLightTheme")) == Some(1),
        }
    }

    /// A small notch that can be seen on the taskbar.
    fn icon(self) -> Option<Owned<HICON>> {
        let color = if self.light {
            Color::BLACK
        } else {
            Color::WHITE
        };
        // It is drawn for a place that is a little wider.
        let icon = menu::icon(self.side as f32 / 18.0, color).to_png();
        let side = self.side;
        let made =
            unsafe { CreateIconFromResourceEx(&icon, true, VERSION, side, side, LR_DEFAULTCOLOR) };
        made.ok().map(|icon| unsafe { Owned::new(icon) })
    }
}

impl Tray {
    /// Shows the icon. What happens to it is told to the window.
    pub fn new(window: HWND, scale: f32) -> Self {
        let look = Look::now(scale);
        let tray = Self {
            window,
            look,
            icon: look.icon(),
        };
        tray.show();
        tray
    }

    /// Puts the icon on the taskbar. Before there is one, this does nothing.
    pub fn show(&self) {
        // While people log in, the taskbar can be too busy to answer in time.
        if !self.tell(NIM_ADD) {
            self.tell(NIM_ADD);
        }
        self.tell(NIM_SETVERSION);
    }

    /// Draws the icon again, if the taskbar looks different now.
    pub fn fit(&mut self, scale: f32) {
        let look = Look::now(scale);
        if look != self.look {
            self.look = look;
            // The system needs the old one until it has the new one.
            let _old = std::mem::replace(&mut self.icon, look.icon());
            self.tell(NIM_MODIFY);
        }
    }

    /// Tells the taskbar about the icon. Returns whether it took that.
    fn tell(&self, what: NOTIFY_ICON_MESSAGE) -> bool {
        let mut name = [0; 128];
        for (to, unit) in name.iter_mut().zip("Oriel".encode_utf16()) {
            *to = unit;
        }
        let about = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: window::TRAY,
            hIcon: self.icon.as_deref().copied().unwrap_or_default(),
            szTip: name,
            Anonymous: NOTIFYICONDATAW_0 {
                uVersion: NOTIFYICON_VERSION_4,
            },
            ..Default::default()
        };
        unsafe { Shell_NotifyIconW(what, &about) }.as_bool()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.tell(NIM_DELETE);
    }
}

/// The message for a new taskbar, which is there after the Explorer started again.
/// It has none of the icons.
pub(crate) fn new_taskbar() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

/// Shows the menu at a place on the screens, and passes on what was chosen. The
/// system does not come back before that, but calls the window meanwhile.
pub(crate) fn show_menu(window: HWND, at: POINT) {
    let chosen = unsafe { choose(window, at) }.unwrap_or_else(|error| {
        eprintln!("oriel: cannot show the menu: {}", error.message());
        None
    });
    if let Some(request) = chosen.and_then(menu::request) {
        with(move |runtime| runtime.message(Message::Asked(request)));
    }
}

/// The place in the menu that the person chose, if any.
unsafe fn choose(window: HWND, at: POINT) -> windows::core::Result<Option<usize>> {
    let shown = unsafe { Owned::new(CreatePopupMenu()?) };
    for (place, name) in menu::ITEMS.iter().enumerate() {
        // Zero stands for nothing.
        let (kind, number) = match name {
            Some(_) => (MF_STRING, place + 1),
            None => (MF_SEPARATOR, 0),
        };
        let name = HSTRING::from(name.unwrap_or_default());
        unsafe { AppendMenuW(*shown, kind, number, &name) }?;
    }
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
    let number = unsafe {
        let before = GetForegroundWindow();
        // Otherwise, a click elsewhere would not close it.
        let _ = SetForegroundWindow(window);
        let number = TrackPopupMenuEx(*shown, flags.0, at.x, at.y, window, None);
        let _ = SetForegroundWindow(before);
        number.0
    };
    Ok((number as usize).checked_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_an_icon_for_every_taskbar() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for light in [false, true] {
                let side = (SIDE * scale) as i32;
                assert!(Look { side, light }.icon().is_some(), "{side}");
            }
        }
    }

    #[test]
    fn the_message_of_a_new_taskbar_is_one_of_its_own() {
        // Those with a name are above all others.
        assert!(new_taskbar() >= 0xC000);
    }
}
