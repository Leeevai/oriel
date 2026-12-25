//! Keys that are pressed together, such as `CmdOrCtrl+Shift+V`.

use std::fmt;

/// A key and what is held with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Chord {
    pub control: bool,
    /// Option on a Mac.
    pub alt: bool,
    pub shift: bool,
    /// Command on a Mac, the Windows or Super key elsewhere.
    pub command: bool,
    /// The name of the key: a letter, a digit, a sign, or one of [`NAMED`].
    pub key: String,
}

const MAC: bool = cfg!(target_os = "macos");

/// Keys that have a name, what else they are called, and what Macs show.
const NAMED: &[(&str, &[&str], &str)] = &[
    ("Space", &[], "Space"),
    ("Enter", &["Return"], "↩"),
    ("Tab", &[], "⇥"),
    ("Backspace", &[], "⌫"),
    ("Delete", &["Del"], "⌦"),
    ("Escape", &["Esc"], "⎋"),
    ("Left", &["ArrowLeft"], "←"),
    ("Right", &["ArrowRight"], "→"),
    ("Up", &["ArrowUp"], "↑"),
    ("Down", &["ArrowDown"], "↓"),
    ("Home", &[], "↖"),
    ("End", &[], "↘"),
    ("PageUp", &[], "⇞"),
    ("PageDown", &[], "⇟"),
];

/// Signs that have a key of their own on most keyboards.
const SIGNS: &str = "`-=[]\\;',./";

impl Chord {
    /// Reads keys as they are written in the settings: what is held first, then
    /// the key, with plus signs between them.
    pub fn parse(text: &str) -> Option<Self> {
        let mut names: Vec<&str> = text.split('+').map(str::trim).collect();
        let mut chord = Self {
            key: key_name(names.pop()?)?,
            ..Self::default()
        };
        for name in names {
            match name.to_lowercase().as_str() {
                "ctrl" | "control" => chord.control = true,
                "alt" | "option" => chord.alt = true,
                "shift" => chord.shift = true,
                "cmd" | "command" | "super" | "meta" | "win" => chord.command = true,
                "cmdorctrl" | "cmdorcontrol" | "commandorctrl" | "commandorcontrol" => {
                    *chord.main() = true;
                }
                _ => return None,
            }
        }
        Some(chord)
    }

    /// The modifier that most shortcuts use on this system.
    fn main(&mut self) -> &mut bool {
        if MAC {
            &mut self.command
        } else {
            &mut self.control
        }
    }

    /// Whether it can be a shortcut everywhere. Something has to be held that is not
    /// needed for typing, or it has to be a key that does not type.
    pub fn works_everywhere(&self) -> bool {
        self.control || self.alt || self.command || function_key(&self.key).is_some()
    }

    /// The keys one by one, as they are printed on the keyboards of this system.
    pub fn caps(&self) -> Vec<&str> {
        self.caps_for(MAC)
    }

    /// The same in words, for somebody who hears them.
    pub fn words(&self) -> String {
        let names = if MAC {
            ["Command", "Control", "Option", "Shift"]
        } else if cfg!(windows) {
            ["Windows", "Control", "Alt", "Shift"]
        } else {
            ["Super", "Control", "Alt", "Shift"]
        };
        let held = [self.command, self.control, self.alt, self.shift];
        let held = names.into_iter().zip(held).filter(|(_, held)| *held);
        let mut words: Vec<&str> = held.map(|(name, _)| name).collect();
        words.push(&self.key);
        words.join(" ")
    }

    fn caps_for(&self, mac: bool) -> Vec<&str> {
        let held = if mac {
            [
                (self.control, "⌃"),
                (self.alt, "⌥"),
                (self.shift, "⇧"),
                (self.command, "⌘"),
            ]
        } else {
            let command = if cfg!(windows) { "Win" } else { "Super" };
            [
                (self.command, command),
                (self.control, "Ctrl"),
                (self.alt, "Alt"),
                (self.shift, "Shift"),
            ]
        };
        let mut caps: Vec<&str> = held
            .into_iter()
            .filter_map(|(on, cap)| on.then_some(cap))
            .collect();
        let named = NAMED.iter().find(|(name, ..)| *name == self.key);
        caps.push(match named {
            Some((_, _, sign)) if mac => sign,
            _ => &self.key,
        });
        caps
    }
}

/// Keys as they are kept in the settings. The same file works on every system.
impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (main, other) = if MAC {
            (self.command, (self.control, "Ctrl"))
        } else {
            (self.control, (self.command, "Super"))
        };
        for (on, name) in [
            (main, "CmdOrCtrl"),
            other,
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&self.key)
    }
}

/// The one way in which a key is written here.
fn key_name(text: &str) -> Option<String> {
    let mut letters = text.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        let known = letter.is_alphanumeric() || SIGNS.contains(letter);
        return known.then(|| letter.to_uppercase().collect());
    }
    if function_key(text).is_some() {
        return Some(text.to_uppercase());
    }
    NAMED
        .iter()
        .find(|(name, others, _)| {
            let names = std::iter::once(name).chain(*others);
            names
                .into_iter()
                .any(|name| name.eq_ignore_ascii_case(text))
        })
        .map(|(name, ..)| (*name).to_owned())
}

/// The number of a key such as F5.
pub fn function_key(name: &str) -> Option<u8> {
    let number = name.strip_prefix(['F', 'f'])?.parse().ok()?;
    (1..=24).contains(&number).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        Chord::parse(text).unwrap_or_else(|| panic!("{text} was not understood"))
    }

    #[test]
    fn keys_are_written_in_one_way_however_they_were_typed() {
        for (typed, written) in [
            ("cmdorctrl + shift + v", "CmdOrCtrl+Shift+V"),
            ("Shift+CommandOrControl+space", "CmdOrCtrl+Shift+Space"),
            ("option+ArrowLeft", "Alt+Left"),
            ("f12", "F12"),
            ("alt+-", "Alt+-"),
            ("CmdOrCtrl+é", "CmdOrCtrl+É"),
        ] {
            assert_eq!(chord(typed).to_string(), written);
            assert_eq!(chord(written), chord(typed));
        }
    }

    #[test]
    fn what_is_no_shortcut_is_not_understood() {
        for text in [
            "", "+", "Shift+", "+A", "A+Shift", "Hyper+A", "Ctrl+AB", "F25", "Ctrl++",
        ] {
            assert_eq!(Chord::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_main_modifier_depends_on_the_system() {
        let keys = chord("CmdOrCtrl+K");
        assert_eq!((keys.command, keys.control), (MAC, !MAC));
        let explicit = if MAC { "Cmd+K" } else { "Ctrl+K" };
        assert_eq!(chord(explicit).to_string(), "CmdOrCtrl+K");
    }

    #[test]
    fn keys_that_type_need_something_held() {
        for (text, works) in [
            ("A", false),
            ("Shift+A", false),
            ("Alt+A", true),
            ("Ctrl+Space", true),
            ("F5", true),
            ("Shift+F5", true),
        ] {
            assert_eq!(chord(text).works_everywhere(), works, "{text}");
        }
    }

    #[test]
    fn keys_look_like_those_of_the_system() {
        let keys = Chord {
            control: true,
            alt: true,
            shift: true,
            command: true,
            key: "Left".into(),
        };
        assert_eq!(keys.caps_for(true), ["⌃", "⌥", "⇧", "⌘", "←"]);
        assert_eq!(keys.caps_for(false)[1..], ["Ctrl", "Alt", "Shift", "Left"]);
    }
}
