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
        _ => None,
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
    // Keys like F1 type characters that are not meant to be seen.
    let shown = typed
        .chars()
        .all(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c));
    (!typed.is_empty() && shown).then_some(Event::Typed(typed))
}
