//! Everything people can change, declared in one table.
//!
//! The table at the end of this file gives every setting its type, its default,
//! a name, an explanation and the values it can have.

use serde::{Deserialize, Serialize};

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
    },
    /// One of several options: what is stored, and its name for people.
    Choice(&'static [(&'static str, &'static str)]),
    /// Some of several options, in any order.
    Order(&'static [(&'static str, &'static str)]),
    /// A colour such as `#ff9f0a`.
    Color,
    /// Any text.
    Text,
    /// Any number of texts.
    List,
    /// The name of an installed font family. Empty for Inter.
    Font,
    /// The name of a screen. Empty for the main one.
    Screen,
    /// Keys pressed together, such as `Ctrl+Shift+V`. Empty for none.
    Shortcut,
}

/// One setting.
#[derive(Clone, Copy, Debug)]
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
    }
}

/// A number of percent, in steps of five.
const fn percent(min: f64, max: f64) -> Kind {
    number(min, max, 5.0, "%")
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
            about: concat!($($about),+),
            entries: &[$(Entry {
                key: concat!(stringify!($section), ".", stringify!($name)),
                label: $label,
                help: concat!($($help),+),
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

    /// What is behind everything on the panel.
    Background {
        Solid = "solid" "One colour",
        Gradient = "gradient" "Gradient",
        #[default]
        Artwork = "artwork" "Artwork",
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

    /// The shape at the top of the screen.
    Shape {
        #[default]
        Auto = "auto" "Automatic",
        Notch = "notch" "Notch",
        Island = "island" "Island",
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
        Stats = "stats" "Stats",
    }

    /// The page the panel opens with.
    FirstPage {
        #[default]
        Last = "last" "The last one",
        First = "first" "The first one",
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
        Network = "network" "Network",
        Gpu = "gpu" "GPU",
        Battery = "battery" "Battery",
        Temperature = "temperature" "Temperature",
        Swap = "swap" "Swap",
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

settings! {
    /// Starting Oriel, and what is the same everywhere.
    general: General, "General", "gear-six" {
        /// Start Oriel when you log in.
        launch_at_login: bool = false, "Open at login", Kind::Toggle;
        /// Show an icon in the menu bar or system tray.
        tray_icon: bool = true, "Menu bar icon", Kind::Toggle;
        /// How times are written.
        clock: Clock = Clock::default(), "Clock", Kind::Choice(Clock::OPTIONS);
        /// Give a light tap on trackpads that can when the panel opens.
        haptics: bool = true, "Haptic feedback", Kind::Toggle;
    }

    /// Colours, shapes, type and motion.
    appearance: Appearance, "Appearance", "paint-brush" {
        /// What is behind everything on the panel. Artwork uses the colours of what is playing.
        background: Background = Background::default(),
            "Background", Kind::Choice(Background::OPTIONS);
        /// The colour of the panel, and the first colour of a gradient.
        background_color: String = "#000000".into(), "Background colour", Kind::Color;
        /// The colour a gradient ends with.
        gradient_color: String = "#2b1b54".into(), "Second colour", Kind::Color;
        /// The direction of the gradient. 180° goes from top to bottom.
        gradient_angle: f32 = 180.0, "Gradient direction", number(0.0, 360.0, 5.0, "°");
        /// How strongly the artwork colours the background.
        artwork_strength: f32 = 45.0, "Artwork strength", percent(5.0, 100.0);
        /// How solid the open panel is. The screen shines through below 100%.
        opacity: f32 = 100.0, "Opacity", percent(30.0, 100.0);
        /// Where the accent colour comes from. Artwork picks one that suits what is playing.
        accent_from: Accent = Accent::default(), "Accent", Kind::Choice(Accent::OPTIONS);
        /// The accent colour when nothing is playing, or always if you chose your own.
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
        /// How icons are drawn.
        icons: Icons = Icons::default(), "Icons", Kind::Choice(Icons::OPTIONS);
        /// Space between the edge of the panel and what is on it.
        padding: f32 = 18.0, "Padding", number(8.0, 32.0, 1.0, "pt");
        /// How things move. Off also saves a little energy.
        motion: Motion = Motion::default(), "Motion", Kind::Choice(Motion::OPTIONS);
        /// How fast things move.
        motion_speed: f32 = 100.0, "Motion speed", percent(40.0, 250.0);
    }

    /// Where the panel is, how large it is and when it opens.
    panel: Panel, "Panel", "app-window" {
        /// The shape at the top of the screen. Automatic draws a notch, which hides behind a real one.
        shape: Shape = Shape::default(), "Shape", Kind::Choice(Shape::OPTIONS);
        /// The screen to be on. Empty for the main one.
        screen: String = String::new(), "Screen", Kind::Screen;
        /// Place along the top of screens without a notch. 50% is the middle.
        position: f32 = 50.0, "Position", percent(0.0, 100.0);
        /// Width of the open panel.
        width: f32 = 540.0, "Width", number(400.0, 900.0, 10.0, "pt");
        /// Height of the pages. Pages with lists show more rows.
        height: f32 = 100.0, "Height", percent(80.0, 180.0);
        /// Width of the closed shape on screens without a notch.
        idle_width: f32 = 190.0, "Closed width", number(80.0, 400.0, 5.0, "pt");
        /// Height of the closed shape on screens without a notch.
        idle_height: f32 = 30.0, "Closed height", number(16.0, 60.0, 1.0, "pt");
        /// Distance between an island and the top of the screen.
        gap: f32 = 6.0, "Island distance", number(0.0, 60.0, 1.0, "pt");
        /// Make the closed shape wider than the real notch.
        extra_width: f32 = 0.0, "Extra width", number(0.0, 60.0, 1.0, "pt");
        /// Make the closed shape taller than the real notch.
        extra_height: f32 = 0.0, "Extra height", number(0.0, 30.0, 1.0, "pt");
        /// What opens the panel.
        open_on: OpenOn = OpenOn::default(), "Open with", Kind::Choice(OpenOn::OPTIONS);
        /// How long to point at the closed shape until it opens.
        open_delay: u32 = 90, "Opening delay", number(0.0, 1500.0, 10.0, "ms");
        /// How long the panel stays open after the pointer left it.
        close_delay: u32 = 350, "Closing delay", number(0.0, 3000.0, 50.0, "ms");
        /// Hide the closed shape while there is nothing to show in it.
        hide_idle: bool = false, "Hide when idle", Kind::Toggle;
        /// Stay out of the way of apps that fill the screen.
        hide_fullscreen: bool = true, "Hide in full screen", Kind::Toggle;
        /// The pages of the panel, in the order of their icons.
        pages: Vec<Page> = Page::ALL.to_vec(), "Pages", Kind::Order(Page::OPTIONS);
        /// The page the panel opens with.
        first_page: FirstPage = FirstPage::default(),
            "Opens with", Kind::Choice(FirstPage::OPTIONS);
        /// Swipe sideways to go to the next page.
        swipe: bool = true, "Swipe between pages", Kind::Toggle;
        /// Show the time at the top of the panel.
        show_clock: bool = false, "Show the time", Kind::Toggle;
        /// Show the charge of the battery at the top of the panel.
        show_battery: bool = true, "Show the battery", Kind::Toggle;
    }

    /// What is playing, whichever app it comes from.
    player: Player, "Player", "music-notes" {
        /// Show what is playing.
        enabled: bool = true, "Player", Kind::Toggle;
        /// Show the artwork beside the closed shape.
        closed_artwork: bool = true, "Artwork when closed", Kind::Toggle;
        /// Show the title beside the closed shape.
        closed_title: bool = false, "Title when closed", Kind::Toggle;
        /// The moving picture beside the closed shape. It follows the music only in time, not in sound.
        visualizer: Visualizer = Visualizer::default(),
            "Visualizer", Kind::Choice(Visualizer::OPTIONS);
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
        ignore_apps: Vec<String> = Vec::new(), "Ignored apps", Kind::List;
    }

    /// Everything you copy.
    clipboard: Clipboard, "Clipboard", "clipboard-text" {
        /// Remember what you copy.
        enabled: bool = true, "Clipboard history", Kind::Toggle;
        /// How long copied things are kept.
        keep: Keep = Keep::default(), "Keep", Kind::Choice(Keep::OPTIONS);
        /// The most things to keep besides pinned ones. 0 keeps all of them.
        limit: u32 = 0, "Limit", number(0.0, 10000.0, 50.0, "");
        /// Remember copied pictures.
        images: bool = true, "Pictures", Kind::Toggle;
        /// Remember copied files.
        files: bool = true, "Files", Kind::Toggle;
        /// Skip what password managers mark as secret.
        skip_secrets: bool = true, "Skip passwords", Kind::Toggle;
        /// Apps whose copies are not remembered, by name.
        ignore_apps: Vec<String> = Vec::new(), "Ignored apps", Kind::List;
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
        /// Measure while the panel shows it. Nothing is measured while it is closed.
        enabled: bool = true, "Stats", Kind::Toggle;
        /// Time between two measurements.
        interval: f32 = 2.0, "Interval", number(0.5, 30.0, 0.5, "s");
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
        /// Open the panel when you drag files to it.
        open_on_drag: bool = true, "Open for dragged files", Kind::Toggle;
        /// Take files off the shelf once they were shared or dragged out.
        clear_after_use: bool = false, "Clear after use", Kind::Toggle;
        /// Show the number of files beside the closed shape.
        badge: bool = true, "Show the number", Kind::Toggle;
    }

    /// Keys that work in every app.
    shortcuts: Shortcuts, "Shortcuts", "keyboard" {
        /// Open or close the panel.
        toggle: String = "CmdOrCtrl+Shift+Space".into(), "Open the panel", Kind::Shortcut;
        /// Open the clipboard history.
        clipboard: String = "CmdOrCtrl+Shift+V".into(), "Open the clipboard", Kind::Shortcut;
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
}
