//! Shortcuts that work in every application.

use crate::Request;
use oriel_core::keys::{Chord, function_key};
use windows::Win32::{
    Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HWND},
    UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
        UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1,
        VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
        VkKeyScanW,
    },
};

/// What is registered. The place of a shortcut in the list is its number.
pub(crate) struct Shortcuts {
    window: HWND,
    requests: Vec<Request>,
}

impl Shortcuts {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            requests: Vec::new(),
        }
    }

    /// Registers these in place of the earlier ones, and returns the keys that could not
    /// be. The window is told when one is pressed.
    pub fn set(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
        self.clear();
        let mut failed = Vec::new();
        for (request, keys) in wanted {
            if keys.trim().is_empty() {
                continue;
            }
            match self.register(keys) {
                Ok(()) => self.requests.push(request.clone()),
                Err(error) => {
                    eprintln!("oriel: cannot register the shortcut {keys}: {error}");
                    failed.push(keys.clone());
                }
            }
        }
        failed
    }

    fn register(&self, keys: &str) -> Result<(), String> {
        let chord = Chord::parse(keys).ok_or("these are no keys")?;
        let code = code(&chord.key).ok_or("this keyboard has no such key")?;
        let (window, number) = (Some(self.window), self.requests.len() as i32);
        let done = unsafe { RegisterHotKey(window, number, held(&chord), code.0.into()) };
        done.map_err(|error| {
            if error.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() {
                "another program has it".into()
            } else {
                error.message()
            }
        })
    }

    fn clear(&mut self) {
        for number in 0..self.requests.len() {
            unsafe { UnregisterHotKey(Some(self.window), number as i32) }.ok();
        }
        self.requests.clear();
    }

    /// What a shortcut asks for, by its number.
    pub fn request(&self, number: usize) -> Option<Request> {
        self.requests.get(number).cloned()
    }
}

/// What is held along with the key. Holding the key down itself does nothing more.
fn held(chord: &Chord) -> HOT_KEY_MODIFIERS {
    let mut held = MOD_NOREPEAT;
    for (on, what) in [
        (chord.control, MOD_CONTROL),
        (chord.alt, MOD_ALT),
        (chord.shift, MOD_SHIFT),
        (chord.command, MOD_WIN),
    ] {
        if on {
            held |= what;
        }
    }
    held
}

/// The key of this keyboard that has a name or types a sign.
fn code(name: &str) -> Option<VIRTUAL_KEY> {
    if let Some(number) = function_key(name) {
        return Some(VIRTUAL_KEY(VK_F1.0 + u16::from(number) - 1));
    }
    let mut letters = name.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        // Keyboards for other alphabets have these too, but do not type them.
        if letter.is_ascii_alphanumeric() {
            return Some(VIRTUAL_KEY(letter.to_ascii_uppercase() as u16));
        }
        let typed = u16::try_from(letter.to_lowercase().next()? as u32).ok()?;
        let found = unsafe { VkKeyScanW(typed) };
        // The other half says what has to be held to type it.
        return (found != -1).then_some(VIRTUAL_KEY(found as u16 & 0xFF));
    }
    Some(match name {
        "Space" => VK_SPACE,
        "Enter" => VK_RETURN,
        "Tab" => VK_TAB,
        "Backspace" => VK_BACK,
        "Delete" => VK_DELETE,
        "Escape" => VK_ESCAPE,
        "Left" => VK_LEFT,
        "Right" => VK_RIGHT,
        "Up" => VK_UP,
        "Down" => VK_DOWN,
        "Home" => VK_HOME,
        "End" => VK_END,
        "PageUp" => VK_PRIOR,
        "PageDown" => VK_NEXT,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::settings::Settings;

    fn code_of(keys: &str) -> Option<VIRTUAL_KEY> {
        code(&Chord::parse(keys).unwrap().key)
    }

    #[test]
    fn every_kind_of_key_has_a_number() {
        for (keys, number) in [
            ("Ctrl+V", 0x56),
            ("Ctrl+7", 0x37),
            ("Alt+Space", 0x20),
            ("F1", 0x70),
            ("F24", 0x87),
            ("Ctrl+PageDown", 0x22),
            ("Ctrl+,", 0xBC),
        ] {
            assert_eq!(code_of(keys), Some(VIRTUAL_KEY(number)), "{keys}");
        }
        assert_eq!(code_of("Ctrl+字"), None, "no keyboard has it");
    }

    #[test]
    fn what_is_held_is_part_of_the_shortcut() {
        let chord = Chord::parse("CmdOrCtrl+Shift+Space").unwrap();
        assert_eq!(held(&chord), MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT);
        let chord = Chord::parse("Win+Alt+K").unwrap();
        assert_eq!(held(&chord), MOD_NOREPEAT | MOD_WIN | MOD_ALT);
    }

    #[test]
    fn shortcuts_replace_the_earlier_ones() {
        // Without a window, they belong to this thread.
        let mut shortcuts = Shortcuts::new(HWND::default());
        let keys = "CmdOrCtrl+Alt+Shift+F23";
        let wanted = [
            (Request::Hide, String::new()),
            (Request::Toggle, keys.to_owned()),
            (Request::Quit, "nothing".to_owned()),
        ];
        for _ in 0..2 {
            shortcuts.set(&wanted);
            assert_eq!(shortcuts.request(0), Some(Request::Toggle));
            assert_eq!(shortcuts.request(1), None);
        }
        let other = Shortcuts::new(HWND::default());
        assert_eq!(other.register(keys), Err("another program has it".into()));
        shortcuts.set(&[]);
        assert_eq!(other.register(keys), Ok(()));
        unsafe { UnregisterHotKey(None, 0) }.unwrap();
    }

    #[test]
    fn windows_does_not_have_the_usual_shortcuts() {
        let settings = Settings::default().shortcuts;
        let other = Shortcuts::new(HWND::default());
        for keys in [settings.toggle, settings.clipboard] {
            assert_eq!(other.register(&keys), Ok(()), "{keys}");
            unsafe { UnregisterHotKey(None, 0) }.unwrap();
        }
    }
}
