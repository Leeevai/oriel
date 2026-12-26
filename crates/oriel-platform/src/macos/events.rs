//! What the system says happened, in the words of the interface.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use oriel_ui::{Button, Event, Key, Modifiers};

/// How far things scroll when a wheel turns by one line, in points.
const LINE: f32 = 40.0;

pub(crate) fn pressed(event: &NSEvent, button: Button) -> Event {
    Event::Pressed {
        button,
        clicks: event.clickCount().clamp(1, 3) as u8,
        held: modifiers(event),
    }
}

pub(crate) fn modifiers(event: &NSEvent) -> Modifiers {
    let flags = event.modifierFlags();
    Modifiers {
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

pub(crate) fn scrolled(event: &NSEvent) -> Event {
    let exact = event.hasPreciseScrollingDeltas();
    let way = [event.scrollingDeltaX(), event.scrollingDeltaY()].map(|way| way as f32);
    // Fingers move by points, but a wheel turns by lines. When it turns slowly, the
    // system says a tenth of one, which nobody would see.
    let [dx, dy] = way.map(|way| {
        if exact || way == 0.0 {
            way
        } else {
            way.signum() * way.abs().max(1.0) * LINE
        }
    });
    Event::Scrolled { dx, dy, exact }
}

/// A key press as something to type, or as a key that does something.
pub(crate) fn key(event: &NSEvent) -> Option<Event> {
    let (code, held) = (event.keyCode(), modifiers(event));
    // Digits need Shift on some keyboards, but not for shortcuts.
    let digit = || digit(code).filter(|_| held.command).map(Key::Character);
    if let Some(key) = special(code).or_else(digit) {
        return Some(Event::Key { key, held });
    }
    if held.command || held.control {
        // In Greek or Russian, keys have Latin letters for this, which ⌘ brings out.
        let latin = event.charactersByApplyingModifiers(NSEventModifierFlags::Command);
        let plain = event.charactersIgnoringModifiers()?.to_string();
        let letter = letter(latin.map(|latin| latin.to_string()).as_deref(), &plain)?;
        let key = Key::Character(letter);
        return Some(Event::Key { key, held });
    }
    // Some keys type characters that are not meant to be seen.
    let typed = event.characters()?.to_string();
    let shown = typed
        .chars()
        .all(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c));
    (!typed.is_empty() && shown).then_some(Event::Typed(typed))
}

/// The letter of a key that is pressed together with ⌘ or ⌃. `latin` is what it is with ⌘,
/// and `plain` what it types.
fn letter(latin: Option<&str>, plain: &str) -> Option<char> {
    let latin = latin.and_then(|latin| latin.chars().next());
    let latin = latin.filter(char::is_ascii_graphic);
    let letter = latin.or_else(|| plain.chars().next())?;
    Some(letter.to_ascii_lowercase())
}

/// A key press while keys are recorded: the key itself, whatever it would type.
pub(crate) fn recorded(event: &NSEvent) -> Option<Event> {
    let (code, held) = (event.keyCode(), modifiers(event));
    let letter = || {
        let plain = event.charactersByApplyingModifiers(NSEventModifierFlags::empty())?;
        let letter = plain.to_string().chars().next()?;
        let known = letter.is_alphanumeric() || letter == ' ';
        // Keys that type a sign may have a digit on them.
        let letter = digit(code).filter(|_| !known).unwrap_or(letter);
        Some(Key::Character(letter.to_lowercase().next()?))
    };
    let key = special(code).or_else(letter)?;
    Some(Event::Key { key, held })
}

/// Keys that do something other than typing.
fn special(code: u16) -> Option<Key> {
    Some(match code {
        36 | 76 => Key::Enter,
        48 => Key::Tab,
        51 => Key::Backspace,
        53 => Key::Escape,
        117 => Key::Delete,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        115 => Key::Home,
        119 => Key::End,
        116 => Key::PageUp,
        121 => Key::PageDown,
        110 => Key::Menu,
        code => Key::Function(function(code)?),
    })
}

/// The digit on a key of the row above the letters.
fn digit(code: u16) -> Option<char> {
    const CODES: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    let digit = CODES.iter().position(|other| *other == code)?;
    char::from_digit(digit as u32, 10)
}

/// The number of a key such as F1.
fn function(code: u16) -> Option<u8> {
    const CODES: [u16; 20] = [
        122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
    ];
    let index = CODES.iter().position(|other| *other == code)?;
    Some(index as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_graphics::{CGEvent, CGScrollEventUnit};

    #[test]
    fn wheels_turn_by_lines_and_fingers_move_by_points() {
        let turned = |unit, by| {
            let event = CGEvent::new_scroll_wheel_event2(None, unit, 1, by, 0, 0).unwrap();
            scrolled(&NSEvent::eventWithCGEvent(&event).unwrap())
        };
        let down = |dy, exact| Event::Scrolled { dx: 0.0, dy, exact };
        assert_eq!(
            turned(CGScrollEventUnit::Line, -3),
            down(-3.0 * LINE, false)
        );
        assert_eq!(turned(CGScrollEventUnit::Pixel, 7), down(7.0, true));
    }

    #[test]
    fn shortcuts_have_latin_letters_on_every_keyboard() {
        assert_eq!(letter(Some("v"), "м"), Some('v'), "on a Russian one");
        assert_eq!(letter(Some("v"), "V"), Some('v'), "with Shift");
        assert_eq!(letter(Some("я"), "я"), Some('я'));
        assert_eq!(letter(Some("\u{16}"), "v"), Some('v'));
        assert_eq!(letter(None, "Q"), Some('q'));
        assert_eq!(letter(Some(""), ""), None);
    }

    #[test]
    fn digits_and_function_keys_have_their_codes() {
        assert_eq!(digit(18), Some('1'));
        assert_eq!(digit(23), Some('5'));
        assert_eq!(digit(29), Some('0'));
        assert_eq!(digit(0), None);
        assert_eq!(function(122), Some(1));
        assert_eq!(function(111), Some(12));
        assert_eq!(function(90), Some(20));
        assert_eq!(function(53), None);
    }
}
