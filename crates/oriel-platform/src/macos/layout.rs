//! Where the letters are on the keyboard that is used now.
//!
//! The system registers shortcuts by the place of a key. People mean the letter that
//! is printed on it, which is somewhere else on a French or a German keyboard.

use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use std::{ffi::c_void, ptr::NonNull};

/// What the keys type on an American keyboard, in the order of their codes.
const PLACES: &str = "ASDFHGZXCV\0BQWERYT123465=97-80]OU[IP\nLJ'K;\\,/NM.\t `";

/// The name of the key at the place where `letter` is on the current keyboard.
pub(crate) fn place_of(letter: char) -> Option<char> {
    let layout = Layout::current()?;
    find(letter, |code| layout.types(code))
}

fn find(letter: char, types: impl Fn(u16) -> Option<char>) -> Option<char> {
    let same = |typed: char| typed.to_lowercase().eq(letter.to_lowercase());
    let places = PLACES.chars().enumerate();
    let mut keys = places.filter(|(_, place)| !place.is_control() && *place != ' ');
    let (_, place) = keys.find(|(code, _)| types(*code as u16).is_some_and(same))?;
    Some(place)
}

/// The keyboard layout that is chosen in the menu bar.
struct Layout(CFRetained<CFData>);

impl Layout {
    fn current() -> Option<Self> {
        // SAFETY: the function gives back something that has to be released, which
        // `from_raw` takes care of, or nothing.
        let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
        let source = unsafe { CFRetained::from_raw(NonNull::new(source)?) };
        // SAFETY: the property is data that belongs to the source. It is kept alive
        // on its own from here on.
        let data = unsafe {
            let data = TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData);
            CFRetained::retain(NonNull::new(data.cast_mut())?)
        };
        Some(Self(data))
    }

    /// The character that a key types when nothing is held.
    fn types(&self, code: u16) -> Option<char> {
        const DISPLAY: u16 = 3;
        const NO_DEAD_KEYS: u32 = 1;
        let (mut dead, mut length, mut typed) = (0_u32, 0_usize, [0_u16; 4]);
        // SAFETY: the layout lives as long as `self`, and the lengths are right.
        let status = unsafe {
            UCKeyTranslate(
                self.0.byte_ptr().cast(),
                code,
                DISPLAY,
                0,
                u32::from(LMGetKbdType()),
                NO_DEAD_KEYS,
                &mut dead,
                typed.len(),
                &mut length,
                typed.as_mut_ptr(),
            )
        };
        let typed = typed.get(..length).filter(|_| status == 0)?;
        char::decode_utf16(typed.iter().copied()).next()?.ok()
    }
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        most: usize,
        length: *mut usize,
        typed: *mut u16,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_the_right_codes() {
        let code = |place: char| PLACES.chars().position(|other| other == place);
        for (place, expected) in [
            ('A', 0),
            ('V', 9),
            ('B', 11),
            ('T', 17),
            ('0', 29),
            ('P', 35),
            ('L', 37),
            ('.', 47),
            (' ', 49),
            ('`', 50),
        ] {
            assert_eq!(code(place), Some(expected), "{place}");
        }
    }

    #[test]
    fn letters_are_found_where_the_keyboard_has_them() {
        // On a French keyboard, A and Q have changed places.
        let french = |code: u16| match PLACES.chars().nth(code.into()) {
            Some('Q') => Some('a'),
            Some('A') => Some('q'),
            Some('2') => Some('é'),
            Some(place) if place.is_ascii_digit() => None,
            place => place.map(|place| place.to_ascii_lowercase()),
        };
        assert_eq!(find('A', french), Some('Q'));
        assert_eq!(find('q', french), Some('A'));
        assert_eq!(find('É', french), Some('2'));
        assert_eq!(find('1', french), None, "it needs Shift there");
        assert_eq!(find(' ', french), None);
    }
}
