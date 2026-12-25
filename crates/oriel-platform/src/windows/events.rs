//! What the system says happened, in the words of the interface.

use oriel_ui::{Button, Event, Key, Modifiers};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::{
            GetRawInputData, HRAWINPUT,
            Ime::{
                GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING, ImmGetCompositionStringW,
                ImmGetContext, ImmReleaseContext,
            },
            KeyboardAndMouse::{
                GetDoubleClickTime, GetKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW, VIRTUAL_KEY,
                VK_APPS, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F24,
                VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_NUMPAD9, VK_PRIOR,
                VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
            },
            RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEMOUSE,
        },
        WindowsAndMessaging::{
            GetSystemMetrics, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN,
            RI_MOUSE_RIGHT_BUTTON_DOWN, SM_CXDOUBLECLK, SM_CYDOUBLECLK, SPI_GETWHEELSCROLLCHARS,
            SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
};

/// How much a wheel turns from one notch to the next.
const NOTCH: i16 = 120;
/// How high a line is that a wheel scrolls by, in logical units.
const LINE: f32 = 20.0;
/// Some people have a wheel scroll by whole pages. This many lines are enough here.
const PAGE: u32 = 10;

/// What is held down along with what the current message is about.
pub(crate) fn held() -> Modifiers {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    Modifiers {
        shift: down(VK_SHIFT),
        control: down(VK_CONTROL),
        alt: down(VK_MENU),
        command: down(VK_LWIN) || down(VK_RWIN),
    }
}

/// Whether a button of a mouse was pressed, in what the system says about all input.
pub(crate) fn is_press(input: HRAWINPUT) -> bool {
    let mut said = RAWINPUT::default();
    let (to, mut size) = (Some((&raw mut said).cast()), size_of::<RAWINPUT>() as u32);
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let read = unsafe { GetRawInputData(input, RID_INPUT, to, &mut size, header) };
    // It is as much as it can be if it failed.
    if read == u32::MAX || said.header.dwType != RIM_TYPEMOUSE.0 {
        return false;
    }
    let buttons = unsafe { said.data.mouse.Anonymous.Anonymous.usButtonFlags };
    let presses =
        RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN;
    u32::from(buttons) & presses != 0
}

/// A wheel turned, or fingers moved on a trackpad: up and down, or `across`.
pub(crate) fn scrolled(turned: i16, across: bool) -> Event {
    let what = if across {
        SPI_GETWHEELSCROLLCHARS
    } else {
        SPI_GETWHEELSCROLLLINES
    };
    let mut lines = 3_u32;
    let (to, quiet) = (&raw mut lines, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    unsafe { SystemParametersInfoW(what, 0, Some(to.cast()), quiet) }.ok();
    scrolled_by(turned, across, lines)
}

/// The same, where a notch is worth this many lines.
fn scrolled_by(turned: i16, across: bool, lines: u32) -> Event {
    let by = f32::from(turned) / f32::from(NOTCH) * lines.min(PAGE) as f32 * LINE;
    // Turning to the right moves the content to the left.
    let (dx, dy) = if across { (-by, 0.0) } else { (0.0, by) };
    Event::Scrolled {
        dx,
        dy,
        // Trackpads do not know notches, and neither do some wheels.
        exact: turned % NOTCH != 0,
    }
}

/// The key that is pressed, if it does something other than typing. What keys type
/// comes in messages of its own. While `recording`, that does not matter.
pub(crate) fn key(code: u16, held: Modifiers, recording: bool) -> Option<Key> {
    // The system says that Ctrl and Alt are held for AltGr, which is for typing.
    let shortcut = held.command || held.control != held.alt;
    special(code).or_else(|| {
        let plain = (recording || shortcut).then(|| plain(code));
        plain.flatten().map(Key::Character)
    })
}

/// Keys that do something other than typing.
fn special(code: u16) -> Option<Key> {
    Some(match VIRTUAL_KEY(code) {
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_APPS => Key::Menu,
        _ if (VK_F1.0..=VK_F24.0).contains(&code) => Key::Function((code - VK_F1.0) as u8 + 1),
        _ => return None,
    })
}

/// What a key types while nothing else is held, in lower case.
fn plain(code: u16) -> Option<char> {
    // Digits need Shift on some keyboards, but not for shortcuts.
    let digit = match code {
        0x30..=0x39 => Some(code - 0x30),
        _ if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&code) => Some(code - VK_NUMPAD0.0),
        _ => None,
    };
    if let Some(digit) = digit {
        return char::from_digit(digit.into(), 10);
    }
    let typed = unsafe { MapVirtualKeyW(code.into(), MAPVK_VK_TO_CHAR) };
    // The highest bit says that it changes what the next key types.
    let typed = char::from_u32(typed & 0x7FFF_FFFF).filter(|typed| *typed != '\0')?;
    typed.to_lowercase().next()
}

/// What is typed, which comes in halves for some characters.
#[derive(Default)]
pub(crate) struct Typing {
    half: Option<u16>,
}

impl Typing {
    /// Takes the next part, and gives back text once there is any to see.
    pub fn add(&mut self, unit: u16) -> Option<String> {
        if (0xD800..0xDC00).contains(&unit) {
            self.half = Some(unit);
            return None;
        }
        let units: Vec<u16> = self.half.take().into_iter().chain([unit]).collect();
        let text = String::from_utf16(&units).ok()?;
        (!text.contains(char::is_control)).then_some(text)
    }
}

/// What an input method makes of the keys that were pressed, by the kinds of text
/// that it has for us.
pub(crate) fn composed(window: HWND, kinds: u32) -> Vec<Event> {
    let context = unsafe { ImmGetContext(window) };
    let read = |kind: IME_COMPOSITION_STRING| {
        if kinds & kind.0 == 0 {
            return None;
        }
        let size = unsafe { ImmGetCompositionStringW(context, kind, None, 0) };
        let mut units = vec![0_u16; usize::try_from(size).ok()? / 2];
        let to = Some(units.as_mut_ptr().cast());
        unsafe { ImmGetCompositionStringW(context, kind, to, size as u32) };
        Some(String::from_utf16_lossy(&units))
    };
    let done = read(GCS_RESULTSTR).filter(|text| !text.is_empty());
    let going_on = read(GCS_COMPSTR);
    unsafe { ImmReleaseContext(window, context) }.ok().ok();
    let done = done.map(Event::Typed);
    let ended = kinds == 0;
    let going_on = going_on.or(ended.then(String::new)).map(Event::Composing);
    done.into_iter().chain(going_on).collect()
}

/// What has to be known about the mouse from one message to the next.
#[derive(Default)]
pub(crate) struct Mouse {
    /// Whether the pointer is over the window. The system tells when it leaves.
    pub inside: bool,
    /// The buttons that were pressed in the window and are still held.
    pub held: Vec<Button>,
    /// The keys that were held when that was told last.
    pub keys: Modifiers,
    /// The last press: the button, the place, and the time in milliseconds.
    last: Option<(Button, POINT, u32)>,
    clicks: u8,
}

impl Mouse {
    /// A button is pressed. Says how often in a row.
    pub fn press(&mut self, button: Button, at: POINT, time: u32) -> u8 {
        self.held.retain(|held| *held != button);
        self.held.push(button);
        let (width, height, fast) = unsafe {
            (
                GetSystemMetrics(SM_CXDOUBLECLK),
                GetSystemMetrics(SM_CYDOUBLECLK),
                GetDoubleClickTime(),
            )
        };
        let again = self.last.is_some_and(|(last, place, then)| {
            last == button
                && time.wrapping_sub(then) <= fast
                && (at.x - place.x).abs() <= width / 2
                && (at.y - place.y).abs() <= height / 2
        });
        self.clicks = if again { (self.clicks + 1).min(3) } else { 1 };
        self.last = Some((button, at, time));
        self.clicks
    }

    /// A button is released. Says whether it was pressed in the window.
    pub fn release(&mut self, button: Button) -> bool {
        let before = self.held.len();
        self.held.retain(|held| *held != button);
        self.held.len() < before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_scrolls_by_lines_and_a_trackpad_by_exact_distances() {
        let scroll = |dx, dy, exact| Event::Scrolled { dx, dy, exact };
        assert_eq!(scrolled_by(120, false, 3), scroll(0.0, 60.0, false));
        assert_eq!(scrolled_by(-240, false, 3), scroll(0.0, -120.0, false));
        assert_eq!(scrolled_by(12, false, 3), scroll(0.0, 6.0, true));
        assert_eq!(scrolled_by(-6, true, 3), scroll(3.0, 0.0, true));
        let page = scrolled_by(120, false, u32::MAX);
        assert_eq!(page, scroll(0.0, 200.0, false), "it is not endless");
    }

    #[test]
    fn keys_that_type_are_left_to_what_they_type() {
        let nothing = Modifiers::default();
        let control = Modifiers {
            control: true,
            ..nothing
        };
        let both = Modifiers {
            alt: true,
            ..control
        };
        assert_eq!(key(VK_RETURN.0, nothing, false), Some(Key::Enter));
        assert_eq!(key(VK_F1.0 + 11, nothing, false), Some(Key::Function(12)));
        assert_eq!(key(VK_APPS.0, nothing, false), Some(Key::Menu));
        assert_eq!(key(0x56, nothing, false), None);
        assert_eq!(key(0x56, control, false), Some(Key::Character('v')));
        assert_eq!(key(0x56, both, false), None, "it may be AltGr");
        assert_eq!(key(0x56, both, true), Some(Key::Character('v')));
        assert_eq!(key(0x31, control, false), Some(Key::Character('1')));
        assert_eq!(key(VK_NUMPAD9.0, nothing, true), Some(Key::Character('9')));
        assert_eq!(key(VK_SHIFT.0, nothing, true), None, "it is only held");
    }

    #[test]
    fn halves_of_characters_are_put_together() {
        let mut typing = Typing::default();
        let mut text = String::new();
        for unit in "añ你🎵!".encode_utf16() {
            text.extend(typing.add(unit));
        }
        assert_eq!(text, "añ你🎵!");
        for unit in [0x08, 0x0D, 0x1B, 0x7F, 0xDC00] {
            assert_eq!(typing.add(unit), None, "{unit:x} cannot be seen");
        }
    }

    #[test]
    fn presses_in_a_row_are_counted() {
        let mut mouse = Mouse::default();
        let (one, other) = (Button::Primary, Button::Secondary);
        let near = POINT { x: 10, y: 10 };
        let far = POINT { x: 300, y: 10 };
        assert_eq!(mouse.press(one, near, 1000), 1);
        assert_eq!(mouse.press(one, near, 1001), 2);
        assert_eq!(mouse.press(one, near, 1002), 3);
        assert_eq!(mouse.press(one, near, 1003), 3, "more do not count");
        assert_eq!(mouse.press(one, far, 1004), 1);
        assert_eq!(mouse.press(other, far, 1005), 1);
        assert_eq!(mouse.press(other, far, 60_000), 1, "it took too long");
    }

    #[test]
    fn the_time_of_a_press_may_start_over() {
        let mut mouse = Mouse::default();
        let at = POINT { x: 0, y: 0 };
        mouse.press(Button::Primary, at, u32::MAX);
        assert_eq!(mouse.press(Button::Primary, at, 1), 2);
    }

    #[test]
    fn only_what_was_pressed_can_be_released() {
        let mut mouse = Mouse::default();
        assert!(!mouse.release(Button::Primary));
        mouse.press(Button::Primary, POINT::default(), 0);
        assert!(!mouse.release(Button::Secondary));
        assert!(mouse.release(Button::Primary));
        assert!(!mouse.release(Button::Primary));
    }
}
