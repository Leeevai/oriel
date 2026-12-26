//! Everything people can change, declared in one table.
//!
//! The table at the end of this file gives every setting its type, its default,
//! a name, an explanation and the values it can have.
//! The settings page, the command line and the reference in `docs/settings.md`
//! are made from it, so a new setting cannot be missing from one of them.

use crate::{keys::Chord, kind, themes::THEMES, translate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

/// The values a setting can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// On or off.
    Toggle,
    /// A number in a range.
    Number {
        min: f64,
        max: f64,
        /// The distance between two values that can be picked.
        step: f64,
        /// What the number counts, such as `pt` or `%`.
        unit: &'static str,
        /// What is shown instead of 0, where that means something else.
        zero: &'static str,
    },
    /// One of several options: what is stored, and its name for people.
    Choice(&'static [(&'static str, &'static str)]),
    /// Some of several options, in any order.
    Order(&'static [(&'static str, &'static str)]),
    /// A colour such as `#ff9f0a`.
    Color,
    /// Any text. An empty field says what belongs there.
    Text(&'static str),
    /// Any number of texts, and the same.
    List(&'static str),
    /// The name of an installed font family. Empty for Inter.
    Font,
    /// The name of a screen. Empty for the main one.
    Screen,
    /// Keys pressed together, such as `Ctrl+Shift+F5`. Empty for none.
    Shortcut,
}

/// One setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// Its section and name, such as `appearance.accent`.
    pub key: &'static str,
    /// Its name for people.
    pub label: &'static str,
    /// What it does, in a sentence or two.
    pub help: &'static str,
    pub kind: Kind,
}

/// Settings that belong together.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    /// The name of a Phosphor icon.
    pub icon: &'static str,
    pub about: &'static str,
    pub entries: &'static [Entry],
}

const fn number(min: f64, max: f64, step: f64, unit: &'static str) -> Kind {
    Kind::Number {
        min,
        max,
        step,
        unit,
        zero: "",
    }
}

/// What stands for the screen that somebody works on, in place of the name of one.
pub const WORKED_ON: &str = "active";
/// The same, for people.
pub const WORKED_ON_NAME: &str = "Where I work";

/// What 0 means where it is no limit.
const NO_LIMIT: &str = "No limit";

impl Kind {
    /// Whether 0 is more than any other number, because it means that there is no limit.
    pub fn is_limit(&self) -> bool {
        matches!(self, Kind::Number { zero: NO_LIMIT, .. })
    }
}

/// The most of something that is kept, where 0 keeps everything.
const fn limit(max: f64, step: f64) -> Kind {
    Kind::Number {
        min: 0.0,
        max,
        step,
        unit: "",
        zero: NO_LIMIT,
    }
}

/// A number as people read it: `540 pt`, `45%` or `2.5 s`.
fn quantity(number: f64, unit: &str) -> String {
    // Whole numbers have nothing after the point, others one digit.
    let number = (number * 10.0).round() / 10.0;
    match unit {
        "" => format!("{number}"),
        "%" | "°" => format!("{number}{unit}"),
        _ => format!("{number} {unit}"),
    }
}

/// A number of percent, in steps of five.
const fn percent(min: f64, max: f64) -> Kind {
    number(min, max, 5.0, "%")
}

/// Every setting, in the order in which they are shown.
pub fn entries() -> impl Iterator<Item = &'static Entry> {
    SECTIONS.iter().flat_map(|section| section.entries)
}

/// Finds a setting by its key.
pub fn entry(key: &str) -> Option<&'static Entry> {
    entries().find(|entry| entry.key == key)
}

/// Whether `text` is a colour such as `#7c9cff`.
fn is_color(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or_default();
    digits.len() == 6 && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

/// Names of colours that people may type, in lower case.
const COLORS: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("grey", "#8e8e93"),
    ("gray", "#8e8e93"),
    ("red", "#ff453a"),
    ("orange", "#ff9f0a"),
    ("yellow", "#ffd60a"),
    ("green", "#30d158"),
    ("mint", "#63e6e2"),
    ("teal", "#40c8e0"),
    ("cyan", "#64d2ff"),
    ("blue", "#3d9bff"),
    ("indigo", "#5e5ce6"),
    ("purple", "#bf5af2"),
    ("pink", "#ff375f"),
    ("brown", "#ac8e68"),
];

/// Reads a colour as people write it: `#ff9f0a`, `fa0`, `rgb(255, 159, 10)` or `orange`.
fn read_color(text: &str) -> Option<String> {
    let text = text.trim().to_lowercase();
    if let Some((_, color)) = COLORS.iter().find(|(name, _)| *name == text) {
        return Some((*color).into());
    }
    let digits = text.strip_prefix('#').unwrap_or(&text);
    let is_code = digits.chars().all(|digit| digit.is_ascii_hexdigit());
    match digits.len() {
        3 if is_code => {
            let twice = digits.chars().flat_map(|digit| [digit; 2]);
            Some(format!("#{}", twice.collect::<String>()))
        }
        // The last two of eight say how solid it is, which does not matter here.
        6 | 8 if is_code => Some(format!("#{}", &digits[..6])),
        _ if digits.len() < text.len() => None,
        _ => {
            let [r, g, b, _] = kind::color(&text)?;
            Some(format!("#{r:02x}{g:02x}{b:02x}"))
        }
    }
}

impl Entry {
    /// Whether it changes something only on a Mac.
    fn needs_mac(&self) -> bool {
        const KEYS: [&str; 4] = [
            "general.haptics",
            "panel.extra_width",
            "panel.extra_height",
            "calendar.system",
        ];
        KEYS.contains(&self.key)
    }

    /// Whether it changes something on this system.
    pub fn works_here(&self) -> bool {
        cfg!(target_os = "macos") || !self.needs_mac()
    }

    /// What it is called on this system.
    pub fn name(&self) -> &'static str {
        match self.key {
            // Only Macs have a menu bar.
            "general.tray_icon" if !cfg!(target_os = "macos") => "Tray icon",
            _ => self.label,
        }
    }

    /// The title of the settings that begin with this one, if they have one. They go on
    /// up to the next title.
    pub fn heading(&self) -> Option<&'static str> {
        Some(match self.key {
            "panel.position" => "Without a notch",
            "panel.extra_width" => "Around the notch",
            "panel.closed_left" => "On the closed shape",
            "panel.open_on" => "Opening and closing",
            "panel.pages" => "Pages",
            "panel.announce_power" => "Notices",
            _ => return None,
        })
    }

    /// Its default.
    pub fn default(&self) -> Value {
        Settings::default().get(self.key).unwrap_or_default()
    }

    /// Whether it only counts whole things.
    pub fn is_whole(&self) -> bool {
        self.default().is_u64()
    }

    /// Turns `value` into one this setting can have: numbers are moved into
    /// their range. Returns nothing for values that make no sense here.
    pub fn accept(&self, value: &Value) -> Option<Value> {
        let known = |options: &[(&str, &str)], value: &Value| {
            options
                .iter()
                .any(|(option, _)| value.as_str() == Some(option))
        };
        match self.kind {
            Kind::Toggle => value.as_bool().map(Value::from),
            Kind::Number { min, max, .. } => {
                let number = value
                    .as_f64()
                    .filter(|number| number.is_finite())?
                    .clamp(min, max);
                Some(if self.is_whole() {
                    json!(number.round() as u64)
                } else {
                    json!(number)
                })
            }
            Kind::Choice(options) => known(options, value).then(|| value.clone()),
            Kind::Order(options) => {
                let mut chosen: Vec<Value> = Vec::new();
                for value in value.as_array()? {
                    if known(options, value) && !chosen.contains(value) {
                        chosen.push(value.clone());
                    }
                }
                Some(chosen.into())
            }
            Kind::Color => {
                let text = value.as_str()?.to_lowercase();
                is_color(&text).then(|| text.into())
            }
            Kind::Shortcut => {
                let text = value.as_str()?.trim();
                if text.is_empty() {
                    return Some(json!(""));
                }
                Some(json!(Chord::parse(text)?.to_string()))
            }
            Kind::Text(_) | Kind::Font | Kind::Screen => {
                value.as_str().map(|text| text.trim().into())
            }
            Kind::List(_) => {
                let texts = value.as_array()?.iter().filter_map(Value::as_str);
                Some(
                    texts
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .collect(),
                )
            }
        }
    }

    /// Reads a value the way people type it: `on` or `yes`, a number with or
    /// without its unit, the name of an option or a colour, a list separated by commas.
    /// Nothing is moved into its range here, since nobody would see that happen.
    pub fn parse(&self, text: &str) -> Option<Value> {
        let text = text.trim();
        let find = |options: &[(&str, &str)], text: &str| {
            let named = |(value, label): &&(&str, &str)| {
                value.eq_ignore_ascii_case(text) || label.eq_ignore_ascii_case(text)
            };
            options
                .iter()
                .find(named)
                .map(|(value, _)| Value::from(*value))
        };
        let parts = || {
            text.split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
        };
        let value = match self.kind {
            Kind::Toggle => match text.to_lowercase().as_str() {
                "on" | "true" | "yes" | "1" => true.into(),
                "off" | "false" | "no" | "0" => false.into(),
                _ => return None,
            },
            Kind::Number { zero, .. } if !text.is_empty() && zero.eq_ignore_ascii_case(text) => {
                json!(0)
            }
            Kind::Number { min, max, unit, .. } => {
                let number = text.strip_suffix(unit).unwrap_or(text).trim();
                let number: f64 = number.parse().ok()?;
                let fits = (min..=max).contains(&number);
                if !fits || (self.is_whole() && number.fract() != 0.0) {
                    return None;
                }
                number.into()
            }
            Kind::Choice(options) => find(options, text)?,
            Kind::Order(options) => parts()
                .map(|part| find(options, part))
                .collect::<Option<Vec<_>>>()?
                .into(),
            Kind::List(_) => parts().collect(),
            Kind::Screen if text.eq_ignore_ascii_case(WORKED_ON_NAME) => WORKED_ON.into(),
            Kind::Color => read_color(text)?.into(),
            _ => text.into(),
        };
        self.accept(&value)
    }

    /// Writes a value the way people read it.
    pub fn show(&self, value: &Value) -> String {
        let name = |options: &[(&str, &str)], value: &Value| {
            let stored = value.as_str().unwrap_or_default();
            let option = options.iter().find(|(option, _)| *option == stored);
            option.map_or(stored, |(_, label)| label).to_owned()
        };
        let list = |texts: Vec<String>| {
            if texts.is_empty() {
                "None".into()
            } else {
                texts.join(", ")
            }
        };
        match self.kind {
            Kind::Toggle => if value == &Value::Bool(true) {
                "On"
            } else {
                "Off"
            }
            .into(),
            Kind::Number { unit, zero, .. } => match value.as_f64().unwrap_or_default() {
                0.0 if !zero.is_empty() => zero.into(),
                number => quantity(number, unit),
            },
            Kind::Choice(options) => name(options, value),
            Kind::Order(options) => {
                let chosen = value.as_array().into_iter().flatten();
                list(chosen.map(|value| name(options, value)).collect())
            }
            Kind::List(_) => {
                let texts = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str);
                list(texts.map(str::to_owned).collect())
            }
            _ => {
                let text = value.as_str().unwrap_or_default();
                let empty = match self.kind {
                    Kind::Font => "Inter",
                    Kind::Screen => "Main screen",
                    _ => "None",
                };
                match (self.kind, text) {
                    (_, "") => empty,
                    (Kind::Screen, WORKED_ON) => WORKED_ON_NAME,
                    _ => text,
                }
                .into()
            }
        }
    }
}

/// The values of all settings, as they are stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Values(Value);

impl Values {
    /// The value of one setting.
    pub fn get(&self, key: &str) -> Option<&Value> {
        let (section, name) = key.split_once('.')?;
        self.0.get(section)?.get(name)
    }
}

/// Finds settings of this system by what they are called and what they do, with
/// the sections they are in. Every word has to be somewhere.
pub fn search(query: &str) -> Vec<(&'static Section, Vec<&'static Entry>)> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let found = SECTIONS.iter().map(|section| {
        let matches = |entry: &&Entry| {
            let text = format!("{} {} {}", section.title, entry.name(), entry.help);
            let text = text.to_lowercase();
            entry.works_here() && words.iter().all(|word| text.contains(word))
        };
        (section, section.entries.iter().filter(matches).collect())
    });
    found
        .filter(|(_, entries): &(_, Vec<_>)| !entries.is_empty())
        .collect()
}

impl Settings {
    /// All values at once. That is faster than asking for one after the other.
    pub fn values(&self) -> Values {
        Values(serde_json::to_value(self).unwrap_or_default())
    }

    /// What the values are until somebody changes them.
    pub fn defaults() -> &'static Values {
        static DEFAULTS: LazyLock<Values> = LazyLock::new(|| Settings::default().values());
        &DEFAULTS
    }

    /// The value of a setting, as it is stored.
    pub fn get(&self, key: &str) -> Option<Value> {
        self.values().get(key).cloned()
    }

    /// Changes a setting, and says whether `value` was one it can have.
    pub fn set(&mut self, key: &str, value: &Value) -> bool {
        let Some(value) = entry(key).and_then(|entry| entry.accept(value)) else {
            return false;
        };
        let mut all = serde_json::to_value(&*self).unwrap_or_default();
        let (section, name) = key.split_once('.').unwrap_or_default();
        all[section][name] = value;
        match serde_json::from_value(all) {
            Ok(changed) => {
                *self = changed;
                true
            }
            Err(_) => false,
        }
    }

    /// Reads a settings file. What is missing, unknown or wrong in it gets its
    /// default, and everything else is kept. If the file as a whole makes no sense,
    /// this says where it goes wrong.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let file = parse(text).map_err(|error| error.to_string())?;
        let mut all = serde_json::to_value(Self::default()).unwrap_or_default();
        for entry in entries() {
            let (section, name) = entry.key.split_once('.').unwrap_or_default();
            let found = file.get(section).and_then(|section| section.get(name));
            if let Some(value) = found.and_then(|value| entry.accept(value)) {
                all[section][name] = value;
            }
        }
        let mut settings: Self = serde_json::from_value(all).map_err(|error| error.to_string())?;
        if has_all(&file) {
            // Nor do the shortcuts that everybody had.
            for (keys, before, usual) in [
                (
                    &mut settings.shortcuts.toggle,
                    "CmdOrCtrl+Shift+Space",
                    TOGGLE,
                ),
                (
                    &mut settings.shortcuts.clipboard,
                    "CmdOrCtrl+Shift+V",
                    CLIPBOARD,
                ),
            ] {
                if keys == before {
                    *keys = usual.here().into();
                }
            }
            // The icon was there for everybody, so that it was on says nothing.
            settings.general.tray_icon = false;
            // Version 0.1.0 had no mirror. Whoever had all of its pages gets it, too.
            if file.get("mirror").is_none() && settings.panel.pages.len() == 10 {
                settings.panel.pages.push(Page::Mirror);
            }
        }
        Ok(settings)
    }

    /// Whether a settings file has all of them, also what nobody changed. Later versions
    /// can have better defaults, which it would hide.
    pub fn are_all_in(text: &str) -> bool {
        parse(text).is_ok_and(|file| has_all(&file))
    }

    /// Writes a settings file, with what somebody changed and the version that wrote it.
    /// Everything else gets the defaults of the version that reads it.
    pub fn to_json(&self) -> String {
        let values = self.values();
        let mut file = json!({ "version": env!("CARGO_PKG_VERSION") });
        for entry in entries() {
            let value = values.get(entry.key);
            if value != Self::defaults().get(entry.key) {
                let (section, name) = entry.key.split_once('.').unwrap_or_default();
                file[section][name] = json!(value);
            }
        }
        serde_json::to_string_pretty(&file).unwrap_or_default() + "\n"
    }
}

fn parse(text: &str) -> serde_json::Result<Value> {
    // Some editors begin a file with a mark that nobody can see.
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// Whether a version before 0.2.1 wrote a settings file. Those wrote every setting, also
/// the ones that nobody had changed.
fn has_all(file: &Value) -> bool {
    // Nobody writes this one by hand, since the system decides it.
    file.pointer("/general/launch_at_login").is_some() && file.get("version").is_none()
}

/// Keys that are different on a Mac.
#[derive(Clone, Copy)]
struct Usual {
    mac: &'static str,
    other: &'static str,
}

// They work in every application, so these are keys that hardly any of them has for
// something else. With Ctrl and Shift, that is only so on a Mac. Elsewhere, terminals paste
// with them. Ctrl with Alt types letters there, and Alt with Shift changes the keyboard.
const TOGGLE: Usual = Usual {
    mac: "Ctrl+Shift+O",
    other: "Super+Alt+O",
};
const CLIPBOARD: Usual = Usual {
    mac: "Ctrl+Shift+V",
    other: "Super+Alt+V",
};

impl Usual {
    fn here(self) -> &'static str {
        if cfg!(target_os = "macos") {
            self.mac
        } else {
            self.other
        }
    }

    /// The usual keys of a setting, if it has any.
    fn of(key: &str) -> Option<Self> {
        match key {
            "shortcuts.toggle" => Some(TOGGLE),
            "shortcuts.clipboard" => Some(CLIPBOARD),
            _ => None,
        }
    }
}

/// Declares the options of settings that have a few.
macro_rules! choices {
    ($(
        $(#[$about:meta])*
        $name:ident {
            $($(#[$option_about:meta])* $option:ident = $value:literal $label:literal,)+
        }
    )+) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$option_about])* #[serde(rename = $value)] $option,)+
        }

        impl $name {
            /// What is stored for each option, and its name for people.
            pub const OPTIONS: &'static [(&'static str, &'static str)] = &[$(($value, $label)),+];
            /// All options.
            pub const ALL: &'static [Self] = &[$(Self::$option),+];

            /// Its name for people.
            pub fn label(self) -> &'static str {
                Self::OPTIONS[self as usize].1
            }
        }
    )+};
}

/// Declares the settings and [`SECTIONS`], the list of them.
macro_rules! settings {
    ($(
        $(#[doc = $about:literal])+
        $section:ident: $Section:ident, $title:literal, $icon:literal {
            $(
                $(#[doc = $help:literal])+
                $name:ident: $type:ty = $default:expr, $label:literal, $kind:expr;
            )+
        }
    )+) => {
        /// The value of every setting.
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Settings {
            $($(#[doc = $about])+ pub $section: $Section,)+
        }

        $(
            $(#[doc = $about])+
            #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
            #[serde(default)]
            pub struct $Section {
                $($(#[doc = $help])+ pub $name: $type,)+
            }

            impl Default for $Section {
                fn default() -> Self {
                    Self { $($name: $default,)+ }
                }
            }
        )+

        /// Every setting there is.
        pub static SECTIONS: &[Section] = &[$(Section {
            id: stringify!($section),
            title: $title,
            icon: $icon,
            about: concat!($($about),+).trim_ascii(),
            entries: &[$(Entry {
                key: concat!(stringify!($section), ".", stringify!($name)),
                label: $label,
                help: concat!($($help),+).trim_ascii(),
                kind: $kind,
            }),+],
        }),+];
    };
}

choices! {
    /// How times are written.
    Clock {
        #[default]
        Auto = "auto" "Like the system",
        TwentyFour = "24" "24 hours",
        Twelve = "12" "12 hours",
    }

    /// The order in dates.
    Dates {
        #[default]
        Auto = "auto" "Like the system",
        DayFirst = "day" "8 December",
        MonthFirst = "month" "December 8",
    }

    /// The signs in numbers.
    Numbers {
        #[default]
        Auto = "auto" "Like the system",
        Point = "point" "1,234.5",
        Comma = "comma" "1.234,5",
        Space = "space" "1 234,5",
        Apostrophe = "apostrophe" "1’234.5",
    }

    /// What is behind everything on the panel.
    Background {
        #[default]
        Aurora = "aurora" "Aurora",
        Artwork = "artwork" "Blurred artwork",
        Gradient = "gradient" "Gradient",
        Solid = "solid" "One colour",
    }

    /// Where the accent colour comes from.
    Accent {
        #[default]
        Artwork = "artwork" "Artwork",
        Custom = "custom" "Own colour",
    }

    /// How icons are drawn.
    Icons {
        #[default]
        Filled = "filled" "Filled",
        Outlined = "outlined" "Outlined",
    }

    /// How things move.
    Motion {
        #[default]
        Smooth = "smooth" "Smooth",
        Snappy = "snappy" "Snappy",
        Bouncy = "bouncy" "Bouncy",
        Off = "off" "Off",
    }

    /// How the panel opens.
    Opening {
        #[default]
        Grow = "grow" "Grow",
        Drop = "drop" "Slide down",
        Zoom = "zoom" "Zoom",
        Unfold = "unfold" "Unfold",
        Fade = "fade" "Fade",
        Off = "none" "None",
    }

    /// How the panel closes.
    Closing {
        #[default]
        Shrink = "shrink" "Shrink",
        Lift = "lift" "Slide up",
        Zoom = "zoom" "Zoom",
        Fold = "fold" "Fold",
        Fade = "fade" "Fade",
        Off = "none" "None",
    }

    /// How one page makes room for another.
    Turning {
        #[default]
        Slide = "slide" "Slide",
        Push = "push" "Push",
        Zoom = "zoom" "Zoom",
        Fade = "fade" "Fade",
        Off = "none" "None",
    }

    /// The shape at the top of the screen.
    Shape {
        #[default]
        Auto = "auto" "Automatic",
        Notch = "notch" "Notch",
        Island = "island" "Island",
    }

    /// Something small for the closed shape.
    Glance {
        #[default]
        Time = "time" "Time",
        Date = "date" "Date",
        Event = "event" "Next event",
        Battery = "battery" "Battery",
        Cpu = "cpu" "CPU",
        Memory = "memory" "Memory",
        Gpu = "gpu" "GPU",
        Temperature = "temperature" "Temperature",
        Load = "load" "Load",
        Network = "network" "Network",
        Disk = "disk" "Disk",
        DiskSpeed = "disk_speed" "Disk speed",
        Power = "power" "Power",
    }

    /// What opens the panel.
    OpenOn {
        #[default]
        Hover = "hover" "Pointing at it",
        Click = "click" "A click",
    }

    /// The pages of the panel.
    Page {
        #[default]
        Home = "home" "Home",
        Shelf = "shelf" "Shelf",
        Clipboard = "clipboard" "Clipboard",
        Launcher = "launcher" "Launcher",
        Calendar = "calendar" "Calendar",
        Notes = "notes" "Notes",
        Stats = "stats" "Stats",
        Timers = "timers" "Timers",
        Counters = "counters" "Counters",
        Translate = "translate" "Translate",
        Mirror = "mirror" "Mirror",
    }

    /// The outline of the mirror.
    MirrorShape {
        #[default]
        Wide = "wide" "All of the page",
        Photo = "photo" "A photo",
        Round = "round" "Round",
    }

    /// Where the icons of the pages are on a screen with a notch.
    PageIcons {
        #[default]
        Auto = "auto" "Automatic",
        Beside = "beside" "Beside the notch",
        Below = "below" "Below the notch",
    }

    /// The page the panel opens with.
    FirstPage {
        #[default]
        Last = "last" "The last one",
        First = "first" "The first one",
    }

    /// Where the launcher searches the web.
    Engine {
        #[default]
        Google = "google" "Google",
        DuckDuckGo = "duckduckgo" "DuckDuckGo",
        Bing = "bing" "Bing",
        Brave = "brave" "Brave",
        Ecosia = "ecosia" "Ecosia",
        Startpage = "startpage" "Startpage",
        Qwant = "qwant" "Qwant",
        Kagi = "kagi" "Kagi",
        Perplexity = "perplexity" "Perplexity",
        Wikipedia = "wikipedia" "Wikipedia",
        None = "none" "Nothing",
    }

    /// The shape of the artwork.
    ArtworkShape {
        #[default]
        Rounded = "rounded" "Rounded",
        Square = "square" "Square",
        Circle = "circle" "Circle",
    }

    /// The moving picture shown while something plays.
    Visualizer {
        #[default]
        Bars = "bars" "Bars",
        Mirror = "mirror" "Mirrored bars",
        Wave = "wave" "Wave",
        Dots = "dots" "Dots",
        Rings = "rings" "Rings",
        Off = "off" "None",
    }

    /// What takes the place of the player while nothing plays.
    Idle {
        #[default]
        Clock = "clock" "The time",
        Hands = "hands" "A clock with hands",
        Player = "player" "An empty player",
    }

    /// Where the colour of something in the player comes from.
    Tint {
        #[default]
        Accent = "accent" "Accent colour",
        Text = "text" "Text colour",
        Rainbow = "rainbow" "Rainbow",
    }

    /// How the position in a track is drawn.
    Progress {
        #[default]
        Bar = "bar" "Bar",
        Line = "line" "Thin line",
        Wave = "wave" "Wave",
        Blocks = "blocks" "Blocks",
    }

    /// The time shown at the end of the progress bar.
    EndTime {
        #[default]
        Remaining = "remaining" "Time left",
        Total = "total" "Length",
    }

    /// The day on which weeks begin.
    WeekStart {
        #[default]
        Auto = "auto" "As the system has it",
        Monday = "monday" "Monday",
        Saturday = "saturday" "Saturday",
        Sunday = "sunday" "Sunday",
    }

    /// How long copied things are kept.
    Keep {
        Session = "session" "Until Oriel quits",
        #[default]
        Boot = "boot" "Until the computer restarts",
        Forever = "forever" "Until deleted",
    }

    /// Something about the computer that can be measured.
    Metric {
        #[default]
        Cpu = "cpu" "CPU",
        Memory = "memory" "Memory",
        Disk = "disk" "Disk",
        DiskSpeed = "disk_speed" "Disk speed",
        Network = "network" "Network",
        Gpu = "gpu" "GPU",
        Battery = "battery" "Battery",
        Power = "power" "Power",
        Health = "health" "Battery health",
        Temperature = "temperature" "Temperature",
        Load = "load" "Load",
        Swap = "swap" "Swap",
        Traffic = "traffic" "Total traffic",
        Address = "address" "IP address",
        Uptime = "uptime" "Uptime",
    }

    /// How measurements are drawn on the home page.
    Gauge {
        #[default]
        Bars = "bars" "Bars",
        Rings = "rings" "Rings",
        Graphs = "graphs" "Graphs",
        Numbers = "numbers" "Numbers",
    }

    /// How measurements over time are drawn.
    Graph {
        #[default]
        Area = "area" "Filled curve",
        Line = "line" "Curve",
        Bars = "bars" "Bars",
        Dots = "dots" "Dots",
    }

    /// The unit of temperatures.
    Temperature {
        #[default]
        Celsius = "celsius" "Celsius",
        Fahrenheit = "fahrenheit" "Fahrenheit",
    }
}

impl Metric {
    /// Whether the battery says it, so that nothing has to be measured.
    pub fn is_of_battery(self) -> bool {
        matches!(self, Self::Battery | Self::Power | Self::Health)
    }
}

impl Glance {
    /// What has to be known for it.
    pub fn metric(self) -> Option<Metric> {
        match self {
            Self::Cpu => Some(Metric::Cpu),
            Self::Memory => Some(Metric::Memory),
            Self::Gpu => Some(Metric::Gpu),
            Self::Temperature => Some(Metric::Temperature),
            Self::Load => Some(Metric::Load),
            Self::Network => Some(Metric::Network),
            Self::Disk => Some(Metric::Disk),
            Self::DiskSpeed => Some(Metric::DiskSpeed),
            Self::Power => Some(Metric::Power),
            Self::Time | Self::Date | Self::Event | Self::Battery => None,
        }
    }
}

settings! {
    /// Starting Oriel, and what is the same everywhere.
    general: General, "General", "gear-six" {
        /// Start Oriel when you log in.
        launch_at_login: bool = false, "Open at login", Kind::Toggle;
        /// Show an icon with a menu in the menu bar or system tray. Without it, Oriel runs hidden.
        tray_icon: bool = false, "Menu bar icon", Kind::Toggle;
        /// How times are written.
        clock: Clock = Clock::default(), "Clock", Kind::Choice(Clock::OPTIONS);
        /// How dates are written.
        dates: Dates = Dates::default(), "Dates", Kind::Choice(Dates::OPTIONS);
        /// How numbers are written. You can always type them in any of these ways.
        numbers: Numbers = Numbers::default(), "Numbers", Kind::Choice(Numbers::OPTIONS);
        /// Give a light tap on trackpads that can when the panel opens.
        haptics: bool = true, "Haptic feedback", Kind::Toggle;
        /// Ask GitHub once a day for a newer Oriel, which puts a dot on the settings. Nothing about you is sent, and nothing is downloaded.
        look_for_updates: bool = false, "Daily update check", Kind::Toggle;
    }

    /// Colours, shapes, type and motion.
    appearance: Appearance, "Appearance", "paint-brush" {
        /// What is behind everything on the panel. Aurora is light in the colours of what is playing.
        background: Background = Background::default(),
            "Background", Kind::Choice(Background::OPTIONS);
        /// The colour of the panel, and the first colour of a gradient.
        background_color: String = "#000000".into(), "Background colour", Kind::Color;
        /// The colour a gradient ends with, and the light of aurora while nothing plays.
        gradient_color: String = "#2b1b54".into(), "Second colour", Kind::Color;
        /// The direction of the gradient. 180° goes from top to bottom.
        gradient_angle: f32 = 180.0, "Gradient direction", number(0.0, 360.0, 5.0, "°");
        /// How strongly aurora and blurred artwork colour the background.
        artwork_strength: f32 = 45.0, "Colour strength", percent(5.0, 100.0);
        /// How solid the open panel is. The screen shines through below 100%.
        opacity: f32 = 100.0, "Opacity", percent(30.0, 100.0);
        /// Where the accent colour comes from. Artwork picks one that suits what is playing.
        accent_from: Accent = Accent::default(), "Accent", Kind::Choice(Accent::OPTIONS);
        /// The accent colour while nothing plays. Once you change it, it is your own and always used.
        accent: String = "#7c9cff".into(), "Accent colour", Kind::Color;
        /// Radius of the bottom corners of the open panel.
        corner_radius: f32 = 26.0, "Corner radius", number(0.0, 48.0, 1.0, "pt");
        /// How gradually corners bend. 0% gives plain quarter circles.
        corner_smoothing: f32 = 60.0, "Corner smoothing", percent(0.0, 100.0);
        /// Size of the curves that join the panel to the edge of the screen.
        flare: f32 = 12.0, "Top curves", number(0.0, 28.0, 1.0, "pt");
        /// Visibility of the thin line around the open panel.
        border: f32 = 15.0, "Border", percent(0.0, 100.0);
        /// Darkness of the shadow below the open panel.
        shadow: f32 = 45.0, "Shadow", percent(0.0, 100.0);
        /// A glow in the accent colour around the open panel.
        glow: f32 = 0.0, "Glow", percent(0.0, 100.0);
        /// The typeface. Inter comes with Oriel, others have to be installed.
        font: String = String::new(), "Typeface", Kind::Font;
        /// Size of all text.
        font_size: f32 = 100.0, "Text size", percent(80.0, 140.0);
        /// How clearly grey text and hints stand out.
        contrast: f32 = 100.0, "Text contrast", percent(70.0, 250.0);
        /// How icons are drawn.
        icons: Icons = Icons::default(), "Icons", Kind::Choice(Icons::OPTIONS);
        /// Space between the edge of the panel and what is on it.
        padding: f32 = 18.0, "Padding", number(8.0, 32.0, 1.0, "pt");
        /// How things move. Off also saves a little energy.
        motion: Motion = Motion::default(), "Motion", Kind::Choice(Motion::OPTIONS);
        /// How fast things move.
        motion_speed: f32 = 100.0, "Motion speed", percent(40.0, 250.0);
        /// How the panel opens. It shows you as soon as you choose something.
        opening: Opening = Opening::default(), "Opening", Kind::Choice(Opening::OPTIONS);
        /// How the panel closes. It shows you as soon as you choose something.
        closing: Closing = Closing::default(), "Closing", Kind::Choice(Closing::OPTIONS);
        /// How one page makes room for another.
        turning: Turning = Turning::default(), "Changing pages", Kind::Choice(Turning::OPTIONS);
    }

    /// Where the panel is, how large it is and when it opens.
    panel: Panel, "Panel", "app-window" {
        /// The shape at the top of the screen. Automatic draws a notch, which hides behind a real one.
        shape: Shape = Shape::default(), "Shape", Kind::Choice(Shape::OPTIONS);
        /// The screen to be on. It can also go along to the one with the window you use.
        screen: String = String::new(), "Screen", Kind::Screen;
        /// Width of the open panel.
        width: f32 = 540.0, "Width", number(280.0, 900.0, 10.0, "pt");
        /// Height of the pages. Pages with lists show more rows.
        height: f32 = 100.0, "Height", percent(80.0, 180.0);
        /// Place along the top of screens without a notch. 50% is the middle.
        position: f32 = 50.0, "Position", percent(0.0, 100.0);
        /// Width of the closed shape on screens without a notch.
        idle_width: f32 = 190.0, "Closed width", number(40.0, 400.0, 5.0, "pt");
        /// Height of the closed shape on screens without a notch.
        idle_height: f32 = 30.0, "Closed height", number(16.0, 60.0, 1.0, "pt");
        /// Hide the closed shape while there is nothing but the time to show in it.
        hide_idle: bool = false, "Hide when idle", Kind::Toggle;
        /// Distance between an island and the top of the screen.
        gap: f32 = 6.0, "Island distance", number(0.0, 60.0, 1.0, "pt");
        /// Make the closed shape wider than the real notch.
        extra_width: f32 = 0.0, "Extra width", number(0.0, 60.0, 1.0, "pt");
        /// Make the closed shape taller than the real notch.
        extra_height: f32 = 0.0, "Extra height", number(0.0, 30.0, 1.0, "pt");
        /// What the closed shape shows at the left, besides music and timers.
        closed_left: Vec<Glance> = Vec::new(), "Left when closed", Kind::Order(Glance::OPTIONS);
        /// What the closed shape shows at the right.
        closed_right: Vec<Glance> = Vec::new(),
            "Right when closed", Kind::Order(Glance::OPTIONS);
        /// What opens the panel.
        open_on: OpenOn = OpenOn::default(), "Open with", Kind::Choice(OpenOn::OPTIONS);
        /// How long to point at the closed shape until it opens. A pointer that only passes does not open it.
        open_delay: u32 = 90, "Opening delay", number(0.0, 1500.0, 10.0, "ms");
        /// How long the panel stays open after the pointer left it.
        close_delay: u32 = 350, "Closing delay", number(0.0, 3000.0, 50.0, "ms");
        /// Stay out of the way of apps that fill the screen.
        hide_fullscreen: bool = true, "Hide in full screen", Kind::Toggle;
        /// The pages of the panel, in the order of their icons.
        pages: Vec<Page> = Page::ALL.to_vec(), "Pages", Kind::Order(Page::OPTIONS);
        /// Pages that come first and always keep their icon. A right click on an icon pins it, too.
        pinned: Vec<Page> = Vec::new(), "Pinned pages", Kind::Order(Page::OPTIONS);
        /// Where the icons are on a screen with a notch. There is room for more of them below it. Automatic puts them there when fewer than six fit beside it.
        icons: PageIcons = PageIcons::default(), "Page icons", Kind::Choice(PageIcons::OPTIONS);
        /// The page the panel opens with. What a shortcut shows does not stay.
        first_page: FirstPage = FirstPage::default(),
            "Opens with", Kind::Choice(FirstPage::OPTIONS);
        /// Swipe sideways to go to the next page.
        swipe: bool = true, "Swipe between pages", Kind::Toggle;
        /// Show the time at the top of the panel.
        show_clock: bool = false, "Show the time", Kind::Toggle;
        /// Show the charge of the battery at the top of the panel.
        show_battery: bool = true, "Show the battery", Kind::Toggle;
        /// Show the charge for a moment when the charger comes or goes.
        announce_power: bool = true, "Announce the charger", Kind::Toggle;
        /// Show the volume when it changes, and the name of the device when the sound moves to another one.
        announce_volume: bool = false, "Announce the volume", Kind::Toggle;
        /// Say so when only this much is left in the battery, in full screen as well.
        low_battery: u32 = 20, "Low battery", Kind::Number { min: 0.0, max: 50.0, step: 5.0, unit: "%", zero: "Off" };
        /// Say so once more when only this much is left.
        very_low_battery: u32 = 10, "Very low battery", Kind::Number { min: 0.0, max: 50.0, step: 5.0, unit: "%", zero: "Off" };
    }

    /// What is playing, whichever app it comes from.
    player: Player, "Player", "music-notes" {
        /// Show what is playing.
        enabled: bool = true, "Player", Kind::Toggle;
        /// What the home page shows while nothing plays.
        idle: Idle = Idle::default(), "When nothing plays", Kind::Choice(Idle::OPTIONS);
        /// Show the artwork beside the closed shape.
        closed_artwork: bool = true, "Artwork when closed", Kind::Toggle;
        /// Show the title beside the closed shape.
        closed_title: bool = false, "Title when closed", Kind::Toggle;
        /// The moving picture beside the closed shape. It follows the music only in time, not in sound.
        visualizer: Visualizer = Visualizer::default(),
            "Visualizer", Kind::Choice(Visualizer::OPTIONS);
        /// The same behind the player on the home page.
        home_visualizer: Visualizer = Visualizer::Off,
            "On the home page", Kind::Choice(Visualizer::OPTIONS);
        /// Colour of the visualizer.
        visualizer_tint: Tint = Tint::default(), "Visualizer colour", Kind::Choice(Tint::OPTIONS);
        /// How often the visualizer moves. Lower saves energy.
        visualizer_rate: u32 = 12, "Visualizer speed", number(4.0, 30.0, 1.0, "fps");
        /// Show the title for a moment when the track changes.
        announce: bool = true, "Announce tracks", Kind::Toggle;
        /// How long a new track is shown.
        announce_seconds: f32 = 2.5, "Announcement time", number(1.0, 10.0, 0.5, "s");
        /// The shape of the artwork.
        artwork_shape: ArtworkShape = ArtworkShape::default(),
            "Artwork shape", Kind::Choice(ArtworkShape::OPTIONS);
        /// Let the artwork light up what is around it.
        artwork_glow: f32 = 35.0, "Artwork glow", percent(0.0, 100.0);
        /// How the position in a track is drawn.
        progress: Progress = Progress::default(), "Progress", Kind::Choice(Progress::OPTIONS);
        /// Colour of the progress bar.
        progress_tint: Tint = Tint::Text, "Progress colour", Kind::Choice(Tint::OPTIONS);
        /// The time shown at the end of the progress bar.
        end_time: EndTime = EndTime::default(), "End time", Kind::Choice(EndTime::OPTIONS);
        /// Show buttons that jump back and forward in the track.
        seek_buttons: bool = false, "Jump buttons", Kind::Toggle;
        /// How far those buttons jump.
        seek_seconds: u32 = 10, "Jump by", number(5.0, 60.0, 5.0, "s");
        /// Move titles that are too long instead of cutting them off.
        scroll_titles: bool = true, "Scroll long titles", Kind::Toggle;
        /// Apps whose playback is not shown, by name.
        ignore_apps: Vec<String> = Vec::new(), "Ignored apps", Kind::List("Names, with commas");
    }

    /// Everything you copy.
    clipboard: Clipboard, "Clipboard", "clipboard-text" {
        /// Remember what you copy.
        enabled: bool = true, "Clipboard history", Kind::Toggle;
        /// How long copied things are kept.
        keep: Keep = Keep::default(), "Keep", Kind::Choice(Keep::OPTIONS);
        /// The most things to keep besides pinned ones. Older ones go once you leave the
        /// settings.
        limit: u32 = 0, "Limit", limit(10000.0, 50.0);
        /// Remember copied pictures.
        images: bool = true, "Pictures", Kind::Toggle;
        /// Remember copied files.
        files: bool = true, "Files", Kind::Toggle;
        /// Skip what password managers mark as secret.
        skip_secrets: bool = true, "Skip passwords", Kind::Toggle;
        /// Apps whose copies are not remembered, by name.
        ignore_apps: Vec<String> = Vec::new(), "Ignored apps", Kind::List("Names, with commas");
        /// List pinned things first.
        pinned_first: bool = true, "Pinned first", Kind::Toggle;
        /// Show which app something was copied from.
        show_source: bool = true, "Show the app", Kind::Toggle;
        /// Show for a moment what you just copied.
        announce: bool = false, "Announce copies", Kind::Toggle;
        /// Copy text without its formatting when you pick it from the history.
        plain_text: bool = false, "Plain text", Kind::Toggle;
    }

    /// What the computer is doing.
    stats: Stats, "Stats", "chart-line" {
        /// Measure what can be seen. Nothing is measured while the panel is closed, unless you put it on the closed shape.
        enabled: bool = true, "Stats", Kind::Toggle;
        /// Time between two measurements.
        interval: f32 = 2.0, "Interval", number(0.5, 30.0, 0.5, "s");
        /// Time between two measurements for the closed shape. More saves energy.
        closed_interval: f32 = 5.0, "Interval when closed", number(1.0, 60.0, 1.0, "s");
        /// Number of measurements in a graph.
        history: u32 = 60, "Graph length", number(20.0, 300.0, 10.0, "");
        /// What to show beside the player on the home page.
        home: Vec<Metric> = vec![Metric::Cpu, Metric::Memory, Metric::Disk],
            "On the home page", Kind::Order(Metric::OPTIONS);
        /// How it is drawn there.
        home_style: Gauge = Gauge::default(), "Home page style", Kind::Choice(Gauge::OPTIONS);
        /// What to show on the stats page.
        page: Vec<Metric> = Metric::ALL.to_vec(), "On the stats page", Kind::Order(Metric::OPTIONS);
        /// How graphs are drawn.
        graph: Graph = Graph::default(), "Graphs", Kind::Choice(Graph::OPTIONS);
        /// List the apps that use the most.
        processes: bool = true, "Busiest apps", Kind::Toggle;
        /// The unit of temperatures.
        temperature: Temperature = Temperature::default(),
            "Temperature", Kind::Choice(Temperature::OPTIONS);
        /// Use a warning colour above this share.
        warn_above: f32 = 85.0, "Warn above", percent(50.0, 100.0);
        /// Colour of the CPU.
        cpu_color: String = "#ff9f0a".into(), "CPU colour", Kind::Color;
        /// Colour of the memory.
        memory_color: String = "#3d9bff".into(), "Memory colour", Kind::Color;
        /// Colour of the disk.
        disk_color: String = "#bf5af2".into(), "Disk colour", Kind::Color;
        /// Colour of the network.
        network_color: String = "#30d158".into(), "Network colour", Kind::Color;
        /// Colour of the graphics processor.
        gpu_color: String = "#ff375f".into(), "GPU colour", Kind::Color;
    }

    /// Files you put aside for a while.
    shelf: Shelf, "Shelf", "tray" {
        /// Keep files on the shelf by dropping them on the panel.
        enabled: bool = true, "Shelf", Kind::Toggle;
        /// The most files to keep. The oldest one makes room for a new one.
        limit: u32 = 50, "Limit", number(1.0, 500.0, 1.0, "");
        /// Leave the files on the shelf when Oriel or the computer starts again.
        keep: bool = true, "Keep between starts", Kind::Toggle;
        /// Open the panel when you drag files to it.
        open_on_drag: bool = true, "Open for dragged files", Kind::Toggle;
        /// Take files off the shelf once they were shared or dragged out.
        clear_after_use: bool = false, "Clear after use", Kind::Toggle;
        /// Show the number of files beside the closed shape.
        badge: bool = true, "Show the number", Kind::Toggle;
    }

    /// Finding and opening applications, links and everything else by typing.
    launcher: Launcher, "Launcher", "rocket-launch" {
        /// Find applications by a few letters of their names.
        enabled: bool = true, "Launcher", Kind::Toggle;
        /// Start the launcher when you type while the panel is open.
        types: bool = true, "Just type", Kind::Toggle;
        /// Work out calculations such as 80 + 10%, and amounts such as 10 km in miles.
        calculate: bool = true, "Calculate and convert", Kind::Toggle;
        /// Where everything else is searched. It opens in your browser.
        engine: Engine = Engine::default(), "Search the web with", Kind::Choice(Engine::OPTIONS);
        /// Links with their names, such as Mail mail.example.org. With %s in a link, its name
        /// starts a search there.
        bookmarks: Vec<String> = Vec::new(), "Bookmarks", Kind::List("Name https://…, and more");
        /// Applications that always come first.
        pinned: Vec<String> = Vec::new(), "Pinned applications", Kind::List("Names, with commas");
        /// How large the icons of applications are.
        icons: f32 = 40.0, "Size of the icons", number(28.0, 64.0, 2.0, "pt");
        /// Write the names of applications below their icons.
        names: bool = true, "Show names", Kind::Toggle;
    }

    /// A month at a glance, and what happens on its days.
    calendar: Calendar, "Calendar", "calendar-blank" {
        /// Show a calendar on a page.
        enabled: bool = true, "Calendar", Kind::Toggle;
        /// Show the events of the calendar app that comes with macOS. The system asks you first.
        system: bool = false, "Calendar of this Mac", Kind::Toggle;
        /// Links to calendars, which most online calendars have in their settings, or files
        /// that end in .ics.
        links: Vec<String> = Vec::new(), "Calendar links", Kind::List("https://…, and more");
        /// How often links are read again.
        refresh: u32 = 30, "Read links every", number(5.0, 720.0, 5.0, "min");
        /// Say it before something begins. At 0, nothing is said.
        remind: u32 = 5, "Remind me before", number(0.0, 60.0, 1.0, "min");
        /// Play a sound with the reminder.
        sound: bool = false, "Sound", Kind::Toggle;
        /// The day on which weeks begin.
        week_start: WeekStart = WeekStart::default(),
            "Weeks begin on", Kind::Choice(WeekStart::OPTIONS);
        /// Show the numbers of the weeks in the year.
        week_numbers: bool = false, "Numbers of weeks", Kind::Toggle;
    }

    /// Notes, which are text files in a folder.
    notes: Notes, "Notes", "notepad" {
        /// Write things down on a page.
        enabled: bool = true, "Notes", Kind::Toggle;
        /// The folder they are in, such as ~/Documents/Notes. Empty for a folder of Oriel.
        folder: String = String::new(), "Folder", Kind::Text("One of its own");
        /// How large the text is.
        size: f32 = 13.0, "Size of the text", number(10.0, 22.0, 1.0, "pt");
        /// Show what Markdown stands for, such as `#`, `- [ ]` and `**`. The files stay plain
        /// text.
        marks: bool = true, "Show Markdown", Kind::Toggle;
        /// Show how many words a note has.
        words: bool = true, "Count words", Kind::Toggle;
    }

    /// Counting down, counting up, and working in rounds.
    timers: Timers, "Timers", "timer" {
        /// Keep countdowns, a stopwatch and rounds of work on a page.
        enabled: bool = true, "Timers", Kind::Toggle;
        /// The countdowns that start with one click, such as 5 min or Tea 4 min.
        quick: Vec<String> = ["1 min", "3 min", "5 min", "10 min", "15 min", "20 min", "30 min", "1 h"]
            .map(String::from).to_vec(), "Quick countdowns", Kind::List("5 min, 1 h 30 min");
        /// Show what is left of the next one beside the closed shape.
        closed: bool = true, "Show the time left", Kind::Toggle;
        /// Play a sound when a countdown, a round or a break is over.
        sound: bool = true, "Sound", Kind::Toggle;
        /// How long a round of work is.
        work: u32 = 25, "Work", number(1.0, 120.0, 1.0, "min");
        /// How long the break after a round is.
        pause: u32 = 5, "Short break", number(1.0, 60.0, 1.0, "min");
        /// How long the break after several rounds is.
        long_pause: u32 = 15, "Long break", number(1.0, 90.0, 1.0, "min");
        /// How many rounds there are until a long break.
        rounds: u32 = 4, "Rounds", number(1.0, 8.0, 1.0, "");
        /// Start the next round or break right away. Otherwise it waits for a click.
        goes_on: bool = true, "Go on by itself", Kind::Toggle;
    }

    /// Counting things such as glasses of water, and the days until something.
    counters: Counters, "Counters", "target" {
        /// Keep counters and dates on a page.
        enabled: bool = true, "Counters", Kind::Toggle;
        /// When counters begin with 0 again. Until then, the night belongs to the day before.
        new_day: u32 = 0, "A new day begins at", Kind::Number { min: 0.0, max: 6.0, step: 1.0, unit: "am", zero: "Midnight" };
        /// Say how much is left of a goal when nothing was counted for so long.
        remind: u32 = 0, "Remind me after", Kind::Number { min: 0.0, max: 6.0, step: 1.0, unit: "h", zero: "Never" };
    }

    /// Text in other languages. On macOS, nothing has to leave the computer for it.
    translate: Translate, "Translate", "translate" {
        /// Translate text on a page.
        enabled: bool = true, "Translate", Kind::Toggle;
        /// The language that text is translated into.
        to: String = translate::AUTO.into(), "Translate into", Kind::Choice(translate::OR_OWN);
        /// What text is translated into if it is in the first language already.
        second: String = translate::AUTO.into(), "Otherwise into", Kind::Choice(translate::OR_OTHER);
        /// The address of a server with LibreTranslate that translates instead of macOS. Everything on the page is sent to it.
        server: String = String::new(), "Server", Kind::Text("translate.example.org");
        /// The key for the server, if it wants one.
        key: String = String::new(), "Key for the server", Kind::Text("None");
        /// How large the text is. Long texts are a bit smaller.
        size: f32 = 15.0, "Size of the text", number(10.0, 24.0, 1.0, "pt");
    }

    /// Yourself, as the camera sees you.
    mirror: Mirror, "Mirror", "webcam" {
        /// Look at yourself on a page. The camera is only on while you do.
        enabled: bool = true, "Mirror", Kind::Toggle;
        /// Turn the camera on when the page opens. Otherwise, it waits for a click.
        starts: bool = false, "Turn on by itself", Kind::Toggle;
        /// Show you as mirrors do. Otherwise, you look as you do to others.
        flipped: bool = true, "Swap left and right", Kind::Toggle;
        /// The outline of the picture.
        shape: MirrorShape = MirrorShape::default(),
            "Shape", Kind::Choice(MirrorShape::OPTIONS);
        /// How close you are.
        zoom: f32 = 1.0, "Closer", number(1.0, 3.0, 0.1, "x");
        /// The name of the camera, if there are several. Empty for the one that the system suggests.
        camera: String = String::new(), "Camera", Kind::Text("The usual one");
    }

    /// Keys that work in every app.
    shortcuts: Shortcuts, "Shortcuts", "keyboard" {
        /// Open or close the panel. What you type then finds apps, or calculates.
        toggle: String = TOGGLE.here().into(), "Open the panel", Kind::Shortcut;
        /// Open the clipboard history.
        clipboard: String = CLIPBOARD.here().into(), "Open the clipboard", Kind::Shortcut;
        /// Open the launcher.
        launcher: String = String::new(), "Open the launcher", Kind::Shortcut;
        /// Translate what was copied last.
        translate: String = String::new(), "Translate copied text", Kind::Shortcut;
        /// Open the notes.
        notes: String = String::new(), "Open the notes", Kind::Shortcut;
        /// Open the calendar.
        calendar: String = String::new(), "Open the calendar", Kind::Shortcut;
        /// Open the timers.
        timers: String = String::new(), "Open the timers", Kind::Shortcut;
        /// Open the counters.
        counters: String = String::new(), "Open the counters", Kind::Shortcut;
        /// Open the shelf.
        shelf: String = String::new(), "Open the shelf", Kind::Shortcut;
        /// Open the stats.
        stats: String = String::new(), "Open the stats", Kind::Shortcut;
        /// Open the mirror.
        mirror: String = String::new(), "Open the mirror", Kind::Shortcut;
        /// Hide Oriel, or show it again.
        hide: String = String::new(), "Hide Oriel", Kind::Shortcut;
        /// Play or pause.
        play_pause: String = String::new(), "Play or pause", Kind::Shortcut;
        /// Go to the next track.
        next: String = String::new(), "Next track", Kind::Shortcut;
        /// Go to the previous track.
        previous: String = String::new(), "Previous track", Kind::Shortcut;
    }
}

/// The settings reference in `docs/settings.md`.
pub fn reference() -> String {
    let mut text = String::from(
        "# Settings\n\n\
         <!-- Written by `cargo xtask docs` from crates/oriel-core/src/settings.rs. -->\n\n\
         Change these on the settings page, with `oriel set KEY VALUE`, or in the settings\n\
         file while Oriel is not running. `oriel path settings` prints where that file is.\n\
         It has only what you changed. A value that is missing or wrong in it gets its default.\n",
    );
    for section in SECTIONS {
        text += &format!("\n## {}\n\n{}\n\n", section.title, section.about);
        if section.id == "appearance" {
            let names: Vec<_> = THEMES.iter().map(|theme| theme.name).collect();
            let names = names.join(", ");
            text += &format!("Themes set several of these at once: {names}.\n\n");
        }
        const COLUMNS: &str = "| Setting | Key | Default | Values |\n| --- | --- | --- | --- |\n";
        text += COLUMNS;
        for entry in section.entries {
            if let Some(heading) = entry.heading() {
                text += &format!("\n### {heading}\n\n{COLUMNS}");
            }
            let names = |options: &[(&str, &str)]| {
                let values = options
                    .iter()
                    .map(|(value, label)| format!("`{value}` ({label})"));
                values.collect::<Vec<_>>().join(", ")
            };
            let values = match entry.kind {
                Kind::Toggle => "`on`, `off`".into(),
                Kind::Number {
                    min,
                    max,
                    unit,
                    zero,
                    ..
                } => {
                    let least = if zero.is_empty() {
                        min.to_string()
                    } else {
                        format!("{min} ({})", zero.to_lowercase())
                    };
                    format!("{least} to {}", quantity(max, unit))
                }
                Kind::Choice(options) => names(options),
                Kind::Order(options) => format!("any of {}", names(options)),
                Kind::Color => "a colour such as `#7c9cff` or `orange`".into(),
                Kind::Text(_) => "text".into(),
                Kind::List(_) => "texts separated by commas".into(),
                Kind::Font => "an installed font family".into(),
                Kind::Screen => {
                    format!("the name of a screen, or `{WORKED_ON}` ({WORKED_ON_NAME})")
                }
                Kind::Shortcut => "keys such as `Ctrl+Shift+F5`".into(),
            };
            let (label, help) = (entry.label, entry.help);
            let place = if entry.needs_mac() {
                " Only on macOS."
            } else {
                ""
            };
            // The same file is for every system.
            let default = match Usual::of(entry.key) {
                Some(Usual { mac, other }) => format!("{mac} on a Mac, {other} elsewhere"),
                None => entry.show(&entry.default()),
            };
            text += &format!(
                "| **{label}**<br>{help}{place} | `{}` | {default} | {values} |\n",
                entry.key
            );
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_line_up_with_their_names() {
        for (metric, (value, label)) in Metric::ALL.iter().zip(Metric::OPTIONS) {
            assert_eq!(serde_json::to_value(metric).unwrap(), *value);
            assert_eq!(metric.label(), *label);
        }
    }

    #[test]
    fn every_default_is_accepted_as_it_is() {
        for entry in entries() {
            let value = entry.default();
            assert!(!value.is_null(), "{} has no value", entry.key);
            let accepted = entry
                .accept(&value)
                .unwrap_or_else(|| panic!("{}", entry.key));
            let same = match (accepted.as_f64(), value.as_f64()) {
                (Some(accepted), Some(value)) => (accepted - value).abs() < 1e-4,
                _ => accepted == value,
            };
            assert!(same, "{}: {value} became {accepted}", entry.key);
        }
    }

    #[test]
    fn all_values_can_be_read_at_once() {
        let mut settings = Settings::default();
        settings.set("shelf.limit", &json!(7));
        let values = settings.values();
        assert_eq!(values.get("shelf.limit"), Some(&json!(7)));
        assert_eq!(values.get("shelf.nothing"), None);
        assert_eq!(values.get("shelf"), None);
        let default = Settings::defaults().get("shelf.limit");
        assert_eq!(default, settings_entry("shelf.limit").as_ref());
    }

    fn settings_entry(key: &str) -> Option<Value> {
        entry(key).map(|entry| entry.default())
    }

    #[test]
    fn settings_are_found_by_what_they_do() {
        let keys = |query| -> Vec<_> {
            let found = search(query).into_iter();
            found
                .flat_map(|(_, entries)| entries)
                .map(|entry| entry.key)
                .collect()
        };
        assert_eq!(keys("cpu colour"), ["stats.cpu_color"]);
        assert!(keys("Shelf").iter().all(|key| !key.is_empty()));
        assert!(keys("shelf").contains(&"shelf.limit"), "the section counts");
        assert!(keys("no such thing").is_empty());
    }

    #[test]
    fn a_setting_is_called_what_people_know_on_their_system() {
        let icon = entry("general.tray_icon").unwrap();
        let mac = cfg!(target_os = "macos");
        assert_eq!(icon.name(), if mac { "Menu bar icon" } else { "Tray icon" });
        assert_eq!(entry("panel.width").unwrap().name(), "Width");
    }

    #[test]
    fn what_only_macs_have_is_only_shown_there() {
        let shown: usize = search("").iter().map(|(_, entries)| entries.len()).sum();
        let left_out = if cfg!(target_os = "macos") { 0 } else { 4 };
        assert_eq!(shown, entries().count() - left_out);
        assert_eq!(search("haptic").is_empty(), left_out > 0);
    }

    #[test]
    fn every_setting_is_described() {
        for section in SECTIONS {
            assert!(section.about.ends_with('.'), "{}", section.id);
            for entry in section.entries {
                assert!(entry.key.starts_with(section.id), "{}", entry.key);
                assert!(entry.help.ends_with('.'), "{}", entry.key);
                assert!(entry.label.len() <= 24, "{} is too long", entry.label);
            }
        }
        assert_eq!(entries().count(), Settings::default().leaves());
    }

    impl Settings {
        fn leaves(&self) -> usize {
            let all = serde_json::to_value(self).unwrap();
            let sections = all.as_object().unwrap().values();
            sections
                .map(|section| section.as_object().unwrap().len())
                .sum()
        }
    }

    #[test]
    fn settings_can_be_changed_by_key() {
        let mut settings = Settings::default();
        assert!(settings.set("appearance.accent", &json!("#FF0000")));
        assert_eq!(settings.appearance.accent, "#ff0000");
        assert!(settings.set("panel.shape", &json!("island")));
        assert_eq!(settings.panel.shape, Shape::Island);
        assert!(settings.set("shortcuts.hide", &json!("shift + cmdorctrl + h")));
        assert_eq!(settings.shortcuts.hide, "CmdOrCtrl+Shift+H");
        assert!(settings.set("shortcuts.hide", &json!(" ")));
        assert_eq!(settings.shortcuts.hide, "");
        assert!(settings.set("stats.home", &json!(["disk", "cpu", "disk", "moon"])));
        assert_eq!(settings.stats.home, [Metric::Disk, Metric::Cpu]);
        assert_eq!(settings.get("panel.shape"), Some(json!("island")));
    }

    #[test]
    fn values_that_make_no_sense_change_nothing() {
        let mut settings = Settings::default();
        for (key, value) in [
            ("appearance.accent", json!("red")),
            ("appearance.accent", json!("#12345")),
            ("panel.shape", json!("triangle")),
            ("panel.width", json!("wide")),
            ("shortcuts.toggle", json!("Shift+Something")),
            ("general.tray_icon", json!(1)),
            ("general.nothing", json!(true)),
            ("nothing", json!(true)),
        ] {
            assert!(!settings.set(key, &value), "{key} = {value}");
        }
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn numbers_are_moved_into_their_range() {
        let mut settings = Settings::default();
        assert!(settings.set("panel.width", &json!(99999)));
        assert_eq!(settings.panel.width, 900.0);
        assert!(settings.set("panel.open_delay", &json!(-5.4)));
        assert_eq!(settings.panel.open_delay, 0);
        assert!(settings.set("panel.open_delay", &json!(250.4)));
        assert_eq!(settings.panel.open_delay, 250);
    }

    #[test]
    fn a_file_with_mistakes_keeps_what_is_right() {
        let settings = Settings::from_json(
            r#"{"panel": {"width": 700, "shape": 3, "unknown": 1}, "player": 5, "other": {},
                "clipboard": {"ignore_apps": ["  1Password ", ""]}}"#,
        )
        .unwrap();
        assert_eq!(settings.panel.width, 700.0);
        assert_eq!(settings.panel.shape, Shape::Auto);
        assert_eq!(settings.player, Player::default());
        assert_eq!(settings.clipboard.ignore_apps, ["1Password"]);
        assert_eq!(Settings::from_json("[]"), Ok(Settings::default()));
    }

    #[test]
    fn a_file_that_makes_no_sense_is_not_taken_for_defaults() {
        let missing_comma = "{\"panel\": {\"width\": 700 \"height\": 90}}";
        let error = Settings::from_json(missing_comma).unwrap_err();
        assert!(error.contains("line 1 column 25"), "{error}");
        assert!(Settings::from_json("").is_err());
        let marked = "\u{feff}{\"panel\": {\"width\": 700}}";
        assert_eq!(Settings::from_json(marked).unwrap().panel.width, 700.0);
    }

    #[test]
    fn files_can_be_read_back() {
        let mut settings = Settings::default();
        settings.player.ignore_apps = vec!["Safari".into()];
        settings.panel.pages = vec![Page::Stats, Page::Home];
        settings.player.announce_seconds = 4.5;
        assert_eq!(Settings::from_json(&settings.to_json()), Ok(settings));
    }

    #[test]
    fn files_have_what_was_changed_and_nothing_else() {
        let version = env!("CARGO_PKG_VERSION");
        let read =
            |settings: &Settings| -> Value { serde_json::from_str(&settings.to_json()).unwrap() };
        let mut settings = Settings::default();
        assert_eq!(read(&settings), json!({ "version": version }));
        settings.panel.width = 700.0;
        settings.shortcuts.next = "Ctrl+Right".into();
        assert_eq!(
            read(&settings),
            json!({
                "version": version,
                "panel": { "width": 700.0 },
                "shortcuts": { "next": "Ctrl+Right" },
            })
        );
        settings.panel.width = Settings::default().panel.width;
        settings.shortcuts.next.clear();
        assert_eq!(read(&settings), json!({ "version": version }));
    }

    #[test]
    fn the_icon_is_only_there_for_those_who_want_it() {
        let icon = |file: &Value| {
            let settings = Settings::from_json(&file.to_string());
            settings.unwrap().general.tray_icon
        };
        assert!(!icon(&json!({})));
        assert!(icon(&json!({ "general": { "tray_icon": true } })));
        // The first versions wrote that it is on, though nobody had asked for it.
        let mut file = serde_json::to_value(Settings::default()).unwrap();
        file["general"]["tray_icon"] = json!(true);
        assert!(!icon(&file));
    }

    #[test]
    fn everybody_gets_the_new_shortcuts_but_those_who_chose_some() {
        let keys = |file: &Value| {
            let shortcuts = Settings::from_json(&file.to_string()).unwrap().shortcuts;
            [shortcuts.toggle, shortcuts.clipboard]
        };
        let usual = [TOGGLE.here(), CLIPBOARD.here()];
        assert_eq!(keys(&json!({})), usual);
        // The first versions wrote what nobody had chosen, too.
        let mut file = serde_json::to_value(Settings::default()).unwrap();
        file["shortcuts"]["toggle"] = json!("CmdOrCtrl+Shift+Space");
        file["shortcuts"]["clipboard"] = json!("CmdOrCtrl+Shift+V");
        assert_eq!(keys(&file), usual);
        file["shortcuts"]["toggle"] = json!("Alt+Space");
        file["shortcuts"]["clipboard"] = json!("");
        assert_eq!(keys(&file), ["Alt+Space", ""]);
        // Later ones only wrote what somebody had.
        let chosen =
            json!({ "version": "0.2.2", "shortcuts": { "toggle": "CmdOrCtrl+Shift+Space" } });
        assert_eq!(keys(&chosen), ["CmdOrCtrl+Shift+Space", usual[1]]);
    }

    #[test]
    fn the_usual_shortcuts_are_written_the_way_they_are_recorded() {
        for usual in [TOGGLE, CLIPBOARD] {
            for keys in [usual.mac, usual.other] {
                let chord = Chord::parse(keys).unwrap();
                assert!(chord.works_everywhere(), "{keys}");
            }
            assert_eq!(
                Chord::parse(usual.here()).unwrap().to_string(),
                usual.here()
            );
        }
        let typed = Chord::parse(TOGGLE.other).unwrap();
        assert!(
            !(typed.control && typed.alt),
            "that types letters on Windows"
        );
    }

    #[test]
    fn the_first_version_gets_the_page_that_is_new() {
        let pages = |file: &Value| Settings::from_json(&file.to_string()).unwrap().panel.pages;
        // It wrote everything there was.
        let mut file = serde_json::to_value(Settings::default()).unwrap();
        file.as_object_mut().unwrap().remove("mirror");
        file["panel"]["pages"]
            .as_array_mut()
            .unwrap()
            .retain(|page| page != "mirror");
        assert_eq!(pages(&file), Page::ALL);
        file["panel"]["pages"].as_array_mut().unwrap().reverse();
        let mine = pages(&file);
        assert_eq!((mine[0], mine[10]), (Page::Translate, Page::Mirror));
        // Somebody who wants few pages does not want one more.
        file["panel"]["pages"] = json!(["home", "stats"]);
        assert_eq!(pages(&file), [Page::Home, Page::Stats]);
    }

    #[test]
    fn a_page_that_was_taken_out_does_not_come_back() {
        let mut settings = Settings::default();
        settings.panel.pages.retain(|page| *page != Page::Mirror);
        settings.general.launch_at_login = true;
        let again = Settings::from_json(&settings.to_json()).unwrap();
        assert_eq!(again.panel.pages, settings.panel.pages);
        // The second version wrote everything as well, but knew the page.
        let whole = serde_json::to_string(&settings).unwrap();
        let again = Settings::from_json(&whole).unwrap();
        assert_eq!(again.panel.pages, settings.panel.pages);
        // So do people who write the file themselves.
        let by_hand = json!({ "panel": { "pages": settings.panel.pages } });
        let again = Settings::from_json(&by_hand.to_string()).unwrap();
        assert_eq!(again.panel.pages, settings.panel.pages);
    }

    #[test]
    fn values_can_be_typed() {
        let parse = |key: &str, text: &str| entry(key).unwrap().parse(text);
        assert_eq!(parse("general.tray_icon", "Yes"), Some(json!(true)));
        assert_eq!(parse("general.tray_icon", "off"), Some(json!(false)));
        assert_eq!(parse("general.tray_icon", "maybe"), None);
        assert_eq!(parse("panel.width", " 600 pt"), Some(json!(600.0)));
        assert_eq!(parse("panel.width", "wide"), None);
        assert_eq!(parse("panel.width", ""), None);
        assert_eq!(parse("panel.width", "900"), Some(json!(900.0)));
        assert_eq!(parse("panel.width", "901"), None);
        assert_eq!(parse("panel.width", "-600"), None);
        assert_eq!(parse("panel.width", "NaN"), None);
        assert_eq!(parse("panel.open_delay", "250"), Some(json!(250)));
        assert_eq!(parse("panel.open_delay", "250.4"), None);
        assert_eq!(parse("clipboard.limit", "no limit"), Some(json!(0)));
        assert_eq!(parse("panel.shape", "Island"), Some(json!("island")));
        assert_eq!(
            parse("panel.screen", "where I work"),
            Some(json!(WORKED_ON))
        );
        assert_eq!(
            parse("panel.screen", "DELL U2720Q"),
            Some(json!("DELL U2720Q"))
        );
        assert_eq!(parse("stats.home", "GPU, cpu"), Some(json!(["gpu", "cpu"])));
        assert_eq!(parse("stats.home", "gpu, moon"), None);
        assert_eq!(
            parse("player.ignore_apps", "Safari,, Chrome"),
            Some(json!(["Safari", "Chrome"]))
        );
    }

    #[test]
    fn colours_can_be_typed_in_many_ways() {
        let accent = entry("appearance.accent").unwrap();
        for (text, color) in [
            ("#ABCDEF", "#abcdef"),
            ("ffaa00", "#ffaa00"),
            (" #fa0 ", "#ffaa00"),
            ("123", "#112233"),
            ("#ff9f0a80", "#ff9f0a"),
            ("rgb(255, 170, 0)", "#ffaa00"),
            ("RGB(100%, 0%, 0%)", "#ff0000"),
            ("hsl(120, 100%, 50%)", "#00ff00"),
            ("Orange", "#ff9f0a"),
            ("grey", "#8e8e93"),
        ] {
            assert_eq!(accent.parse(text), Some(json!(color)), "{text}");
        }
        for text in [
            "", "#", "ff", "#ffaa", "#ffaa0", "#ffaa000", "##ffaa00", "#orange", "rgb(1, 2",
            "#é12", "ggg", "orang",
        ] {
            assert_eq!(accent.parse(text), None, "{text}");
        }
        for (name, color) in COLORS {
            assert!(is_color(color), "{name}");
        }
    }

    #[test]
    fn values_can_be_read() {
        let show = |key: &str, value: Value| entry(key).unwrap().show(&value);
        assert_eq!(show("general.tray_icon", json!(true)), "On");
        assert_eq!(show("panel.width", json!(540.0)), "540 pt");
        assert_eq!(show("player.announce_seconds", json!(2.5)), "2.5 s");
        assert_eq!(show("stats.interval", json!(2.0)), "2 s");
        assert_eq!(show("appearance.opacity", json!(80)), "80%");
        assert_eq!(show("clipboard.limit", json!(0)), "No limit");
        assert_eq!(show("clipboard.limit", json!(50)), "50");
        assert_eq!(
            show("clipboard.keep", json!("boot")),
            "Until the computer restarts"
        );
        assert_eq!(show("stats.home", json!(["cpu", "gpu"])), "CPU, GPU");
        assert_eq!(show("player.ignore_apps", json!([])), "None");
        assert_eq!(show("appearance.font", json!("")), "Inter");
        assert_eq!(show("panel.screen", json!(WORKED_ON)), "Where I work");
    }

    #[test]
    fn settings_for_a_notch_are_apart_from_those_for_other_screens() {
        let panel = SECTIONS.iter().find(|section| section.id == "panel");
        let entries = panel.expect("there is one").entries;
        let group = |heading: &str| -> Vec<&str> {
            let from = |entry: &&Entry| entry.heading() != Some(heading);
            let mut group = entries.iter().skip_while(from);
            let first = group.next().into_iter();
            let others = group.take_while(|entry| entry.heading().is_none());
            first.chain(others).map(|entry| entry.label).collect()
        };
        assert_eq!(
            group("Without a notch"),
            [
                "Position",
                "Closed width",
                "Closed height",
                "Hide when idle",
                "Island distance"
            ]
        );
        assert_eq!(group("Around the notch"), ["Extra width", "Extra height"]);
    }

    #[test]
    fn the_reference_is_up_to_date() {
        let file = include_str!("../../../docs/settings.md").replace("\r\n", "\n");
        assert!(
            file == reference(),
            "run `cargo xtask docs` and commit docs/settings.md"
        );
    }
}
