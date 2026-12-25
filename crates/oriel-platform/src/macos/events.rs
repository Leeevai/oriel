//! What the system says happened, in the words of the interface.

use objc2_app_kit::NSEvent;
use oriel_ui::{Button, Event, Modifiers};

pub(crate) fn pressed(event: &NSEvent, button: Button) -> Event {
    Event::Pressed {
        button,
        clicks: event.clickCount().clamp(1, 3) as u8,
        held: modifiers(event),
    }
}

fn modifiers(event: &NSEvent) -> Modifiers {
    let _ = event;
    Modifiers::default()
}

pub(crate) fn scrolled(event: &NSEvent) -> Event {
    Event::Scrolled {
        dx: event.scrollingDeltaX() as f32,
        dy: event.scrollingDeltaY() as f32,
        exact: event.hasPreciseScrollingDeltas(),
    }
}
