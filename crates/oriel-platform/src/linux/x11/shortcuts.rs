//! Shortcuts that work in every application.

use super::{super::keyboard::Keys, link::Link};
use crate::Request;
use oriel_core::keys::{Chord, function_key};
use oriel_ui::Key;
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, KeyPressEvent, ModMask};

/// Keys that change nothing about a shortcut: Caps Lock and Num Lock.
const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, 1 << 1 | 1 << 4];
/// Shift, Control, Alt and Super.
const HELD: u16 = 1 | 1 << 2 | 1 << 3 | 1 << 6;

#[derive(Default)]
pub(crate) struct Shortcuts {
    wanted: Vec<(Request, Chord)>,
    /// The code of the key and what is held with it.
    taken: Vec<(u8, u16, Request)>,
    /// The key that is down now. It presses again and again while it is held.
    down: Option<u8>,
}

impl Shortcuts {
    /// Takes other shortcuts instead of the ones before. The answer is those that
    /// belong to somebody else already.
    pub fn set(&mut self, link: &Link, keys: &Keys, wanted: &[(Request, Chord)]) -> Vec<Chord> {
        self.wanted = wanted.to_vec();
        self.renew(link, keys)
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Finds the keys again, which may be at other places on another keyboard.
    pub fn renew(&mut self, link: &Link, keys: &Keys) -> Vec<Chord> {
        let lets_go = |code: u8, held: u16| {
            for lock in LOCKS {
                let held = ModMask::from(held | lock);
                link.conn.ungrab_key(code, link.root, held).ok();
            }
        };
        for (code, held, _) in self.taken.drain(..) {
            lets_go(code, held);
        }
        let mut failed = Vec::new();
        for (request, chord) in &self.wanted {
            let code = key(chord).and_then(|key| keys.code_of(key));
            let code = code.and_then(|code| u8::try_from(code).ok());
            let held = bits(chord);
            let grabs = |code: u8| {
                let mode = GrabMode::ASYNC;
                let grab = |lock: &u16| {
                    let held = ModMask::from(held | lock);
                    let grab = link.conn.grab_key(false, link.root, held, code, mode, mode);
                    grab.is_ok_and(|cookie| cookie.check().is_ok())
                };
                LOCKS.iter().all(grab)
            };
            match code {
                Some(code) if grabs(code) => self.taken.push((code, held, request.clone())),
                _ => {
                    // Others may have it only together with one of the locks.
                    if let Some(code) = code {
                        lets_go(code, held);
                    }
                    failed.push(chord.clone());
                }
            }
        }
        failed
    }

    /// What a key asks for that was pressed anywhere.
    pub fn pressed(&mut self, event: &KeyPressEvent) -> Option<Request> {
        if self.down.replace(event.detail) == Some(event.detail) {
            return None;
        }
        let held = u16::from(event.state) & HELD;
        let taken = self.taken.iter();
        let found = taken
            .into_iter()
            .find(|(code, with, _)| (*code, *with) == (event.detail, held));
        found.map(|(.., request)| request.clone())
    }

    pub fn released(&mut self) {
        self.down = None;
    }
}

/// What is held, as X11 numbers it.
fn bits(chord: &Chord) -> u16 {
    let held = [
        (chord.shift, 1),
        (chord.control, 1 << 2),
        (chord.alt, 1 << 3),
        (chord.command, 1 << 6),
    ];
    held.iter().filter_map(|(on, bit)| on.then_some(*bit)).sum()
}

/// The key of a shortcut.
fn key(chord: &Chord) -> Option<Key> {
    if let Some(number) = function_key(&chord.key) {
        return Some(Key::Function(number));
    }
    Some(match chord.key.as_str() {
        "Space" => Key::Character(' '),
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Escape" => Key::Escape,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        other => {
            let mut letters = other.chars().flat_map(char::to_lowercase);
            Key::Character(letters.next().filter(|_| letters.next().is_none())?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_keys_with_something_held() {
        let chord = |text| Chord::parse(text).unwrap();
        let space = chord("CmdOrCtrl+Shift+Space");
        assert_eq!(key(&space), Some(Key::Character(' ')));
        assert_eq!(bits(&space), 1 | 1 << 2);
        assert_eq!(key(&chord("Super+Alt+V")), Some(Key::Character('v')));
        assert_eq!(bits(&chord("Super+Alt+V")), 1 << 3 | 1 << 6);
        assert_eq!(key(&chord("F13")), Some(Key::Function(13)));
        assert_eq!(key(&chord("Alt+-")), Some(Key::Character('-')));
        assert_eq!(key(&chord("Ctrl+É")), Some(Key::Character('é')));
        assert_eq!(key(&chord("Ctrl+PageDown")), Some(Key::PageDown));
    }
}
