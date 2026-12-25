//! Linux: a loop that waits for the window system, for other threads and for the
//! time, and sleeps in between.

mod bus;
mod camera;
mod clipboard;
mod desktop;
mod dragged;
mod entries;
mod files;
mod formats;
mod icons;
mod keyboard;
mod locale;
mod login;
mod mail;
mod memory;
mod pictures;
mod sound;
mod suits;
mod wayland;
mod x11;

use crate::{
    Clip, Display, Frame, Handler, Host, Lens, Message, Preferences, Proxy, Request, Wanted,
    clock::Clock, sampler::Sampler, zone,
};
use bus::{Bus, Order, Page};
use clipboard::{Clipboard, Keeper};
use desktop::{Desktop, News};
use jiff::civil::Date;
use mail::{Inbox, mailbox};
use oriel_core::{keys::Chord, launcher::App, media::MediaCommand};
use oriel_draw::Point;
use oriel_ui::{Keyboard, Pointer, spoken::Spoken};
use serde_json::Value;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::{
    env, fs,
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// What the desktop knows this program as, which is also the name of its file
/// among the applications.
pub(crate) const ID: &str = "io.github.leeevai.Oriel";
/// What is to happen within this many seconds waits for the display to ask for
/// the next frame. A frame takes 0.0167 seconds on most displays.
const SOON: f64 = 0.016;

/// Runs the program until it quits, or until the session ends.
pub(crate) fn run(mut handler: Box<dyn Handler>) -> Result<(), String> {
    let mut host = LinuxHost::new()?;
    handler.start(&mut host);
    let done = turn(&mut host, &mut *handler);
    handler.stop(&mut host);
    done
}

/// Goes on until somebody wants the program to end.
fn turn(host: &mut LinuxHost, handler: &mut dyn Handler) -> Result<(), String> {
    let mut news = Vec::new();
    while !host.ends() {
        host.desktop.read(&mut news)?;
        let mut idle = news.is_empty();
        for item in news.drain(..) {
            match item {
                News::Event(event) => handler.event(host, event),
                News::Message(message) => handler.message(host, message),
                News::Frame(ahead) => {
                    host.clock.step(ahead);
                    handler.wake(host);
                }
                News::Displays => handler.displays_changed(host),
            }
        }
        while let Some(message) = host.inbox.next() {
            idle = false;
            handler.message(host, message);
        }
        if host.wake.is_some_and(|due| due <= host.clock.elapsed()) {
            idle = false;
            host.wake = None;
            handler.wake(host);
        }
        // Whatever was done may have led to more. Only sleep if there was nothing.
        if idle {
            host.wait()?;
        }
    }
    Ok(())
}

/// The window system and the rest of the desktop, for the program.
struct LinuxHost {
    clock: Clock,
    desktop: Box<dyn Desktop>,
    /// The display that the window is on, and the place of its top left there.
    display: usize,
    from: Point,
    /// When the program wants to be woken, unless the display does it.
    wake: Option<f64>,
    proxy: Proxy,
    inbox: Inbox<Message>,
    /// Set by a signal that asks the program to end.
    asked_to_end: Arc<AtomicBool>,
    quits: bool,
    pointer: Pointer,
    keyboard: Keyboard,
    clicks: bool,
    clipboard: Clipboard,
    watches_clipboard: bool,
    camera: Option<camera::Camera>,
    speakers: Option<sound::Speakers>,
    locale: locale::Locale,
    bus: Bus,
    sampler: Option<Sampler>,
    pictures: pictures::Pictures,
}

impl LinuxHost {
    fn new() -> Result<Self, String> {
        let (post, inbox) = mailbox()?;
        let asked_to_end = Arc::new(AtomicBool::new(false));
        for signal in [SIGTERM, SIGINT, SIGHUP] {
            let ring = post.ring().map_err(|error| error.to_string())?;
            signal_hook::flag::register(signal, asked_to_end.clone())
                .and_then(|_| signal_hook::low_level::pipe::register(signal, ring))
                .map_err(|error| error.to_string())?;
        }
        let proxy = Proxy::new(move |message| post.send(message));
        // X11 also works in most sessions with Wayland, but not as well.
        let (desktop, keeper): (Box<dyn Desktop>, Keeper) = match wayland::Wayland::connect() {
            Some(desktop) => {
                let front = desktop.front();
                let keep = move |orders: &Inbox<_>, proxy: &Proxy| {
                    wayland::clipboard::keep(orders, proxy, &front)
                };
                (Box::new(desktop), Arc::new(keep))
            }
            None => (
                Box::new(x11::X11::connect()?),
                Arc::new(x11::clipboard::keep),
            ),
        };
        Ok(Self {
            clock: Clock::new(),
            desktop,
            display: 0,
            from: Point::default(),
            wake: None,
            bus: Bus::new(proxy.clone()),
            clipboard: Clipboard::new(keeper, proxy.clone()),
            watches_clipboard: false,
            camera: None,
            speakers: None,
            proxy,
            inbox,
            asked_to_end,
            quits: false,
            pointer: Pointer::Arrow,
            keyboard: Keyboard::Nothing,
            clicks: false,
            locale: locale::Locale::read(),
            sampler: None,
            pictures: pictures::Pictures::default(),
        })
    }

    fn ends(&self) -> bool {
        self.quits || self.asked_to_end.load(Ordering::Relaxed)
    }

    /// Sleeps until something happens, or until it is time for something.
    fn wait(&mut self) -> Result<(), String> {
        let wake = self.wake.map(|due| (due - self.clock.elapsed()).max(0.0));
        let read = self.desktop.due().map(|due| {
            let left = due.saturating_duration_since(Instant::now());
            left.as_secs_f64()
        });
        let left = [wake, read].into_iter().flatten().reduce(f64::min);
        // A little late is better than twice.
        let left = left.map(|left| Duration::from_secs_f64(left.min(1e6)));
        let left = left.map(|left| left + Duration::from_micros(200));
        self.inbox.wait(self.desktop.wire(), left)
    }

    fn sampler(&mut self) -> &Sampler {
        let proxy = self.proxy.clone();
        self.sampler.get_or_insert_with(|| Sampler::start(proxy))
    }
}

impl Host for LinuxHost {
    fn now(&self) -> f64 {
        self.clock.now()
    }

    fn ahead(&self) -> f64 {
        self.clock.ahead()
    }

    fn preferences(&self) -> Preferences {
        let desktop = self.bus.taste();
        Preferences {
            offset: zone::offset_at(zone::utc()),
            twelve_hours: desktop.twelve_hours.unwrap_or(self.locale.twelve_hours),
            region: self.locale.region,
            first_day: self.locale.first_day,
            reduce_motion: desktop.reduce_motion,
            more_contrast: desktop.more_contrast,
            screen_reader: self.bus.is_read(),
        }
    }

    fn displays(&self) -> &[Display] {
        self.desktop.displays()
    }

    fn present(&mut self, frame: &Frame) {
        self.display = frame.display;
        self.from = Point::new(frame.area.x, frame.area.y);
        self.desktop.present(frame);
    }

    fn hide(&mut self, display: usize) {
        self.desktop.hide(display);
    }

    fn follow_front(&mut self, on: bool) {
        self.desktop.follow_front(on);
    }

    fn front_display(&mut self) -> Option<usize> {
        self.desktop.front_display()
    }

    fn pointer_display(&mut self) -> Option<usize> {
        self.desktop.pointer_display()
    }

    fn is_read(&self) -> bool {
        self.bus.is_read()
    }

    fn read_out(&mut self, spoken: Spoken) {
        let corner = self.desktop.corner(self.display);
        let scale = self.displays().get(self.display).map(|on| on.screen.scale);
        self.bus.read_out(Page {
            spoken,
            from: self.from,
            // Without that corner, the desktop does not count in pixels either.
            scale: scale.filter(|_| corner.is_some()).unwrap_or(1.0),
            corner: corner.unwrap_or_default(),
            has_keys: self.keyboard != Keyboard::Nothing,
        });
    }

    fn in_step(&self) -> bool {
        self.clock.in_step()
    }

    fn wake_at(&mut self, time: Option<f64>) {
        let soon = time.is_some_and(|time| time - self.clock.now() < SOON);
        self.clock.run(soon);
        self.desktop.animate(soon);
        self.wake = time.filter(|_| !soon);
    }

    fn show_pointer(&mut self, pointer: Pointer) {
        if pointer != self.pointer {
            self.pointer = pointer;
            self.desktop.show_pointer(pointer);
        }
    }

    fn take_keys(&mut self, needed: Keyboard) {
        if needed != self.keyboard {
            self.keyboard = needed;
            self.desktop.take_keys(needed);
        }
    }

    fn proxy(&self) -> Proxy {
        self.proxy.clone()
    }

    fn watch_media(&mut self, on: bool, trace: bool) {
        self.bus.send(Order::WatchMedia { on, trace });
    }

    fn media(&mut self, command: MediaCommand) {
        self.bus.send(Order::Media(command));
    }

    fn find_apps(&mut self) {
        let proxy = self.proxy();
        let find = move || {
            let entries = entries::all(&entries::data_folders()).into_iter();
            let apps = entries.filter(|entry| entry.listed).filter_map(|entry| {
                let path = entry.path.into_os_string().into_string().ok()?;
                Some(App {
                    name: entry.name,
                    path,
                })
            });
            proxy.send(Message::Apps(apps.collect()));
        };
        let thread = std::thread::Builder::new().name("apps".into());
        thread.spawn(find).ok();
    }

    fn app_name(&self, id: &str) -> String {
        let entry = entries::find(&entries::data_folders(), id);
        let last = || id.rsplit('.').next().unwrap_or(id).to_owned();
        entry.map_or_else(last, |entry| entry.name)
    }

    fn show_app(&mut self, id: &str) {
        self.bus.send(Order::Raise(id.to_owned()));
    }

    fn quit(&mut self) {
        self.quits = true;
    }

    fn watch_stats(&mut self, wanted: Option<Wanted>) {
        if wanted.is_some() || self.sampler.is_some() {
            self.sampler().stats(wanted);
        }
    }

    fn watch_battery(&mut self, on: bool) {
        if on || self.sampler.is_some() {
            self.sampler().battery(on);
        }
    }

    fn check_battery(&mut self) {
        if let Some(sampler) = &self.sampler {
            sampler.check_battery();
        }
    }

    fn watch_sound(&mut self, on: bool) {
        self.speakers = on.then(|| sound::Speakers::start(self.proxy()));
    }

    fn watch_clipboard(&mut self, on: bool) {
        if on != self.watches_clipboard {
            self.watches_clipboard = on;
            self.clipboard.watch(on);
        }
    }

    // There is no calendar that all desktops share. Links to calendars work.
    fn check_calendar(&mut self) {}

    fn ask_calendar(&mut self) {}

    fn watch_calendar(&mut self, _days: Option<Range<Date>>) {}

    fn watch_camera(&mut self, lens: Option<&Lens>) {
        let same = |lens| self.camera.as_ref().is_some_and(|on| on.change(lens));
        if lens.is_some_and(same) {
            return;
        }
        // One has to be off before another one goes on.
        self.camera = None;
        self.camera = lens.map(|lens| camera::Camera::start(lens, self.proxy()));
    }

    fn boot_id(&self) -> String {
        let id = fs::read_to_string("/proc/sys/kernel/random/boot_id");
        id.map_or_else(|_| "unknown".into(), |id| id.trim().to_owned())
    }

    fn copy(&mut self, clip: &Clip) {
        self.clipboard.copy(clip.clone());
    }

    fn paste(&mut self) -> Option<String> {
        self.clipboard.paste()
    }

    fn open(&mut self, path: &str) {
        let token = self.desktop.token();
        files::open(path, token.as_deref());
    }

    fn open_link(&mut self, link: &str) {
        self.open(link);
    }

    fn reveal(&mut self, path: &str) {
        self.bus.send(Order::Reveal(path.to_owned()));
    }

    fn trash(&mut self, path: &str) -> Result<(), String> {
        files::trash(path)
    }

    fn picture_of(&mut self, path: &str, side: usize) {
        self.pictures.ask(path, side, self.proxy.clone());
    }

    fn share(&mut self, paths: &[String]) -> Result<(), String> {
        files::share(paths)?;
        self.proxy.send(Message::Taken(paths.to_vec()));
        Ok(())
    }

    fn drag(&mut self, paths: &[String]) {
        self.desktop.drag(paths);
    }

    // No touchpad driver on Linux can tap back.
    fn tap(&mut self) {}

    fn ring(&mut self) {
        files::ring();
    }

    fn show_tray(&mut self, on: bool) {
        self.bus.send(Order::Tray(on));
    }

    fn shortcuts(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
        let wanted = wanted.iter().filter(|(_, keys)| !keys.trim().is_empty());
        let (mut chords, mut names, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for (request, keys) in wanted {
            match Chord::parse(keys) {
                Some(chord) => {
                    chords.push((request.clone(), chord));
                    names.push(keys);
                }
                None => failed.push(keys.clone()),
            }
        }
        if let Some(taken) = self.desktop.shortcuts(&chords) {
            let all = chords.iter().zip(names);
            let lost = all.filter(|((_, chord), _)| taken.contains(chord));
            failed.extend(lost.map(|(_, keys)| keys.clone()));
        } else {
            // The desktop asks the person, and the answer comes some time later.
            self.bus.send(Order::Shortcuts(chords));
        }
        for keys in &failed {
            eprintln!("oriel: cannot register the shortcut {keys}");
        }
        failed
    }

    fn open_at_login(&mut self, on: bool) -> Result<(), String> {
        login::set(on)
    }

    fn opens_at_login(&self) -> bool {
        login::is_on()
    }

    fn watch_clicks(&mut self, on: bool) {
        if on != self.clicks {
            self.clicks = on;
            self.desktop.watch_clicks(on);
        }
    }

    fn suits(&self) -> Vec<(&'static str, Value)> {
        suits::settings(&env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
    }
}
