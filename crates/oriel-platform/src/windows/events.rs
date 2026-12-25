//! What the system says happened, in the words of the interface.

use oriel_ui::{Button, Event, Modifiers};
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{
            GetDoubleClickTime, GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
            VK_SHIFT,
        },
        WindowsAndMessaging::{
            GetSystemMetrics, SM_CXDOUBLECLK, SM_CYDOUBLECLK, SPI_GETWHEELSCROLLCHARS,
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

/// What has to be known about the mouse from one message to the next.
#[derive(Default)]
pub(crate) struct Mouse {
    /// Whether the pointer is over the window. The system tells when it leaves.
    pub inside: bool,
    /// The buttons that were pressed in the window and are still held.
    pub held: Vec<Button>,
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
