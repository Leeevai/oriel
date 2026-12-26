//! What happens to the window, in words that fit every system.

use crate::{Id, spoken::Wish};
use oriel_draw::Point;

/// Keys that are held down together with something else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    /// Alt, or Option on a Mac.
    pub alt: bool,
    /// Command on a Mac, the Windows or Super key elsewhere.
    pub command: bool,
}

impl Modifiers {
    /// Whether the key for shortcuts is held: Command on a Mac, Ctrl elsewhere.
    pub fn shortcut(self) -> bool {
        if cfg!(target_os = "macos") {
            self.command
        } else {
            self.control
        }
    }

    /// Whether the key for moving by words is held: Option on a Mac, Ctrl elsewhere.
    pub fn words(self) -> bool {
        if cfg!(target_os = "macos") {
            self.alt
        } else {
            self.control
        }
    }

    /// Whether arrows go as far as they can: with Command on a Mac.
    pub fn to_end(self) -> bool {
        cfg!(target_os = "macos") && self.command
    }
}

/// A key that does something other than typing, or a letter pressed with a modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// What the key would type, in lower case.
    Character(char),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// The key that does what the second button of the mouse does.
    Menu,
    /// F1 and the keys beside it.
    Function(u8),
}

/// A button of the mouse or trackpad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
}

/// What the keyboard is needed for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keyboard {
    /// Other applications keep it.
    #[default]
    Nothing,
    Typing,
    /// Keys are recorded. All of them come as an [`Event::Key`], also those that
    /// would type something.
    Recording,
}

/// The shape of the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Arrow,
    /// Over something that can be clicked.
    Hand,
    /// Over text that can be edited.
    Text,
}

/// Something that happened to the window. Positions are in logical units from
/// the top left corner of the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The pointer is at a new position.
    Moved(Point),
    /// The pointer left the window.
    Left,
    Pressed {
        button: Button,
        /// 2 for a double click, 3 for a triple click.
        clicks: u8,
        held: Modifiers,
    },
    Released(Button),
    Scrolled {
        dx: f32,
        dy: f32,
        /// Whether a trackpad moved it by exact distances, not a wheel by notches.
        exact: bool,
    },
    Key {
        key: Key,
        held: Modifiers,
    },
    /// These keys are held from now on, whatever else happens.
    Held(Modifiers),
    /// Text was typed.
    Typed(String),
    /// Text was pasted.
    Pasted(String),
    /// Text is being composed from several keys. Empty when that ends.
    Composing(String),
    /// Files are held above this position.
    FilesOver(Point),
    /// The files were taken away again.
    FilesLeft,
    /// Files were dropped here.
    FilesDropped(Vec<String>),
    /// A button was pressed somewhere else on the screen, outside the window.
    PressedOutside,
    /// A screen reader wants something from a widget.
    Wished(Id, Wish),
}

impl Event {
    /// Whether only a pointer that is in the window now can do this.
    pub(crate) fn is_from_pointer(&self) -> bool {
        matches!(
            self,
            Self::Moved(_)
                | Self::Pressed { .. }
                | Self::Released(_)
                | Self::Scrolled { .. }
                | Self::FilesDropped(_)
        )
    }
}
