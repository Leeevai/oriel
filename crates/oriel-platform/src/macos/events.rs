//! What the system says happened, in the words of the interface.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use oriel_ui::{Button, Event, Key, Modifiers};

pub(crate) fn pressed(event: &NSEvent, button: Button) -> Event {
    Event::Pressed {
        button,
        clicks: event.clickCount().clamp(1, 3) as u8,
        held: modifiers(event),
    }
}

fn modifiers(event: &NSEvent) -> Modifiers {
    let flags = event.modifierFlags();
    Modifiers {
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

pub(crate) fn scrolled(event: &NSEvent) -> Event {
    Event::Scrolled {
        dx: event.scrollingDeltaX() as f32,
        dy: event.scrollingDeltaY() as f32,
        exact: event.hasPreciseScrollingDeltas(),
    }
}

/// A key press as something to type, or as a key that does something.
pub(crate) fn key(event: &NSEvent) -> Option<Event> {
    let held = modifiers(event);
    let special = match event.keyCode() {
        36 | 76 => Some(Key::Enter),
        48 => Some(Key::Tab),
        51 => Some(Key::Backspace),
        53 => Some(Key::Escape),
        117 => Some(Key::Delete),
        123 => Some(Key::Left),
        124 => Some(Key::Right),
        125 => Some(Key::Down),
        126 => Some(Key::Up),
        115 => Some(Key::Home),
        119 => Some(Key::End),
        116 => Some(Key::PageUp),
        121 => Some(Key::PageDown),
        // These need Shift on some keyboards, but not for shortcuts.
        code if held.command => digit(code).map(Key::Character),
        code => function(code).map(Key::Function),
    };
    if let Some(key) = special {
        return Some(Event::Key { key, held });
    }
    let typed = event
        .characters()
        .map(|text| text.to_string())
        .unwrap_or_default();
    if held.command || held.control {
        let plain = event
            .charactersIgnoringModifiers()
            .map(|text| text.to_string());
        let character = plain.unwrap_or_default().chars().next()?;
        return Some(Event::Key {
            key: Key::Character(character.to_ascii_lowercase()),
            held,
        });
    }
    // Some keys type characters that are not meant to be seen.
    let shown = typed
        .chars()
        .all(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c));
    (!typed.is_empty() && shown).then_some(Event::Typed(typed))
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
