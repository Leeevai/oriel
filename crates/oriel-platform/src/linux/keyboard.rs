//! What the keys of a keyboard mean, which libxkbcommon knows on every desktop.

use oriel_ui::{Event, Key, Modifiers};
use std::{
    env,
    ffi::{CStr, CString, c_char, c_void},
    ptr,
};
use xkbcommon_dl::{
    XkbCommon, XkbCommonCompose, x11::xkbcommon_x11_option, xkb_compose_compile_flags,
    xkb_compose_state, xkb_compose_state_flags, xkb_compose_status, xkb_context, xkb_context_flags,
    xkb_keymap, xkb_keymap_compile_flags, xkb_keymap_format, xkb_state, xkb_state_component,
    xkbcommon_compose_option, xkbcommon_option,
};

/// Keys that change others: Shift, Control and so on.
const MODIFIERS: std::ops::RangeInclusive<u32> = 0xFFE1..=0xFFEE;
/// The keys of the number pad, some of which mean the same as others.
const PAD: std::ops::RangeInclusive<u32> = 0xFF80..=0xFFBD;

/// The keyboard as it is set up, and the keys that are held.
pub(crate) struct Keys {
    lib: &'static XkbCommon,
    context: *mut xkb_context,
    keymap: *mut xkb_keymap,
    state: *mut xkb_state,
    compose: Option<Compose>,
}

impl Keys {
    /// A keyboard without keys, if the library is there.
    pub fn new() -> Option<Self> {
        let lib = xkbcommon_option()?;
        let context = unsafe { (lib.xkb_context_new)(xkb_context_flags::XKB_CONTEXT_NO_FLAGS) };
        (!context.is_null()).then(|| Self {
            lib,
            context,
            keymap: ptr::null_mut(),
            state: ptr::null_mut(),
            compose: Compose::new(context),
        })
    }

    /// Reads how the keys are set up, from the text that Wayland sends.
    pub fn read(&mut self, text: &[u8]) {
        // It ends with a zero.
        let length = text
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(text.len());
        let keymap = unsafe {
            (self.lib.xkb_keymap_new_from_buffer)(
                self.context,
                text.as_ptr().cast(),
                length,
                xkb_keymap_format::XKB_KEYMAP_FORMAT_TEXT_V1,
                xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS,
            )
        };
        self.set(keymap, ptr::null_mut());
    }

    /// Asks an X server how the keys are set up. The answer is whether that worked, which
    /// takes a library of its own.
    ///
    /// # Safety
    ///
    /// `connection` has to be a connection of libxcb.
    pub unsafe fn ask(&mut self, connection: *mut c_void) -> bool {
        let Some(lib) = xkbcommon_x11_option() else {
            return false;
        };
        let (keymap, state) = unsafe {
            let device = (lib.xkb_x11_get_core_keyboard_device_id)(connection);
            let keymap = (lib.xkb_x11_keymap_new_from_device)(
                self.context,
                connection,
                device,
                xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS,
            );
            if keymap.is_null() {
                return false;
            }
            let state = (lib.xkb_x11_state_new_from_device)(keymap, connection, device);
            (keymap, state)
        };
        self.set(keymap, state);
        true
    }

    fn set(&mut self, keymap: *mut xkb_keymap, state: *mut xkb_state) {
        if keymap.is_null() {
            return;
        }
        let state = if state.is_null() {
            unsafe { (self.lib.xkb_state_new)(keymap) }
        } else {
            state
        };
        self.forget();
        (self.keymap, self.state) = (keymap, state);
    }

    fn forget(&mut self) {
        unsafe {
            if !self.state.is_null() {
                (self.lib.xkb_state_unref)(self.state);
            }
            if !self.keymap.is_null() {
                (self.lib.xkb_keymap_unref)(self.keymap);
            }
        }
        (self.state, self.keymap) = (ptr::null_mut(), ptr::null_mut());
    }

    /// Takes note of what is held, latched and locked, and of the layouts in use.
    pub fn hold(&mut self, modifiers: [u32; 3], layouts: [u32; 3]) {
        if self.state.is_null() {
            return;
        }
        let ([down, latched, locked], [first, second, third]) = (modifiers, layouts);
        unsafe {
            (self.lib.xkb_state_update_mask)(
                self.state, down, latched, locked, first, second, third,
            );
        }
    }

    /// The keys that change others and are held now.
    pub fn held(&self) -> Modifiers {
        let held = |name: &CStr| {
            !self.state.is_null()
                && unsafe {
                    (self.lib.xkb_state_mod_name_is_active)(
                        self.state,
                        name.as_ptr(),
                        xkb_state_component::XKB_STATE_MODS_EFFECTIVE,
                    )
                } > 0
        };
        Modifiers {
            shift: held(c"Shift"),
            control: held(c"Control"),
            alt: held(c"Mod1"),
            command: held(c"Mod4"),
        }
    }

    /// Whether a key does the same again while it is held.
    pub fn repeats(&self, code: u32) -> bool {
        !self.keymap.is_null()
            && unsafe { (self.lib.xkb_keymap_key_repeats)(self.keymap, code) } != 0
    }

    /// A key was pressed. While keys are recorded, all of them are told as they
    /// are, whatever they would type.
    pub fn press(&mut self, code: u32, recording: bool) -> Option<Event> {
        if self.state.is_null() {
            return None;
        }
        let symbol = unsafe { (self.lib.xkb_state_key_get_one_sym)(self.state, code) };
        let held = self.held();
        if let Some(key) = special(symbol) {
            if let Some(compose) = &self.compose {
                compose.reset();
            }
            return Some(Event::Key { key, held });
        }
        if MODIFIERS.contains(&symbol) {
            return None;
        }
        if recording || held.control || held.alt || held.command {
            let key = Key::Character(self.letter(code)?);
            return Some(Event::Key { key, held });
        }
        let typed = match self.compose.as_ref().map(|compose| compose.feed(symbol)) {
            Some(Composed::Waiting) => return None,
            Some(Composed::Text(text)) => text,
            Some(Composed::Nothing) | None => self.typed(code),
        };
        let shown = !typed.is_empty() && !typed.chars().any(char::is_control);
        shown.then_some(Event::Typed(typed))
    }

    fn typed(&self, code: u32) -> String {
        text(|buffer, size| unsafe {
            (self.lib.xkb_state_key_get_utf8)(self.state, code, buffer, size)
        })
    }

    /// The letter or digit on a key, for shortcuts.
    fn letter(&self, code: u32) -> Option<char> {
        let layout = unsafe { (self.lib.xkb_state_key_get_layout)(self.state, code) };
        let plain = self.symbol(code, layout, 0);
        if plain.is_some_and(|c| c.is_ascii_alphanumeric() || c == ' ') {
            return plain;
        }
        // Keys that type a sign may have a digit on them, and those of other
        // scripts are a Latin letter in another layout.
        let digit = self.symbol(code, layout, 1).filter(char::is_ascii_digit);
        let layouts = unsafe { (self.lib.xkb_keymap_num_layouts)(self.keymap) };
        let latin = || {
            let letters = (0..layouts).filter_map(|layout| self.symbol(code, layout, 0));
            letters.into_iter().find(char::is_ascii_alphabetic)
        };
        let latin = || latin().filter(|_| plain.is_some_and(char::is_alphabetic));
        digit.or_else(latin).or(plain)
    }

    /// The character on one level of a key, in lower case.
    fn symbol(&self, code: u32, layout: u32, level: u32) -> Option<char> {
        let mut symbols = ptr::null();
        let count = unsafe {
            (self.lib.xkb_keymap_key_get_syms_by_level)(
                self.keymap,
                code,
                layout,
                level,
                &raw mut symbols,
            )
        };
        if count != 1 {
            return None;
        }
        let character = unsafe { (self.lib.xkb_keysym_to_utf32)(*symbols) };
        let character = char::from_u32(character).filter(|c| !c.is_control())?;
        character.to_lowercase().next()
    }

    /// The code of the key that has a letter, a digit or something else on it.
    pub fn code_of(&self, key: Key) -> Option<u32> {
        if self.keymap.is_null() {
            return None;
        }
        let first = unsafe { (self.lib.xkb_keymap_min_keycode)(self.keymap) };
        let last = unsafe { (self.lib.xkb_keymap_max_keycode)(self.keymap) };
        let layouts = unsafe { (self.lib.xkb_keymap_num_layouts)(self.keymap) };
        let places = (0..layouts).flat_map(|layout| [(layout, 0), (layout, 1)]);
        places.into_iter().find_map(|(layout, level)| {
            (first..=last).find(|&code| match key {
                Key::Character(c) => self.symbol(code, layout, level) == Some(c),
                // Those of the number pad are not the ones that people look for.
                _ if level == 0 => self
                    .raw(code, layout)
                    .is_some_and(|symbol| !PAD.contains(&symbol) && special(symbol) == Some(key)),
                _ => false,
            })
        })
    }

    fn raw(&self, code: u32, layout: u32) -> Option<u32> {
        let mut symbols = ptr::null();
        let count = unsafe {
            (self.lib.xkb_keymap_key_get_syms_by_level)(
                self.keymap,
                code,
                layout,
                0,
                &raw mut symbols,
            )
        };
        (count == 1).then(|| unsafe { *symbols })
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.forget();
        self.compose = None;
        unsafe { (self.lib.xkb_context_unref)(self.context) };
    }
}

/// Letters that are typed with several keys, such as ´ and e.
struct Compose {
    lib: &'static XkbCommonCompose,
    state: *mut xkb_compose_state,
}

enum Composed {
    /// The key has nothing to do with it.
    Nothing,
    /// More keys are needed, or those before were given up.
    Waiting,
    Text(String),
}

impl Compose {
    /// Reads what the language of the person has.
    fn new(context: *mut xkb_context) -> Option<Self> {
        let lib = xkbcommon_compose_option()?;
        let set = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().find_map(set);
        let locale = CString::new(locale.unwrap_or_else(|| "C".into())).ok()?;
        let state = unsafe {
            let table = (lib.xkb_compose_table_new_from_locale)(
                context,
                locale.as_ptr(),
                xkb_compose_compile_flags::XKB_COMPOSE_COMPILE_NO_FLAGS,
            );
            if table.is_null() {
                return None;
            }
            let state = (lib.xkb_compose_state_new)(
                table,
                xkb_compose_state_flags::XKB_COMPOSE_STATE_NO_FLAGS,
            );
            (lib.xkb_compose_table_unref)(table);
            state
        };
        (!state.is_null()).then_some(Self { lib, state })
    }

    fn feed(&self, symbol: u32) -> Composed {
        let status = unsafe {
            (self.lib.xkb_compose_state_feed)(self.state, symbol);
            (self.lib.xkb_compose_state_get_status)(self.state)
        };
        match status {
            xkb_compose_status::XKB_COMPOSE_NOTHING => Composed::Nothing,
            xkb_compose_status::XKB_COMPOSE_COMPOSING => Composed::Waiting,
            xkb_compose_status::XKB_COMPOSE_CANCELLED => {
                self.reset();
                Composed::Waiting
            }
            xkb_compose_status::XKB_COMPOSE_COMPOSED => {
                let made = text(|buffer, size| unsafe {
                    (self.lib.xkb_compose_state_get_utf8)(self.state, buffer, size)
                });
                self.reset();
                Composed::Text(made)
            }
        }
    }

    fn reset(&self) {
        unsafe { (self.lib.xkb_compose_state_reset)(self.state) };
    }
}

impl Drop for Compose {
    fn drop(&mut self) {
        unsafe { (self.lib.xkb_compose_state_unref)(self.state) };
    }
}

/// Text that the library writes into a buffer, which is long enough for a key.
fn text(write: impl Fn(*mut c_char, usize) -> i32) -> String {
    let mut buffer = [0_u8; 64];
    let length = write(buffer.as_mut_ptr().cast(), buffer.len());
    let length = usize::try_from(length).unwrap_or(0).min(buffer.len() - 1);
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

/// Keys that do something other than typing, also those beside the digits.
fn special(symbol: u32) -> Option<Key> {
    Some(match symbol {
        0xFF0D | 0xFF8D => Key::Enter,
        0xFF09 | 0xFE20 => Key::Tab,
        0xFF08 => Key::Backspace,
        0xFF1B => Key::Escape,
        0xFFFF | 0xFF9F => Key::Delete,
        0xFF51 | 0xFF96 => Key::Left,
        0xFF52 | 0xFF97 => Key::Up,
        0xFF53 | 0xFF98 => Key::Right,
        0xFF54 | 0xFF99 => Key::Down,
        0xFF50 | 0xFF95 => Key::Home,
        0xFF57 | 0xFF9C => Key::End,
        0xFF55 | 0xFF9A => Key::PageUp,
        0xFF56 | 0xFF9B => Key::PageDown,
        0xFF67 => Key::Menu,
        0xFFBE..=0xFFD5 => Key::Function((symbol - 0xFFBE) as u8 + 1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xkbcommon_dl::xkb_rule_names;

    /// The place of keys, which X11 and Wayland both count from 8.
    const Q: u32 = 24;
    const ONE: u32 = 10;
    const ENTER: u32 = 36;
    const RIGHT: u32 = 114;
    const MENU: u32 = 135;
    const SHIFT: u32 = 1;
    const CONTROL: u32 = 4;

    /// A keyboard with some layouts, where the system has a description of them.
    fn keys(layouts: &str) -> Option<Keys> {
        let mut keys = Keys::new()?;
        let layout = CString::new(layouts).unwrap();
        let names = xkb_rule_names {
            rules: ptr::null(),
            model: ptr::null(),
            layout: layout.as_ptr(),
            variant: ptr::null(),
            options: ptr::null(),
        };
        let keymap = unsafe {
            (keys.lib.xkb_keymap_new_from_names)(
                keys.context,
                &raw const names,
                xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS,
            )
        };
        keys.set(keymap, ptr::null_mut());
        (!keys.keymap.is_null()).then_some(keys)
    }

    fn letter(event: Option<Event>) -> Option<char> {
        match event {
            Some(Event::Key {
                key: Key::Character(letter),
                ..
            }) => Some(letter),
            _ => None,
        }
    }

    #[test]
    fn keys_type_what_is_on_them() {
        let Some(mut keys) = keys("us") else {
            return;
        };
        let typed = |text: &str| Some(Event::Typed(text.into()));
        assert_eq!(keys.press(Q, false), typed("q"));
        keys.hold([SHIFT, 0, 0], [0; 3]);
        assert_eq!(keys.press(Q, false), typed("Q"));
        assert!(keys.held().shift);
        keys.hold([CONTROL, 0, 0], [0; 3]);
        assert_eq!(letter(keys.press(Q, false)), Some('q'));
        keys.hold([0; 3], [0; 3]);
        assert_eq!(keys.code_of(Key::Character('q')), Some(Q));
        assert_eq!(keys.code_of(Key::Character('1')), Some(ONE));
        assert_eq!(keys.code_of(Key::Right), Some(RIGHT));
        assert_eq!(keys.code_of(Key::Enter), Some(ENTER));
        assert_eq!(keys.code_of(Key::Menu), Some(MENU));
        let escape = keys.code_of(Key::Escape).unwrap();
        let held = Modifiers::default();
        let key = Key::Escape;
        assert_eq!(keys.press(escape, false), Some(Event::Key { key, held }));
        assert!(keys.repeats(Q));
    }

    #[test]
    fn other_layouts_have_other_places() {
        let Some(mut french) = keys("fr") else {
            return;
        };
        assert_eq!(french.press(Q, false), Some(Event::Typed("a".into())));
        assert_eq!(french.code_of(Key::Character('a')), Some(Q));
        // The digits need Shift, but not to record them.
        assert_eq!(french.press(ONE, false), Some(Event::Typed("&".into())));
        assert_eq!(letter(french.press(ONE, true)), Some('1'));
        assert_eq!(french.code_of(Key::Character('1')), Some(ONE));
    }

    #[test]
    fn shortcuts_work_in_scripts_without_latin_letters() {
        let Some(mut keys) = keys("ru,us") else {
            return;
        };
        assert_eq!(keys.press(Q, false), Some(Event::Typed("й".into())));
        keys.hold([CONTROL, 0, 0], [0; 3]);
        assert_eq!(letter(keys.press(Q, false)), Some('q'));
    }

    #[test]
    fn keys_beside_the_digits_do_the_same() {
        assert_eq!(special(0xFF8D), Some(Key::Enter));
        assert_eq!(special(0xFFBE), Some(Key::Function(1)));
        assert_eq!(special(0xFFC9), Some(Key::Function(12)));
        assert_eq!(special(0x61), None);
    }
}
