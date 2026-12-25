//! The program: the interface, the state it shows, and what it does for it.

use oriel_core::settings::Settings;
use oriel_draw::{Pixmap, Size};
use oriel_platform::{Display, Event, Folders, Handler, Host, Message};
use oriel_ui::{Action, Cover, Screen, Shell, State};
use std::{
    fs, io,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// How long changes to the settings wait before they are written, in seconds.
const SAVE_DELAY: f64 = 1.0;
/// The longest side artwork is kept at, in pixels.
const ARTWORK_SIDE: usize = 512;

pub struct App {
    state: State,
    shell: Shell,
    pixels: Pixmap,
    /// Which display the panel is on.
    display: usize,
    folders: Folders,
    /// When the settings are to be written, if they changed.
    save_at: Option<f64>,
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
        }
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
        if let Some(display) = displays.get(index) {
            self.state.screen = display.screen;
        }
    }

    /// Brings the window up to date with everything that happened.
    fn flush(&mut self, host: &mut dyn Host) {
        let now = host.now();
        self.keep_time(host);
        for action in self.shell.take_actions() {
            self.perform(host, action);
        }
        let window = self.shell.window(&self.state, now);
        let changed = self.shell.paint(&self.state, &mut self.pixels, now);
        host.place(self.display, window);
        if !changed.is_empty() {
            host.present(&self.pixels, &changed);
        }
        host.show_pointer(self.shell.pointer());
        host.take_keys(self.shell.wants_keys());
        host.wake_at(self.next_wake(now));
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
                }
            }
            Action::Media(command) => {
                host.media(command);
            }
            _ => {}
        }
    }

    /// When something has to happen next.
    fn next_wake(&self, _now: f64) -> Option<f64> {
        let wakes = [self.shell.next_wake(), self.save_at];
        wakes.into_iter().flatten().min_by(f64::total_cmp)
    }

    fn save_if_due(&mut self, now: f64) {
        if self.save_at.is_some_and(|at| at <= now) {
            self.save_at = None;
            if let Err(error) = save(&self.folders.settings_file(), &self.state.settings) {
                eprintln!("oriel: could not save the settings: {error}");
            }
        }
    }
}

impl Handler for App {
    fn start(&mut self, host: &mut dyn Host) {
        self.choose_display(host.displays());
        host.watch_media(self.state.settings.player.enabled);
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn event(&mut self, host: &mut dyn Host, event: Event) {
        self.shell.handle(&self.state, Some(event), host.now());
        self.flush(host);
    }

    fn message(&mut self, host: &mut dyn Host, message: Message) {
        match message {
            Message::Media { state, artwork } => {
                self.state.media = state;
                match artwork {
                    Some(bytes) => decode(bytes, host.proxy()),
                    None => self.state.cover = None,
                }
            }
            Message::Cover(cover) => self.state.cover = cover,
            Message::Note(_) => {}
        }
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn wake(&mut self, host: &mut dyn Host) {
        let now = host.now();
        self.save_if_due(now);
        self.flush(host);
    }

    fn displays_changed(&mut self, host: &mut dyn Host) {
        self.choose_display(host.displays());
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn stop(&mut self, host: &mut dyn Host) {
        if self.save_at.is_some() {
            self.save_at = Some(0.0);
            self.save_if_due(host.now());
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
        app.state.settings.panel.screen = "Outside".into();
        app.choose_display(&displays);
        assert_eq!(app.display, 0);
    }
}
