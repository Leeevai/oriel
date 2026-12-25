//! The program: the interface, the state it shows, and what it does for it.

use crate::clips::Store;
use oriel_core::{
    clipboard::{ClipContent, ClipboardHistory, Push},
    media::{MediaCommand, NowPlaying},
    settings::{Keep, Metric, Page, Settings},
    stats::{BatteryInfo, BatteryState},
};
use oriel_draw::{Pixmap, Size};
use oriel_platform::{
    Clip, Display, Event, Folders, Handler, Host, Message, Request, SystemEvent, Wanted,
};
use oriel_ui::{Action, Cover, Keyboard, News, Screen, Shell, State, View};
use std::{
    fs, io,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// How long changes to the settings wait before they are written, in seconds.
const SAVE_DELAY: f64 = 1.0;
/// How long changes to the clipboard history wait before they are written.
const CLIPS_SAVE_DELAY: f64 = 5.0;
/// The longest side artwork is kept at, in pixels.
const ARTWORK_SIDE: usize = 512;
/// The longest side of the pictures of files, in pixels.
const FILE_SIDE: usize = 128;
/// How long a change of power is announced, in seconds.
const POWER_SECONDS: f64 = 2.0;
/// How long a copy is announced, in seconds.
const COPIED_SECONDS: f64 = 1.5;
/// How much of a copy its announcement shows.
const PREVIEW_CHARS: usize = 40;

/// What the system is asked to watch. It is only told when that changes.
#[derive(Default, PartialEq)]
struct Watching {
    stats: Option<Wanted>,
    battery: bool,
    clipboard: bool,
    clicks: bool,
}

pub struct App {
    state: State,
    shell: Shell,
    pixels: Pixmap,
    /// Which display the panel is on.
    display: usize,
    folders: Folders,
    /// When the settings are to be written, if they changed.
    save_at: Option<f64>,
    /// Whether to say on the error output what happens.
    pub trace: bool,
    playing: NowPlaying,
    /// The artwork that the cover was made from.
    decoded: Option<Arc<[u8]>>,
    watching: Watching,
    /// Whether the battery was charging, once that is known.
    charging: Option<bool>,
    /// Where the clipboard history is kept.
    store: Store,
    /// When the clipboard history is to be written, if it changed.
    clips_save_at: Option<f64>,
    /// Whether the computer sleeps, its screens are dark, or it is locked.
    resting: bool,
    /// Whether an application has the whole screen.
    fullscreen: bool,
    /// Whether the person asked for Oriel to stay out of sight.
    hidden: bool,
    /// Whether keys are recorded, which must not do anything meanwhile.
    recording: bool,
}

impl App {
    pub fn new(folders: Folders) -> Self {
        let settings = load(&folders.settings_file());
        // Until the window system says otherwise.
        let screen = Screen {
            size: Size {
                w: 1440.0,
                h: 900.0,
            },
            scale: 2.0,
            notch: None,
        };
        let state = State::new(settings, screen);
        Self {
            shell: Shell::new(&state),
            state,
            pixels: Pixmap::new(0, 0),
            display: 0,
            folders,
            save_at: None,
            trace: false,
            playing: NowPlaying::default(),
            decoded: None,
            watching: Watching::default(),
            charging: None,
            store: Store::nowhere(),
            clips_save_at: None,
            resting: false,
            fullscreen: false,
            hidden: false,
            recording: false,
        }
    }

    /// The store for the clipboard history, as the settings say to keep it.
    fn open_store(&self, host: &dyn Host) -> Store {
        let folder = self.folders.data.join("clipboard");
        Store::open(&folder, self.state.settings.clipboard.keep, &host.boot_id())
    }

    /// Has the clipboard history written soon.
    fn clips_changed(&mut self, host: &dyn Host) {
        self.clips_save_at = Some(host.now() + CLIPS_SAVE_DELAY);
    }

    /// Picks the display the panel belongs on, and takes its measurements.
    fn choose_display(&mut self, displays: &[Display]) {
        let wanted = &self.state.settings.panel.screen;
        let named = displays
            .iter()
            .position(|display| !wanted.is_empty() && display.name == *wanted);
        let index = named
            .or_else(|| displays.iter().position(|d| d.screen.notch.is_some()))
            .or_else(|| displays.iter().position(|d| d.main))
            .unwrap_or(0);
        self.display = index;
        self.state.screens = displays.iter().map(|d| d.name.clone()).collect();
        if let Some(display) = displays.get(index) {
            self.state.screen = display.screen;
        }
    }

    /// Brings the window up to date with everything that happened.
    fn flush(&mut self, host: &mut dyn Host) {
        // While the display asks for frames, one paints everything that happened
        // since the last. Painting in between would never be seen.
        let paint = !host.in_step();
        self.follow(host, paint);
    }

    fn follow(&mut self, host: &mut dyn Host, paint: bool) {
        let now = host.now();
        self.keep_time(host);
        for action in self.shell.take_actions() {
            self.perform(host, action);
        }
        self.sync_watching(host);
        let covered = self.fullscreen && self.state.settings.panel.hide_fullscreen;
        self.shell
            .hide(self.hidden || (covered && !self.shell.is_open()));
        if paint {
            let window = self.shell.window(&self.state, now);
            let changed = self.shell.paint(&self.state, &mut self.pixels, now);
            if window.is_empty() {
                host.hide();
            } else {
                host.present(self.display, window, &self.pixels, &changed);
            }
        }
        host.show_pointer(self.shell.pointer());
        let keyboard = self.shell.keyboard();
        if (keyboard == Keyboard::Recording) != self.recording {
            self.recording = !self.recording;
            self.register_shortcuts(host);
        }
        host.take_keys(keyboard);
        host.wake_at(self.next_wake(now));
    }

    /// Asks the system for what the panel shows now, and no more.
    fn sync_watching(&mut self, host: &mut dyn Host) {
        let settings = &self.state.settings;
        let view = self.shell.view();
        let shown = self.shell.is_open() && settings.stats.enabled && !self.resting;
        let metrics = match view {
            View::Page(Page::Stats) => Some(&settings.stats.page),
            View::Page(Page::Home) => Some(&settings.stats.home),
            _ => None,
        };
        let stats = metrics
            .filter(|metrics| shown && !metrics.is_empty())
            .map(|metrics| Wanted {
                interval: f64::from(settings.stats.interval),
                processes: view == View::Page(Page::Stats) && settings.stats.processes,
                temperature: metrics.contains(&Metric::Temperature),
                gpu: metrics.contains(&Metric::Gpu),
            });
        let awake = !self.resting;
        let wanted = Watching {
            stats,
            battery: awake && (settings.panel.show_battery || settings.stats.enabled),
            clipboard: awake && settings.clipboard.enabled,
            clicks: self.shell.is_open(),
        };
        if wanted.stats != self.watching.stats {
            host.watch_stats(wanted.stats);
        }
        if wanted.battery != self.watching.battery {
            host.watch_battery(wanted.battery);
        }
        if wanted.clipboard != self.watching.clipboard {
            host.watch_clipboard(wanted.clipboard);
        }
        if wanted.clicks != self.watching.clicks {
            host.watch_clicks(wanted.clicks);
        }
        self.watching = wanted;
    }

    fn keep_time(&mut self, host: &dyn Host) {
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        let preferences = host.preferences();
        self.state.set_time(unix, preferences.offset);
        self.state.twelve_hours = preferences.twelve_hours;
        self.state.reduce_motion = preferences.reduce_motion;
    }

    fn perform(&mut self, host: &mut dyn Host, action: Action) {
        match action {
            Action::Set(key, value) => {
                if self.state.settings.set(key, &value) {
                    self.save_at = Some(host.now() + SAVE_DELAY);
                    self.apply_setting(host, key);
                }
            }
            Action::Media(command) => {
                if let oriel_core::media::MediaCommand::Seek { position } = command {
                    // Show it there right away. The player will say so too.
                    self.state.media.elapsed = Some(position);
                    self.state.media.timestamp = Some(self.state.unix);
                }
                host.media(command);
            }
            Action::ShowPlayer => host.show_app(&self.state.media.app_id.clone()),
            Action::Copy(text) => {
                host.copy(&Clip::Text(text.clone()));
                self.copied(host, Clip::Text(text), None, false);
            }
            Action::Paste => {
                if let Some(text) = host.paste() {
                    let now = host.now();
                    self.shell
                        .handle(&self.state, Some(Event::Pasted(text)), now);
                }
            }
            Action::UseClip(id) => self.use_clip(host, id),
            Action::PinClip(id, pinned) => {
                if self.state.clips.set_pinned(id, pinned) {
                    self.clips_changed(host);
                }
            }
            Action::ForgetClip(id) => {
                if let Some(entry) = self.state.clips.remove(id) {
                    self.store.forget(&entry.content, &self.state.clips);
                    self.clips_changed(host);
                }
            }
            Action::ClearClips => {
                let gone = self.state.clips.clear(true);
                for entry in &gone {
                    self.store.forget(&entry.content, &self.state.clips);
                }
                if !gone.is_empty() {
                    self.clips_changed(host);
                }
            }
            Action::Shelve(paths) => self.shelve(host, &paths),
            Action::Open(path) => host.open(&path),
            Action::OpenLink(link) => host.open_link(&link),
            Action::Reveal(path) => host.reveal(&path),
            Action::CopyFiles(paths) => {
                host.copy(&Clip::Files(paths.clone()));
                self.copied(host, Clip::Files(paths), None, false);
            }
            Action::Unshelve(id) => {
                self.state.shelf.remove(id);
                self.shelf_changed();
            }
            Action::ClearShelf => {
                self.state.shelf.clear();
                self.shelf_changed();
            }
            Action::Share(paths) => host.share(&paths),
            Action::Drag(paths) => host.drag(&paths),
            Action::Tap => {
                if self.state.settings.general.haptics {
                    host.tap();
                }
            }
        }
    }

    /// Follows a setting that changed, where more than the drawing has to.
    fn apply_setting(&mut self, host: &mut dyn Host, key: &str) {
        match key {
            "stats.history" => {
                let points = self.state.settings.stats.history as usize;
                self.state.history.set_points(points);
            }
            "clipboard.keep" => {
                self.store = self.open_store(host);
                if let Err(error) = self.store.save(&self.state.clips) {
                    eprintln!("oriel: could not save the clipboard history: {error}");
                }
                self.store.tidy(&self.state.clips);
            }
            "clipboard.limit" => {
                let limit = self.state.settings.clipboard.limit as usize;
                self.state.clips.set_max_entries(limit);
                self.clips_changed(host);
            }
            "general.tray_icon" => host.show_tray(self.state.settings.general.tray_icon),
            key if key.starts_with("shortcuts.") => self.register_shortcuts(host),
            "general.launch_at_login" => {
                let wanted = self.state.settings.general.launch_at_login;
                if let Err(error) = host.open_at_login(wanted) {
                    eprintln!("oriel: could not change opening at login: {error}");
                    self.state.settings.general.launch_at_login = !wanted;
                }
            }
            _ => {}
        }
    }

    /// Tells the system which keys open the panel, and the rest.
    fn register_shortcuts(&mut self, host: &mut dyn Host) {
        if self.recording {
            // Keys that do something now can be chosen again.
            host.shortcuts(&[]);
            return;
        }
        let keys = &self.state.settings.shortcuts;
        let wanted = [
            (Request::Toggle, keys.toggle.clone()),
            (
                Request::Show(View::Page(Page::Clipboard)),
                keys.clipboard.clone(),
            ),
            (Request::Hide, keys.hide.clone()),
            (
                Request::Media(MediaCommand::Toggle),
                keys.play_pause.clone(),
            ),
            (Request::Media(MediaCommand::Next), keys.next.clone()),
            (
                Request::Media(MediaCommand::Previous),
                keys.previous.clone(),
            ),
        ];
        host.shortcuts(&wanted);
    }

    /// Takes in what the computer does by itself.
    fn system(&mut self, event: SystemEvent) {
        if self.trace {
            eprintln!("oriel: the system says {event:?}");
        }
        match event {
            SystemEvent::Resting => self.resting = true,
            SystemEvent::Active => self.resting = false,
            SystemEvent::FullScreen(full) => self.fullscreen = full,
        }
    }

    /// Does what the menu bar or a shortcut asks.
    fn asked(&mut self, host: &mut dyn Host, request: Request) {
        let now = host.now();
        match request {
            Request::Toggle => {
                if self.hidden {
                    self.hidden = false;
                } else if self.shell.is_open() {
                    self.shell.close(&self.state, now);
                } else {
                    self.shell.open(&self.state, None, true, now);
                    self.shell.listen(&self.state, now);
                }
            }
            Request::Show(view) => {
                self.hidden = false;
                self.shell.open(&self.state, Some(view), true, now);
                self.shell.listen(&self.state, now);
            }
            Request::Hide => {
                self.hidden = !self.hidden;
                if self.hidden {
                    self.shell.close(&self.state, now);
                }
            }
            Request::Media(command) => host.media(command),
            Request::Quit => host.quit(),
        }
    }

    /// Takes in what was copied, unless the settings say to leave it.
    fn copied(&mut self, host: &mut dyn Host, clip: Clip, app: Option<String>, concealed: bool) {
        let settings = &self.state.settings.clipboard;
        if !settings.enabled || (concealed && settings.skip_secrets) {
            return;
        }
        let ignored = app.as_ref().is_some_and(|app| {
            settings
                .ignore_apps
                .iter()
                .any(|ignored| ignored.eq_ignore_ascii_case(app))
        });
        if ignored {
            return;
        }
        let content = match clip {
            Clip::Text(text) => ClipContent::Text { text },
            Clip::Image { png, width, height } => {
                if !settings.images {
                    return;
                }
                match self.store.add_image(&png, width, height) {
                    Ok(content) => content,
                    Err(error) => {
                        eprintln!("oriel: could not keep a copied picture: {error}");
                        return;
                    }
                }
            }
            Clip::Files(paths) => {
                if !settings.files {
                    return;
                }
                ClipContent::Files { paths }
            }
        };
        let preview = content.preview(PREVIEW_CHARS);
        if self.state.clips.push(content, app, self.state.unix) == Push::Ignored {
            return;
        }
        self.clips_changed(host);
        if self.state.settings.clipboard.announce {
            self.shell.tell(
                &self.state,
                News::Copied(preview),
                COPIED_SECONDS,
                host.now(),
            );
        }
    }

    /// Puts an entry back on the clipboard, and closes the panel.
    fn use_clip(&mut self, host: &mut dyn Host, id: u64) {
        let Some(entry) = self.state.clips.get(id) else {
            return;
        };
        let clip = match &entry.content {
            ClipContent::Text { text } => Clip::Text(text.clone()),
            ClipContent::Files { paths } => Clip::Files(paths.clone()),
            ClipContent::Image {
                path,
                width,
                height,
                ..
            } => match fs::read(path) {
                Ok(png) => Clip::Image {
                    png,
                    width: *width,
                    height: *height,
                },
                Err(error) => {
                    eprintln!("oriel: could not read a kept picture: {error}");
                    return;
                }
            },
        };
        let preview = entry.content.preview(PREVIEW_CHARS);
        self.state.clips.touch(id, self.state.unix);
        self.clips_changed(host);
        host.copy(&clip);
        let now = host.now();
        self.shell.close(&self.state, now);
        self.shell
            .tell(&self.state, News::Copied(preview), COPIED_SECONDS, now);
    }

    /// Takes in what the battery says. Plugging in and out are announced.
    fn power(&mut self, host: &mut dyn Host, battery: Option<BatteryInfo>) {
        let charging = battery
            .as_ref()
            .map(|battery| matches!(battery.state, BatteryState::Charging | BatteryState::Full));
        let flipped = matches!((self.charging, charging), (Some(was), Some(is)) if was != is);
        self.charging = charging;
        self.state.battery = battery;
        if flipped {
            self.shell
                .tell(&self.state, News::Power, POWER_SECONDS, host.now());
        }
    }

    /// Puts files on the shelf, with what the file system says about them.
    fn shelve(&mut self, host: &mut dyn Host, paths: &[String]) {
        for path in paths {
            let found = fs::metadata(path).ok();
            let size = found.as_ref().map_or(0, fs::Metadata::len);
            let is_dir = found.is_some_and(|found| found.is_dir());
            let added = self.state.shelf.add(path, size, is_dir, self.state.unix);
            if added.is_some() {
                host.picture_of(path, FILE_SIDE);
            }
        }
        self.shelf_changed();
    }

    /// Lets go of the pictures of files that are no longer on the shelf.
    fn shelf_changed(&mut self) {
        let items = self.state.shelf.items();
        self.state
            .pictures
            .retain(|path, _| items.iter().any(|item| item.path == *path));
    }

    /// When something has to happen next.
    fn next_wake(&self, now: f64) -> Option<f64> {
        let wakes = [
            self.shell.next_wake(),
            self.save_at,
            self.clips_save_at,
            self.playing
                .due()
                .map(|due| now + (due.saturating_sub(self.state.unix)) as f64 / 1000.0),
        ];
        wakes.into_iter().flatten().min_by(f64::total_cmp)
    }

    fn save_if_due(&mut self, now: f64) {
        if self.save_at.is_some_and(|at| at <= now) {
            self.save_at = None;
            if let Err(error) = save(&self.folders.settings_file(), &self.state.settings) {
                eprintln!("oriel: could not save the settings: {error}");
            }
        }
        if self.clips_save_at.is_some_and(|at| at <= now) {
            self.clips_save_at = None;
            if let Err(error) = self.store.save(&self.state.clips) {
                eprintln!("oriel: could not save the clipboard history: {error}");
            }
        }
    }

    /// Takes in what a player says.
    fn hear(
        &mut self,
        host: &mut dyn Host,
        state: oriel_core::media::MediaState,
        artwork: Option<Arc<[u8]>>,
    ) {
        let mut state = state;
        if state.app_name.is_empty() && !state.app_id.is_empty() {
            state.app_name = host.app_name(&state.app_id);
        }
        let ignored = self.state.settings.player.ignore_apps.iter().any(|app| {
            let app = app.to_lowercase();
            state.app_id.to_lowercase() == app || state.app_name.to_lowercase() == app
        });
        if ignored {
            state = oriel_core::media::MediaState::unavailable();
        }
        if self.trace {
            let bytes = artwork.as_ref().map_or(0, |bytes| bytes.len());
            eprintln!(
                "oriel: {} \"{}\" by \"{}\" from {}, {bytes} bytes of artwork",
                if state.playing {
                    "playing"
                } else {
                    "not playing"
                },
                state.title,
                state.artist,
                state.app_id
            );
        }
        let changes = self.playing.report(state, artwork, self.state.unix);
        let now = host.now();
        if changes.track
            && self.state.settings.player.announce
            && self.state.settings.player.enabled
        {
            let seconds = f64::from(self.state.settings.player.announce_seconds);
            self.state.media = self.playing.state().clone();
            self.shell.tell(&self.state, News::Track, seconds, now);
        }
        self.show_playing(host);
    }

    /// Shows what plays, and has its artwork decoded if that is new.
    fn show_playing(&mut self, host: &mut dyn Host) {
        self.state.media = self.playing.state().clone();
        let artwork = self.playing.artwork().cloned();
        if artwork.as_ref().map(Arc::as_ptr) != self.decoded.as_ref().map(Arc::as_ptr) {
            self.decoded = artwork.clone();
            match artwork {
                Some(bytes) => decode(bytes, host.proxy()),
                None => self.state.cover = None,
            }
        }
    }
}

impl Handler for App {
    fn start(&mut self, host: &mut dyn Host) {
        self.choose_display(host.displays());
        if self.trace {
            let displays = host.displays();
            eprintln!(
                "oriel: {} displays, the panel goes on {:?}",
                displays.len(),
                displays.get(self.display).map(|d| &d.name)
            );
        }
        self.store = self.open_store(host);
        self.state.clips = self.store.load();
        let limit = self.state.settings.clipboard.limit as usize;
        self.state.clips.set_max_entries(limit);
        self.store.tidy(&self.state.clips);
        host.show_tray(self.state.settings.general.tray_icon);
        self.register_shortcuts(host);
        // The list of login items is the system's, and may have been changed there.
        let opens = host.opens_at_login();
        if self.state.settings.general.launch_at_login != opens {
            self.state.settings.general.launch_at_login = opens;
            self.save_at = Some(host.now() + SAVE_DELAY);
        }
        host.watch_media(self.state.settings.player.enabled, self.trace);
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn event(&mut self, host: &mut dyn Host, event: Event) {
        self.shell.handle(&self.state, Some(event), host.now());
        self.flush(host);
    }

    fn message(&mut self, host: &mut dyn Host, message: Message) {
        match message {
            Message::Media { state, artwork } => self.hear(host, state, artwork),
            Message::Cover(cover) => {
                if self.trace {
                    eprintln!(
                        "oriel: {}",
                        cover
                            .as_ref()
                            .map_or("artwork could not be decoded", |_| "artwork decoded")
                    );
                }
                self.state.cover = cover;
            }
            Message::FilePicture { path, picture } => {
                let on_shelf = self
                    .state
                    .shelf
                    .items()
                    .iter()
                    .any(|item| item.path == path);
                if let Some(picture) = picture.filter(|_| on_shelf) {
                    self.state.pictures.insert(path, picture);
                }
            }
            Message::Note(_) => {}
            Message::Stats(snapshot) => {
                self.state.history.push(&snapshot);
                self.state.stats = Some(*snapshot);
                self.state.measured = host.now();
            }
            Message::Battery(battery) => self.power(host, battery),
            Message::Clipboard {
                clip,
                app,
                concealed,
            } => self.copied(host, clip, app, concealed),
            Message::Asked(request) => self.asked(host, request),
            Message::System(event) => self.system(event),
        }
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn wake(&mut self, host: &mut dyn Host) {
        let now = host.now();
        self.save_if_due(now);
        if self.playing.settle(self.state.unix) {
            self.show_playing(host);
            self.shell.handle(&self.state, None, now);
        }
        self.follow(host, true);
    }

    fn displays_changed(&mut self, host: &mut dyn Host) {
        self.choose_display(host.displays());
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn stop(&mut self, host: &mut dyn Host) {
        if self.save_at.is_some() {
            self.save_at = Some(0.0);
        }
        if self.clips_save_at.is_some() {
            self.clips_save_at = Some(0.0);
        }
        self.save_if_due(host.now());
        // What was kept for a session goes with it, its pictures too.
        if self.state.settings.clipboard.keep == Keep::Session {
            self.store.tidy(&ClipboardHistory::new(0));
        }
    }
}

/// Decodes artwork on another thread, and sends the cover back.
fn decode(bytes: Arc<[u8]>, proxy: oriel_platform::Proxy) {
    std::thread::Builder::new()
        .name("artwork".into())
        .spawn(move || {
            let cover = Cover::new(&bytes, ARTWORK_SIDE).map(Arc::new);
            proxy.send(Message::Cover(cover));
        })
        .ok();
}

/// Reads the settings, or starts with the defaults.
fn load(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(text) => Settings::from_json(&text),
        Err(_) => Settings::default(),
    }
}

/// Writes the settings, making their folder first.
fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, settings.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::{Picture, Point, PxRect, Rect};
    use oriel_platform::{Preferences, Proxy};
    use oriel_ui::{Button, Key, Modifiers};
    use std::path::PathBuf;

    /// A window system that remembers what it was asked.
    #[derive(Default)]
    struct Recorder {
        asked: Vec<String>,
        clipboard: Option<Clip>,
        /// How often something was presented.
        frames: usize,
        /// Whether the display asks for frames.
        in_step: bool,
        time: f64,
    }

    impl Host for Recorder {
        fn now(&self) -> f64 {
            self.time
        }

        fn preferences(&self) -> Preferences {
            Preferences::default()
        }

        fn displays(&self) -> &[Display] {
            &[]
        }

        fn present(&mut self, _: usize, _: Rect, _: &Pixmap, _: &[PxRect]) {
            self.frames += 1;
        }

        fn hide(&mut self) {
            self.asked.push("hide".into());
        }

        fn in_step(&self) -> bool {
            self.in_step
        }

        fn wake_at(&mut self, _time: Option<f64>) {}

        fn show_pointer(&mut self, _pointer: oriel_platform::Pointer) {}

        fn take_keys(&mut self, _needed: Keyboard) {}

        fn proxy(&self) -> Proxy {
            Proxy::new(|_| {})
        }

        fn watch_media(&mut self, _on: bool, _trace: bool) {}

        fn media(&mut self, _command: oriel_core::media::MediaCommand) {}

        fn app_name(&self, id: &str) -> String {
            id.to_string()
        }

        fn show_app(&mut self, _id: &str) {}

        fn quit(&mut self) {
            self.asked.push("quit".into());
        }

        fn watch_stats(&mut self, wanted: Option<Wanted>) {
            let what = wanted.map_or("off".to_string(), |wanted| {
                format!("every {}s", wanted.interval)
            });
            self.asked.push(format!("stats {what}"));
        }

        fn watch_battery(&mut self, on: bool) {
            self.asked.push(format!("battery {on}"));
        }

        fn watch_clipboard(&mut self, on: bool) {
            self.asked.push(format!("clipboard {on}"));
        }

        fn boot_id(&self) -> String {
            "test".into()
        }

        fn copy(&mut self, clip: &Clip) {
            self.clipboard = Some(clip.clone());
        }

        fn paste(&mut self) -> Option<String> {
            match &self.clipboard {
                Some(Clip::Text(text)) => Some(text.clone()),
                _ => None,
            }
        }

        fn open(&mut self, path: &str) {
            self.asked.push(format!("open {path}"));
        }

        fn open_link(&mut self, link: &str) {
            self.asked.push(format!("open link {link}"));
        }

        fn reveal(&mut self, path: &str) {
            self.asked.push(format!("reveal {path}"));
        }

        fn picture_of(&mut self, path: &str, side: usize) {
            self.asked.push(format!("picture {path} {side}"));
        }

        fn share(&mut self, paths: &[String]) {
            self.asked.push(format!("share {}", paths.join(" ")));
        }

        fn drag(&mut self, paths: &[String]) {
            self.asked.push(format!("drag {}", paths.join(" ")));
        }

        fn tap(&mut self) {
            self.asked.push("tap".into());
        }

        fn show_tray(&mut self, on: bool) {
            self.asked.push(format!("tray {on}"));
        }

        fn shortcuts(&mut self, wanted: &[(Request, String)]) {
            let set = wanted.iter().filter(|(_, keys)| !keys.is_empty()).count();
            self.asked.push(format!("{set} shortcuts"));
        }

        fn open_at_login(&mut self, on: bool) -> Result<(), String> {
            self.asked.push(format!("login {on}"));
            Ok(())
        }

        fn opens_at_login(&self) -> bool {
            false
        }

        fn watch_clicks(&mut self, on: bool) {
            self.asked.push(format!("clicks {on}"));
        }
    }

    /// Something was copied in an application.
    fn copy(app: &mut App, host: &mut Recorder, text: &str, from: &str, concealed: bool) {
        let clip = Clip::Text(text.into());
        let message = Message::Clipboard {
            clip,
            app: Some(from.into()),
            concealed,
        };
        app.message(host, message);
    }

    /// A program in a folder of its own, started on a recorder.
    fn start(name: &str) -> (App, Recorder, PathBuf) {
        let folder = std::env::temp_dir().join(format!("oriel-app-{}-{name}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        let mut app = App::new(Folders::under(&folder));
        let mut host = Recorder::default();
        app.start(&mut host);
        (app, host, folder)
    }

    #[test]
    fn what_happens_between_two_frames_is_painted_with_the_next() {
        let (mut app, mut host, folder) = start("frames");
        host.in_step = true;
        let before = host.frames;
        app.message(&mut host, Message::Asked(Request::Toggle));
        app.message(&mut host, Message::Battery(None));
        assert_eq!(host.frames, before, "the display has not asked yet");
        app.wake(&mut host);
        assert_eq!(host.frames, before + 1);
        host.in_step = false;
        app.message(&mut host, Message::Battery(None));
        assert_eq!(host.frames, before + 2, "nothing else would paint it");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn it_measures_only_while_the_stats_are_shown() {
        let (mut app, mut host, folder) = start("measures");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        assert!(!asks(&host, "stats every 2s"), "{:?}", host.asked);
        assert!(asks(&host, "battery true"));
        let now = host.now();
        host.asked.clear();
        app.shell
            .open(&app.state, Some(View::Page(Page::Stats)), true, now);
        app.wake(&mut host);
        assert!(asks(&host, "stats every 2s"), "{:?}", host.asked);
        host.asked.clear();
        app.shell.close(&app.state, now);
        app.wake(&mut host);
        assert!(asks(&host, "stats off"), "{:?}", host.asked);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn the_clipboard_history_is_written_when_the_program_stops() {
        let (mut app, mut host, folder) = start("stops");
        let content = oriel_core::clipboard::ClipContent::Text {
            text: "kept".into(),
        };
        app.state.clips.push(content, None, 1);
        let id = app.state.clips.iter().next().unwrap().id;
        app.perform(&mut host, Action::PinClip(id, true));
        app.stop(&mut host);
        let mut again = App::new(Folders::under(&folder));
        again.start(&mut host);
        assert_eq!(again.state.clips.len(), 1);
        assert!(again.state.clips.get(id).is_some_and(|entry| entry.pinned));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn copies_from_ignored_apps_and_secrets_are_not_kept() {
        let (mut app, mut host, folder) = start("ignored");
        app.state.settings.clipboard.ignore_apps = vec!["Secret Notes".into()];
        copy(&mut app, &mut host, "one", "secret notes", false);
        assert!(
            app.state.clips.is_empty(),
            "the app is ignored, whatever its case"
        );
        copy(&mut app, &mut host, "two", "Mail", true);
        assert!(app.state.clips.is_empty(), "a concealed copy is a secret");
        app.state.settings.clipboard.skip_secrets = false;
        copy(&mut app, &mut host, "two", "Mail", true);
        copy(&mut app, &mut host, "three", "Mail", false);
        copy(&mut app, &mut host, "three", "Mail", false);
        assert_eq!(
            app.state.clips.len(),
            2,
            "the same thing twice is one entry"
        );
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn choosing_an_entry_copies_it_and_closes_the_panel() {
        let (mut app, mut host, folder) = start("chosen");
        copy(&mut app, &mut host, "hello", "Mail", false);
        let id = app.state.clips.iter().next().unwrap().id;
        let now = host.now();
        app.shell
            .open(&app.state, Some(View::Page(Page::Clipboard)), true, now);
        assert!(app.shell.is_open());
        app.perform(&mut host, Action::UseClip(id));
        assert_eq!(host.clipboard, Some(Clip::Text("hello".into())));
        assert!(!app.shell.is_open());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn files_have_a_picture_while_they_are_on_the_shelf() {
        let (mut app, mut host, folder) = start("pictures");
        app.perform(&mut host, Action::Shelve(vec!["/a.png".into()]));
        app.perform(&mut host, Action::Shelve(vec!["/a.png".into()]));
        let asked = host
            .asked
            .iter()
            .filter(|asked| *asked == "picture /a.png 128");
        assert_eq!(asked.count(), 1, "it was already there the second time");
        let picture = || Some(Picture::new(Pixmap::new(1, 1)));
        for path in ["/a.png", "/b.png"] {
            let (path, picture) = (path.into(), picture());
            app.message(&mut host, Message::FilePicture { path, picture });
        }
        assert_eq!(
            app.state.pictures.len(),
            1,
            "one of them is not on the shelf"
        );
        let id = app.state.shelf.items()[0].id;
        app.perform(&mut host, Action::Unshelve(id));
        assert!(app.state.pictures.is_empty());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_request_from_outside_opens_the_panel() {
        let (mut app, mut host, folder) = start("asked");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        assert!(asks(&host, "tray true"));
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(app.shell.is_open());
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        assert_eq!(app.shell.view(), View::Settings);
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(!app.shell.is_open());
        app.message(&mut host, Message::Asked(Request::Quit));
        assert!(asks(&host, "quit"));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn shortcuts_do_nothing_while_new_ones_are_recorded() {
        let (mut app, mut host, folder) = start("recorded");
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        for _ in 0..60 {
            host.time += 1.0 / 60.0;
            app.wake(&mut host);
        }
        let body = app.shell.body(host.time);
        // The last section, and then the first shortcut in it.
        let section = Point::new(body.x + 80.0, body.y + 280.0);
        let keys = Point::new(body.right() - 60.0, body.y + 54.0);
        for at in [section, keys] {
            let (button, held) = (Button::Primary, Modifiers::default());
            app.event(&mut host, Event::Moved(at));
            let press = Event::Pressed {
                button,
                clicks: 1,
                held,
            };
            app.event(&mut host, press);
            app.event(&mut host, Event::Released(button));
        }
        assert_eq!(app.shell.keyboard(), Keyboard::Recording);
        assert_eq!(host.asked.last().unwrap(), "0 shortcuts");
        let held = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        let key = Key::Function(3);
        app.event(&mut host, Event::Key { key, held });
        assert!(app.state.settings.shortcuts.toggle.ends_with("+F3"));
        assert_eq!(host.asked.last().unwrap(), "2 shortcuts");
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn shortcuts_are_registered_again_when_they_change() {
        let (mut app, mut host, folder) = start("shortcuts");
        assert!(
            host.asked.contains(&"2 shortcuts".to_string()),
            "{:?}",
            host.asked
        );
        let keys = serde_json::json!("Cmd+Shift+H");
        app.perform(&mut host, Action::Set("shortcuts.hide", keys));
        assert_eq!(host.asked.last().map(String::as_str), Some("3 shortcuts"));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn opening_at_login_follows_the_setting() {
        let (mut app, mut host, folder) = start("login");
        app.state.settings.general.launch_at_login = true;
        let mut again = App::new(Folders::under(&folder));
        again.state.settings.general.launch_at_login = true;
        again.start(&mut host);
        assert!(
            !again.state.settings.general.launch_at_login,
            "the system says it does not"
        );
        app.perform(
            &mut host,
            Action::Set("general.launch_at_login", serde_json::json!(true)),
        );
        assert!(host.asked.contains(&"login true".to_string()));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn nothing_is_measured_while_the_computer_rests() {
        let (mut app, mut host, folder) = start("rests");
        let now = host.now();
        app.shell
            .open(&app.state, Some(View::Page(Page::Stats)), true, now);
        app.wake(&mut host);
        host.asked.clear();
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(
            host.asked,
            ["stats off", "battery false", "clipboard false"]
        );
        host.asked.clear();
        app.message(&mut host, Message::System(SystemEvent::Active));
        assert_eq!(
            host.asked,
            ["stats every 2s", "battery true", "clipboard true"]
        );
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn full_screen_hides_the_panel_until_it_is_asked_for() {
        let (mut app, mut host, folder) = start("fullscreen");
        app.message(&mut host, Message::System(SystemEvent::FullScreen(true)));
        assert!(app.shell.is_hidden());
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(app.shell.is_open() && !app.shell.is_hidden());
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(app.shell.is_hidden(), "closed again, it hides again");
        app.message(&mut host, Message::System(SystemEvent::FullScreen(false)));
        assert!(!app.shell.is_hidden());
        app.message(&mut host, Message::Asked(Request::Hide));
        assert!(app.shell.is_hidden(), "asked to, it hides anywhere");
        app.message(&mut host, Message::Asked(Request::Hide));
        assert!(!app.shell.is_hidden());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn clicks_elsewhere_are_watched_while_it_is_open() {
        let (mut app, mut host, folder) = start("clicks");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        assert!(!asks(&host, "clicks true"));
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(asks(&host, "clicks true"));
        app.event(&mut host, Event::PressedOutside);
        assert!(!app.shell.is_open());
        assert_eq!(host.asked.last().map(String::as_str), Some("clicks false"));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn settings_come_back_as_they_were_saved() {
        let folder = std::env::temp_dir().join(format!("oriel-test-{}", std::process::id()));
        let path = folder.join("deep/settings.json");
        let mut settings = Settings::default();
        settings.panel.width = 777.0;
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).panel.width, 777.0);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            load(&path),
            Settings::default(),
            "no file means the defaults"
        );
    }

    #[test]
    fn the_display_with_a_notch_wins() {
        let screen = |notch| Screen {
            size: Size {
                w: 1000.0,
                h: 600.0,
            },
            scale: 2.0,
            notch,
        };
        let displays = [
            Display {
                name: "Outside".into(),
                screen: screen(None),
                main: true,
            },
            Display {
                name: "Built-in".into(),
                screen: screen(Some(oriel_draw::Rect::new(400.0, 0.0, 200.0, 32.0))),
                main: false,
            },
        ];
        let mut app = App::new(Folders::under(Path::new("/nonexistent")));
        app.choose_display(&displays);
        assert_eq!(app.display, 1);
        assert_eq!(app.state.screens, ["Outside", "Built-in"]);
        app.state.settings.panel.screen = "Outside".into();
        app.choose_display(&displays);
        assert_eq!(app.display, 0);
    }
}
