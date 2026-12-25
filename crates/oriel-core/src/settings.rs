//! User settings: the whole customization surface with defaults, validation
//! and migration between versions.
//!
//! Every group has sensible defaults and every numeric value is clamped by
//! [`Settings::validate`], so a hand-edited settings file can never put the
//! app in a bad state. Unknown fields are ignored and missing ones take
//! their default, which keeps old files working after upgrades.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::geometry::{LayoutOptions, NotchMode};

/// Bumped whenever a migration is needed.
pub const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub notch: NotchSettings,
    pub player: PlayerSettings,
    pub clipboard: ClipboardSettings,
    pub stats: StatsSettings,
    pub shelf: ShelfSettings,
    pub shortcuts: ShortcutSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub launch_at_login: bool,
    pub show_tray_icon: bool,
    /// Keep the notch above full-screen apps.
    pub show_in_fullscreen: bool,
    /// Disable every animation.
    pub reduce_motion: bool,
    /// Show the clock in the expanded header.
    pub show_clock: bool,
    /// Use a 24-hour clock instead of following the system.
    pub clock_24h: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            show_tray_icon: true,
            show_in_fullscreen: true,
            reduce_motion: false,
            show_clock: true,
            clock_24h: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtworkShape {
    #[default]
    Rounded,
    Square,
    Circle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisualizerStyle {
    #[default]
    Bars,
    Wave,
    Dots,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSource {
    Accent,
    #[default]
    Artwork,
    White,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub theme: Theme,
    /// Accent colour as `#rrggbb`.
    pub accent: String,
    /// Background colour of the notch as `#rrggbb`.
    pub background: String,
    /// Corner radius of the expanded panel in points.
    pub corner_radius: f32,
    /// Background blur radius in points; `0` disables the glass effect.
    pub blur: f32,
    /// Opacity of the expanded panel, `0.3..=1.0`.
    pub opacity: f32,
    /// Multiplier for every font size, `0.75..=1.5`.
    pub font_scale: f32,
    /// Soft glow around the expanded panel.
    pub glow: bool,
    /// Drop shadow under the expanded panel.
    pub shadow: bool,
    pub artwork_shape: ArtworkShape,
    pub visualizer: VisualizerStyle,
    pub visualizer_color: ColorSource,
    /// Multiplier for animation durations, `0.25..=3.0`.
    pub animation_speed: f32,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            accent: "#7c9cff".into(),
            background: "#000000".into(),
            corner_radius: 20.0,
            blur: 24.0,
            opacity: 1.0,
            font_scale: 1.0,
            glow: true,
            shadow: true,
            artwork_shape: ArtworkShape::Rounded,
            visualizer: VisualizerStyle::Bars,
            visualizer_color: ColorSource::Artwork,
            animation_speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotchSettings {
    pub mode: NotchMode,
    /// `primary`, `builtin`, or the name of a display.
    pub display: String,
    pub extra_width: f32,
    pub extra_height: f32,
    pub hover_delay_ms: u32,
    pub collapse_delay_ms: u32,
    pub expand_on_hover: bool,
    pub expand_on_click: bool,
    pub expanded_width: f32,
    pub expanded_height: f32,
    pub island_width: f32,
    pub island_height: f32,
    pub island_top: f32,
    /// Keep the shape visible when there is nothing to show.
    pub show_when_idle: bool,
}

impl Default for NotchSettings {
    fn default() -> Self {
        let layout = LayoutOptions::default();
        Self {
            mode: NotchMode::Auto,
            display: "primary".into(),
            extra_width: layout.extra_width as f32,
            extra_height: layout.extra_height as f32,
            hover_delay_ms: 100,
            collapse_delay_ms: 250,
            expand_on_hover: true,
            expand_on_click: false,
            expanded_width: layout.expanded_width as f32,
            expanded_height: layout.expanded_height as f32,
            island_width: layout.island_width as f32,
            island_height: layout.island_height as f32,
            island_top: layout.island_top as f32,
            show_when_idle: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerSettings {
    pub enabled: bool,
    pub show_artwork_collapsed: bool,
    pub show_visualizer_collapsed: bool,
    /// Scroll the title through the collapsed shape.
    pub show_title_collapsed: bool,
    /// Briefly expand when the track changes.
    pub announce_track_changes: bool,
    pub announce_duration_ms: u32,
    pub show_controls: bool,
    pub show_progress: bool,
    pub show_times: bool,
    /// Hide the player when nothing has played for a while.
    pub hide_when_stopped: bool,
    /// Use the blurred artwork as the panel background.
    pub artwork_background: bool,
    pub scroll_long_titles: bool,
    /// Seconds moved by the seek buttons.
    pub seek_step: u32,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_artwork_collapsed: true,
            show_visualizer_collapsed: true,
            show_title_collapsed: false,
            announce_track_changes: true,
            announce_duration_ms: 2500,
            show_controls: true,
            show_progress: true,
            show_times: true,
            hide_when_stopped: true,
            artwork_background: true,
            scroll_long_titles: true,
            seek_step: 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardSettings {
    pub enabled: bool,
    /// Maximum unpinned entries; `0` keeps everything until the app quits.
    pub max_entries: u32,
    /// Save the history to disk and restore it on launch.
    pub persist: bool,
    pub capture_images: bool,
    pub capture_files: bool,
    /// Longest text kept per entry, in bytes.
    pub max_text_bytes: u32,
    /// How often the clipboard change counter is read.
    pub poll_interval_ms: u32,
    /// Applications whose copies are ignored (bundle ids or executable names).
    pub ignore_apps: Vec<String>,
    /// Skip content marked as concealed or transient by password managers.
    pub ignore_concealed: bool,
    pub pinned_first: bool,
    pub show_source_app: bool,
    /// Longest side of image thumbnails in pixels.
    pub thumbnail_size: u32,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_entries: 0,
            persist: false,
            capture_images: true,
            capture_files: true,
            max_text_bytes: 1_000_000,
            poll_interval_ms: 500,
            ignore_apps: Vec::new(),
            ignore_concealed: true,
            pinned_first: true,
            show_source_app: true,
            thumbnail_size: 96,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphStyle {
    Line,
    #[default]
    Area,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollapsedStat {
    #[default]
    None,
    Cpu,
    Memory,
    Battery,
    Network,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsSettings {
    pub enabled: bool,
    pub interval_ms: u32,
    /// Number of samples kept for the sparklines.
    pub history_points: u32,
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_disk: bool,
    pub show_network: bool,
    pub show_battery: bool,
    pub show_gpu: bool,
    pub show_temperatures: bool,
    pub show_processes: bool,
    pub process_count: u32,
    pub temperature_unit: TemperatureUnit,
    pub graph_style: GraphStyle,
    /// A number to show inside the collapsed shape.
    pub collapsed_stat: CollapsedStat,
}

impl Default for StatsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_ms: 2000,
            history_points: 60,
            show_cpu: true,
            show_memory: true,
            show_disk: true,
            show_network: true,
            show_battery: true,
            show_gpu: true,
            show_temperatures: true,
            show_processes: true,
            process_count: 5,
            temperature_unit: TemperatureUnit::Celsius,
            graph_style: GraphStyle::Area,
            collapsed_stat: CollapsedStat::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShelfSettings {
    pub enabled: bool,
    pub max_items: u32,
    /// Empty the shelf after a successful share.
    pub clear_after_share: bool,
    /// Expand the notch while a file is dragged over it.
    pub expand_on_drag: bool,
    /// Show the number of files in the collapsed shape.
    pub show_badge: bool,
}

impl Default for ShelfSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_items: 50,
            clear_after_share: false,
            expand_on_drag: true,
            show_badge: true,
        }
    }
}

/// Global shortcuts in Tauri's `Modifier+Key` syntax; `None` disables one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutSettings {
    pub toggle_expand: Option<String>,
    pub toggle_visibility: Option<String>,
    pub show_clipboard: Option<String>,
    pub play_pause: Option<String>,
    pub next_track: Option<String>,
    pub previous_track: Option<String>,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_expand: Some("CmdOrCtrl+Shift+Space".into()),
            toggle_visibility: None,
            show_clipboard: Some("CmdOrCtrl+Shift+V".into()),
            play_pause: None,
            next_track: None,
            previous_track: None,
        }
    }
}

/// Whether `value` is a `#rgb`, `#rrggbb` or `#rrggbbaa` colour.
pub fn is_hex_color(value: &str) -> bool {
    let Some(digits) = value.strip_prefix('#') else {
        return false;
    };
    matches!(digits.len(), 3 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit())
}

fn clamp_f32(value: &mut f32, min: f32, max: f32) {
    if !value.is_finite() {
        *value = min;
    }
    *value = value.clamp(min, max);
}

fn clamp_u32(value: &mut u32, min: u32, max: u32) {
    *value = (*value).clamp(min, max);
}

fn shortcut_or_none(value: &mut Option<String>) {
    if value.as_deref().is_some_and(|s| s.trim().is_empty()) {
        *value = None;
    }
}

impl Settings {
    /// Clamps every value into its supported range and repairs invalid colours.
    pub fn validate(&mut self) {
        let defaults = AppearanceSettings::default();
        let a = &mut self.appearance;
        if !is_hex_color(&a.accent) {
            a.accent = defaults.accent;
        }
        if !is_hex_color(&a.background) {
            a.background = defaults.background;
        }
        clamp_f32(&mut a.corner_radius, 0.0, 40.0);
        clamp_f32(&mut a.blur, 0.0, 60.0);
        clamp_f32(&mut a.opacity, 0.3, 1.0);
        clamp_f32(&mut a.font_scale, 0.75, 1.5);
        clamp_f32(&mut a.animation_speed, 0.25, 3.0);

        let n = &mut self.notch;
        if n.display.trim().is_empty() {
            n.display = "primary".into();
        }
        clamp_f32(&mut n.extra_width, 0.0, 200.0);
        clamp_f32(&mut n.extra_height, 0.0, 100.0);
        clamp_u32(&mut n.hover_delay_ms, 0, 2000);
        clamp_u32(&mut n.collapse_delay_ms, 0, 5000);
        clamp_f32(&mut n.expanded_width, 300.0, 1200.0);
        clamp_f32(&mut n.expanded_height, 120.0, 600.0);
        clamp_f32(&mut n.island_width, 100.0, 600.0);
        clamp_f32(&mut n.island_height, 20.0, 80.0);
        clamp_f32(&mut n.island_top, 0.0, 200.0);

        let p = &mut self.player;
        clamp_u32(&mut p.announce_duration_ms, 500, 10_000);
        clamp_u32(&mut p.seek_step, 1, 60);

        let c = &mut self.clipboard;
        clamp_u32(&mut c.max_entries, 0, 100_000);
        clamp_u32(&mut c.max_text_bytes, 1024, 50_000_000);
        clamp_u32(&mut c.poll_interval_ms, 100, 5000);
        clamp_u32(&mut c.thumbnail_size, 32, 256);
        c.ignore_apps.retain(|app| !app.trim().is_empty());

        let s = &mut self.stats;
        clamp_u32(&mut s.interval_ms, 500, 60_000);
        clamp_u32(&mut s.history_points, 10, 600);
        clamp_u32(&mut s.process_count, 0, 20);

        clamp_u32(&mut self.shelf.max_items, 1, 500);

        let k = &mut self.shortcuts;
        for shortcut in [
            &mut k.toggle_expand,
            &mut k.toggle_visibility,
            &mut k.show_clipboard,
            &mut k.play_pause,
            &mut k.next_track,
            &mut k.previous_track,
        ] {
            shortcut_or_none(shortcut);
        }

        self.version = SETTINGS_VERSION;
    }

    /// Parses settings leniently: a group that fails to parse falls back to
    /// its defaults without discarding the others, then everything is
    /// validated and migrated.
    pub fn from_json(text: &str) -> Settings {
        let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let group = |name: &str| value.get(name);
        let mut settings = Settings {
            version: value.get("version").and_then(Value::as_u64).unwrap_or(0) as u32,
            general: lenient(group("general")),
            appearance: lenient(group("appearance")),
            notch: lenient(group("notch")),
            player: lenient(group("player")),
            clipboard: lenient(group("clipboard")),
            stats: lenient(group("stats")),
            shelf: lenient(group("shelf")),
            shortcuts: lenient(group("shortcuts")),
        };
        settings.migrate();
        settings.validate();
        settings
    }

    /// Upgrades settings written by older versions. Nothing to do yet.
    fn migrate(&mut self) {
        if self.version < SETTINGS_VERSION {
            self.version = SETTINGS_VERSION;
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// The layout options derived from the notch settings.
    pub fn layout_options(&self) -> LayoutOptions {
        let n = &self.notch;
        LayoutOptions {
            mode: n.mode,
            extra_width: n.extra_width as f64,
            extra_height: n.extra_height as f64,
            expanded_width: n.expanded_width as f64,
            expanded_height: n.expanded_height as f64,
            island_width: n.island_width as f64,
            island_height: n.island_height as f64,
            island_top: n.island_top as f64,
            hover_margin: LayoutOptions::default().hover_margin,
        }
    }
}

fn lenient<T: DeserializeOwned + Default>(value: Option<&Value>) -> T {
    value
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_already_valid() {
        let mut settings = Settings::default();
        settings.validate();
        let expected = Settings {
            version: SETTINGS_VERSION,
            ..Default::default()
        };
        assert_eq!(settings, expected);
    }

    #[test]
    fn missing_fields_take_defaults() {
        let settings = Settings::from_json(r##"{"appearance":{"accent":"#ff0000"}}"##);
        assert_eq!(settings.appearance.accent, "#ff0000");
        assert_eq!(settings.appearance.blur, 24.0);
        assert_eq!(settings.stats, StatsSettings::default());
        assert_eq!(settings.version, SETTINGS_VERSION);
    }

    #[test]
    fn a_broken_group_does_not_lose_the_others() {
        let settings =
            Settings::from_json(r#"{"appearance":{"blur":"lots"},"player":{"seekStep":30}}"#);
        assert_eq!(settings.appearance, AppearanceSettings::default());
        assert_eq!(settings.player.seek_step, 30);
    }

    #[test]
    fn garbage_gives_defaults() {
        let settings = Settings::from_json("not json at all");
        let expected = Settings {
            version: SETTINGS_VERSION,
            ..Default::default()
        };
        assert_eq!(settings, expected);
        assert_eq!(Settings::from_json(""), expected);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let settings = Settings::from_json(
            r#"{"general":{"launchAtLogin":true,"futureOption":1},"future":{}}"#,
        );
        assert!(settings.general.launch_at_login);
    }

    #[test]
    fn values_are_clamped() {
        let settings = Settings::from_json(
            r#"{"appearance":{"blur":999,"opacity":0,"fontScale":9,"cornerRadius":-5,"animationSpeed":0},
                "notch":{"expandedWidth":10,"hoverDelayMs":99999,"islandHeight":1,"display":"  "},
                "clipboard":{"pollIntervalMs":1,"maxTextBytes":1,"thumbnailSize":9999,"ignoreApps":["", "com.apple.Notes"]},
                "stats":{"intervalMs":1,"historyPoints":100000,"processCount":99},
                "shelf":{"maxItems":0},
                "player":{"seekStep":0,"announceDurationMs":1}}"#,
        );
        assert_eq!(settings.appearance.blur, 60.0);
        assert_eq!(settings.appearance.opacity, 0.3);
        assert_eq!(settings.appearance.font_scale, 1.5);
        assert_eq!(settings.appearance.corner_radius, 0.0);
        assert_eq!(settings.appearance.animation_speed, 0.25);
        assert_eq!(settings.notch.expanded_width, 300.0);
        assert_eq!(settings.notch.hover_delay_ms, 2000);
        assert_eq!(settings.notch.island_height, 20.0);
        assert_eq!(settings.notch.display, "primary");
        assert_eq!(settings.clipboard.poll_interval_ms, 100);
        assert_eq!(settings.clipboard.max_text_bytes, 1024);
        assert_eq!(settings.clipboard.thumbnail_size, 256);
        assert_eq!(settings.clipboard.ignore_apps, vec!["com.apple.Notes"]);
        assert_eq!(settings.stats.interval_ms, 500);
        assert_eq!(settings.stats.history_points, 600);
        assert_eq!(settings.stats.process_count, 20);
        assert_eq!(settings.shelf.max_items, 1);
        assert_eq!(settings.player.seek_step, 1);
        assert_eq!(settings.player.announce_duration_ms, 500);
    }

    #[test]
    fn invalid_colours_are_repaired() {
        let settings =
            Settings::from_json(r##"{"appearance":{"accent":"red","background":"#12"}}"##);
        assert_eq!(settings.appearance.accent, "#7c9cff");
        assert_eq!(settings.appearance.background, "#000000");
        assert!(is_hex_color("#abc"));
        assert!(is_hex_color("#AABBCC"));
        assert!(is_hex_color("#aabbccdd"));
        assert!(!is_hex_color("aabbcc"));
        assert!(!is_hex_color("#ggg"));
        assert!(!is_hex_color("#abcd"));
    }

    #[test]
    fn non_finite_numbers_fall_to_the_minimum() {
        let mut settings = Settings::default();
        settings.appearance.blur = f32::NAN;
        settings.validate();
        assert_eq!(settings.appearance.blur, 0.0);
    }

    #[test]
    fn blank_shortcuts_become_none() {
        let settings =
            Settings::from_json(r#"{"shortcuts":{"toggleExpand":"  ","playPause":"Cmd+P"}}"#);
        assert_eq!(settings.shortcuts.toggle_expand, None);
        assert_eq!(settings.shortcuts.play_pause.as_deref(), Some("Cmd+P"));
    }

    #[test]
    fn enums_use_lowercase_names() {
        let settings = Settings::from_json(
            r#"{"appearance":{"theme":"light","visualizer":"wave","artworkShape":"circle","visualizerColor":"accent"},
                "notch":{"mode":"island"},"stats":{"graphStyle":"bars","collapsedStat":"cpu","temperatureUnit":"fahrenheit"}}"#,
        );
        assert_eq!(settings.appearance.theme, Theme::Light);
        assert_eq!(settings.appearance.visualizer, VisualizerStyle::Wave);
        assert_eq!(settings.appearance.artwork_shape, ArtworkShape::Circle);
        assert_eq!(settings.appearance.visualizer_color, ColorSource::Accent);
        assert_eq!(settings.notch.mode, NotchMode::Island);
        assert_eq!(settings.stats.graph_style, GraphStyle::Bars);
        assert_eq!(settings.stats.collapsed_stat, CollapsedStat::Cpu);
        assert_eq!(settings.stats.temperature_unit, TemperatureUnit::Fahrenheit);
    }

    #[test]
    fn json_round_trips() {
        let mut settings = Settings::default();
        settings.clipboard.ignore_apps = vec!["1Password".into()];
        settings.validate();
        let back = Settings::from_json(&settings.to_json());
        assert_eq!(back, settings);
        assert!(settings.to_json().contains("\"launchAtLogin\""));
    }

    #[test]
    fn layout_options_follow_the_notch_settings() {
        let settings =
            Settings::from_json(r#"{"notch":{"mode":"island","islandWidth":300,"extraWidth":5}}"#);
        let options = settings.layout_options();
        assert_eq!(options.mode, NotchMode::Island);
        assert_eq!(options.island_width, 300.0);
        assert_eq!(options.extra_width, 5.0);
        assert_eq!(options.hover_margin, LayoutOptions::default().hover_margin);
    }

    #[test]
    fn old_versions_are_migrated_forward() {
        let settings = Settings::from_json(r#"{"version":0}"#);
        assert_eq!(settings.version, SETTINGS_VERSION);
        let settings = Settings::from_json(r#"{"version":99}"#);
        assert_eq!(settings.version, SETTINGS_VERSION);
    }
}
