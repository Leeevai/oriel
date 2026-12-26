//! Windows: a program that is only in its one window.

mod apps;
mod camera;
mod clipboard;
mod com;
mod counters;
mod drag;
pub(crate) mod drives;
mod drop;
mod events;
mod files;
mod frames;
pub(crate) mod gpu;
mod keys;
mod login;
mod media;
mod pictures;
pub(crate) mod pipe;
mod power;
mod preferences;
mod programs;
mod reader;
mod registry;
mod screens;
mod session;
mod share;
mod sound;
mod surface;
mod tray;
mod window;

use crate::{
    Clip, Display, Frame, Handler, Host, Lens, Message, Preferences, Proxy, Request, Trash, Wanted,
    clock::Clock,
    gate::Gate,
    runtime::{self, Runtime},
    sampler::Sampler,
};
use jiff::civil::Date;
use oriel_core::media::MediaCommand;
use oriel_draw::{Point, Rect};
use oriel_ui::{Button, Event, Keyboard, Modifiers, Pointer, spoken::Spoken};
use serde_json::Value;
use std::{
    cell::Cell,
    ops::Range,
    sync::mpsc::{Receiver, channel},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT},
        Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType},
        System::{
            Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, CONSOLE_MODE, GetConsoleMode, GetStdHandle,
                STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
            },
            Ole::OleInitialize,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::VK_F4,
            WindowsAndMessaging::{
                DispatchMessageW, GetCursorPos, GetMessageW, MSG, PostMessageW, TranslateMessage,
            },
        },
    },
    core::w,
};

/// What is to happen within this many seconds waits for the next frame. The
/// timers of the system are not any more exact than this.
const SOON: f64 = 0.02;

/// How long a click on the icon in the taskbar can take, in seconds. When it is
/// pressed, that is a click next to the panel, which closes.
const CLICK: f64 = 0.6;
/// For how many seconds what the system said about preferences is good.
const FRESH: f64 = 30.0;

/// Prints to the console that the program was started from, if there is one. What
/// goes to a file or to another program still goes there.
pub(crate) fn use_console() {
    let ways = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    let before = ways.map(|way| unsafe { GetStdHandle(way) });
    // That turns both to the console, wherever they went before.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.ok();
    for (way, handle) in ways.into_iter().zip(before) {
        let Some(handle) = handle.ok().filter(|handle| !handle.is_invalid()) else {
            continue;
        };
        let mut mode = CONSOLE_MODE::default();
        let is_console = unsafe { GetConsoleMode(handle, &mut mode) }.is_ok();
        if !is_console && unsafe { GetFileType(handle) } != FILE_TYPE_UNKNOWN {
            unsafe { SetStdHandle(way, handle) }.ok();
        }
    }
}

/// Runs the program until its window is closed.
pub(crate) fn run(handler: Box<dyn Handler>) -> Result<(), String> {
    // Sizes are in the pixels of each screen. The system stretches nothing.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.ok();
    unsafe { OleInitialize(None) }.map_err(|error| error.message())?;
    let host = WinHost::new().map_err(|error| error.message())?;
    runtime::start(host, handler);
    let mut message = MSG::default();
    // Zero is the end, and -1 is an error.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// The window system, for the program.
pub(crate) struct WinHost {
    clock: Clock,
    displays: Vec<Display>,
    /// Which pixels of all screens together each of them has.
    places: Vec<RECT>,
    window: window::Window,
    frames: frames::Frames,
    /// The display that the window is on, or will be on when it can be seen again.
    display: usize,
    /// Where the window is: the display, and the area on it.
    placed: Option<(usize, Rect)>,
    /// Where the panel is without its shadow, from the top left of the display.
    body: Rect,
    /// Where something floats beside it, if anything does.
    beside: Rect,
    proxy: Proxy,
    pub(crate) inbox: Receiver<Message>,
    pointer: Pointer,
    mouse: events::Mouse,
    keyboard: Keyboard,
    typing: events::Typing,
    /// What the system said last about preferences, and when.
    preferences: Cell<Option<(f64, Preferences)>>,
    clipboard: clipboard::Clipboard,
    pictures: pictures::Pictures,
    share: share::Share,
    media: Option<(Gate, media::Media)>,
    camera: Option<camera::Camera>,
    speakers: Option<sound::Speakers>,
    tray: Option<tray::Tray>,
    shortcuts: keys::Shortcuts,
    observer: power::Observer,
    /// Whether clicks elsewhere are reported, as long as the panel is open.
    watching: bool,
    /// When the icon in the taskbar was used last, or a click next to the panel
    /// closed it.
    toggled: f64,
    /// The thread that measures, once something is to be measured.
    sampler: Option<Sampler>,
}

impl WinHost {
    fn new() -> windows::core::Result<Self> {
        let window = window::Window::new()?;
        let handle = window.handle();
        drop::allow(handle)?;
        let (sender, inbox) = channel();
        let number = handle.0 as isize;
        let proxy = Proxy::new(move |message| {
            if sender.send(message).is_ok() {
                let window = HWND(number as *mut _);
                let (one, other) = (WPARAM(0), LPARAM(0));
                unsafe { PostMessageW(Some(window), window::DELIVER, one, other) }.ok();
            }
        });
        let (displays, places) = screens::find();
        Ok(Self {
            clock: Clock::new(),
            displays,
            places,
            window,
            frames: frames::Frames::new(handle),
            display: 0,
            placed: None,
            body: Rect::default(),
            beside: Rect::default(),
            clipboard: clipboard::Clipboard::new(handle, proxy.clone()),
            pictures: pictures::Pictures::new(proxy.clone()),
            share: share::Share::new(handle, proxy.clone()),
            media: None,
            camera: None,
            speakers: None,
            tray: None,
            shortcuts: keys::Shortcuts::new(handle),
            observer: power::Observer::start(handle),
            watching: false,
            toggled: f64::MIN,
            proxy,
            inbox,
            pointer: Pointer::Arrow,
            mouse: events::Mouse::default(),
            keyboard: Keyboard::default(),
            typing: events::Typing::default(),
            preferences: Cell::new(None),
            sampler: None,
        })
    }

    fn sampler(&mut self) -> &Sampler {
        let proxy = self.proxy.clone();
        self.sampler.get_or_insert_with(|| Sampler::start(proxy))
    }

    fn go_to(&mut self, display: usize) {
        if std::mem::replace(&mut self.display, display) != display {
            // An application may have the whole of that screen.
            runtime::with(Runtime::screen_taken);
        }
    }

    /// A place among the pixels of all screens, in logical units from the top left
    /// of the display that the window is on.
    fn locate(&self, at: POINT) -> Option<Point> {
        let (display, _) = self.placed?;
        let scale = self.displays.get(display)?.screen.scale;
        let place = self.places.get(display)?;
        Some(Point::new(
            (at.x - place.left) as f32 / scale,
            (at.y - place.top) as f32 / scale,
        ))
    }

    /// The scale of the main display, where the taskbar is.
    fn main_scale(&self) -> f32 {
        self.displays.first().map_or(1.0, |main| main.screen.scale)
    }

    fn fit_tray(&mut self) {
        let scale = self.main_scale();
        if let Some(tray) = &mut self.tray {
            tray.fit(scale);
        }
    }

    /// Whether something can be clicked there.
    fn covers(&self, at: Point) -> bool {
        self.body.contains(at) || self.beside.contains(at)
    }

    /// Input methods show what else they can write just below the panel.
    fn suggest(&self) {
        let Some((display, area)) = self.placed else {
            return;
        };
        let scale = self.displays.get(display).map_or(1.0, |on| on.screen.scale);
        self.window.suggest_at(POINT {
            x: ((self.body.x - area.x) * scale) as i32,
            y: ((self.body.bottom() - area.y) * scale) as i32,
        });
    }
}

impl Runtime {
    /// The screen is about to show another frame.
    fn frame(&mut self) {
        if let Some(ahead) = self.host.frames.take() {
            self.host.clock.step(ahead);
            self.wake();
        }
    }

    /// Looks at the screens again, and tells the program if they changed.
    fn find_screens(&mut self) {
        let (displays, places) = screens::find();
        if displays == self.host.displays && places == self.host.places {
            return;
        }
        self.host.displays = displays;
        self.host.places = places;
        self.host.placed = None;
        self.host.fit_tray();
        self.handler.displays_changed(&mut self.host);
        self.screen_taken();
    }

    /// There is a new taskbar, which knows nothing of the old one.
    fn greet_taskbar(&mut self) {
        self.host.observer.watch_taskbar();
        if let Some(tray) = &self.host.tray {
            tray.show();
        }
    }

    /// The person changed how the system is set up.
    fn set_up(&mut self) {
        self.host.preferences.set(None);
        self.host.fit_tray();
        self.wake();
    }

    /// These keys are held now.
    fn holds(&mut self, held: Modifiers) {
        if std::mem::replace(&mut self.host.mouse.keys, held) != held {
            self.event(Event::Held(held));
        }
    }

    /// The pointer is over the window.
    fn pointed(&mut self, at: POINT, held: Modifiers) {
        self.holds(held);
        if !std::mem::replace(&mut self.host.mouse.inside, true) {
            self.host.window.await_leaving();
        }
        if let Some(at) = self.host.locate(at) {
            self.event(Event::Moved(at));
        }
    }

    /// The pointer left the window.
    fn left(&mut self) {
        self.host.mouse.inside = false;
        self.event(Event::Left);
    }

    fn pressed(&mut self, button: Button, at: POINT, time: u32, held: Modifiers) {
        let on_panel = |at: &Point| self.host.covers(*at);
        // The shadow is not a part of the panel.
        let Some(place) = self.host.locate(at).filter(on_panel) else {
            return;
        };
        self.event(Event::Moved(place));
        let clicks = self.host.mouse.press(button, at, time);
        self.host.window.capture(true);
        self.event(Event::Pressed {
            button,
            clicks,
            held,
        });
    }

    fn released(&mut self, button: Button) {
        if !self.host.mouse.release(button) {
            return;
        }
        if self.host.mouse.held.is_empty() {
            self.host.window.capture(false);
            // The pointer may be outside by now.
            self.host.window.await_leaving();
        }
        self.event(Event::Released(button));
    }

    /// Something else gets what the mouse does, such as another window that came to
    /// the front. What was pressed is not clicked then.
    fn interrupted(&mut self) {
        let held = std::mem::take(&mut self.host.mouse.held);
        if held.is_empty() {
            return;
        }
        self.left();
        for button in held {
            self.event(Event::Released(button));
        }
    }

    /// A button is pressed somewhere on the screens.
    fn pressed_anywhere(&mut self, at: POINT) {
        let at = self.host.locate(at);
        if !at.is_some_and(|at| self.host.covers(at)) {
            let was_open = self.host.watching;
            self.event(Event::PressedOutside);
            if was_open && !self.host.watching {
                self.host.toggled = self.host.now();
            }
        }
    }

    /// The icon in the taskbar was clicked.
    fn picked(&mut self) {
        let now = self.host.now();
        // The panel should not open again when this click has just closed it.
        if now - self.host.toggled > CLICK {
            self.host.toggled = now;
            self.message(Message::Asked(Request::Toggle));
        }
    }

    /// A shortcut was pressed, in whatever application.
    fn asked(&mut self, number: usize) {
        if let Some(request) = self.host.shortcuts.request(number) {
            self.message(Message::Asked(request));
        }
    }

    /// The program ends.
    fn end(&mut self) {
        self.handler.stop(&mut self.host);
        // It would stay until the pointer comes near.
        self.host.tray = None;
    }

    fn key(&mut self, code: u16, held: Modifiers) {
        let recording = match self.host.keyboard {
            Keyboard::Nothing => return,
            Keyboard::Typing => false,
            Keyboard::Recording => true,
        };
        if !recording && held.alt && code == VK_F4.0 {
            // This closes the panel, but the program goes on.
            self.event(Event::PressedOutside);
        } else if let Some(key) = events::key(code, held, recording) {
            self.event(Event::Key { key, held });
        }
    }

    fn typed(&mut self, unit: u16, held: Modifiers) {
        let text = self.host.typing.add(unit);
        // Some keys type something with Ctrl too, such as the space bar.
        let shortcut = held.control && !held.alt;
        if let Some(text) = text
            && self.host.keyboard == Keyboard::Typing
            && !shortcut
        {
            self.event(Event::Typed(text));
        }
    }

    /// Another window has the keyboard now. If it was not given back, the person went
    /// there, which is like a click there.
    fn lost_keys(&mut self) {
        if self.host.keyboard != Keyboard::Nothing {
            self.event(Event::PressedOutside);
        }
    }
}

impl Host for WinHost {
    fn now(&self) -> f64 {
        self.clock.now()
    }

    fn ahead(&self) -> f64 {
        self.clock.ahead()
    }

    fn preferences(&self) -> Preferences {
        let now = self.now();
        if let Some((asked, known)) = self.preferences.get()
            && now - asked < FRESH
        {
            return known;
        }
        let preferences = preferences::read();
        self.preferences.set(Some((now, preferences)));
        preferences
    }

    fn displays(&self) -> &[Display] {
        &self.displays
    }

    fn present(&mut self, frame: &Frame) {
        let &Frame { display, area, .. } = frame;
        (self.body, self.beside) = (frame.body, frame.beside);
        let moved = self.placed != Some((display, area));
        if !moved && frame.changed.is_empty() {
            return;
        }
        let (Some(on), Some(place)) = (self.displays.get(display), self.places.get(display)) else {
            return;
        };
        let scale = on.screen.scale;
        let at = POINT {
            x: place.left + (area.x * scale).round() as i32,
            y: place.top + (area.y * scale).round() as i32,
        };
        self.window.show(at, frame.pixels, frame.changed);
        self.placed = Some((display, area));
        self.go_to(display);
    }

    fn hide(&mut self, display: usize) {
        self.window.hide();
        self.go_to(display);
    }

    fn follow_front(&mut self, on: bool) {
        self.observer.follow(on, power::front(&self.places));
    }

    fn front_display(&mut self) -> Option<usize> {
        power::front(&self.places).map(|(_, display)| display)
    }

    fn pointer_display(&mut self) -> Option<usize> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        let has = |place: &RECT| {
            (place.left..place.right).contains(&at.x) && (place.top..place.bottom).contains(&at.y)
        };
        self.places.iter().position(has)
    }

    fn is_read(&self) -> bool {
        let listens = self.preferences().screen_reader || crate::reader::was_asked();
        if !listens && crate::reader::is_awake() {
            crate::reader::sleep();
        }
        listens
    }

    fn read_out(&mut self, spoken: Spoken) {
        let Some((display, area)) = self.placed else {
            return;
        };
        let scale = self.displays.get(display).map_or(1.0, |on| on.screen.scale);
        crate::reader::read_out(spoken, Point::new(area.x, area.y), scale);
        if !crate::reader::is_awake() {
            // It has not come here yet, but should hear the news.
            reader::prepare(self.window.handle());
        }
    }

    fn in_step(&self) -> bool {
        self.clock.in_step()
    }

    fn wake_at(&mut self, time: Option<f64>) {
        let soon = time.is_some_and(|time| time - self.clock.now() < SOON);
        self.clock.run(soon);
        self.frames.run(soon);
        match time {
            Some(time) if !soon => self.window.set_timer(time - self.clock.elapsed()),
            _ => self.window.stop_timer(),
        }
    }

    fn show_pointer(&mut self, pointer: Pointer) {
        if pointer != self.pointer {
            self.pointer = pointer;
            // Elsewhere, others choose its shape.
            if self.mouse.inside {
                window::show_pointer(pointer);
            }
        }
    }

    fn take_keys(&mut self, needed: Keyboard) {
        if needed != self.keyboard {
            self.keyboard = needed;
            self.window.take_keys(needed);
        }
    }

    fn proxy(&self) -> Proxy {
        self.proxy.clone()
    }

    fn watch_media(&mut self, on: bool, trace: bool) {
        if !on {
            self.media = None;
        } else if self.media.is_none() {
            let (gate, proxy) = Gate::new(self.proxy());
            self.media = Some((gate, media::Media::start(proxy, trace)));
        }
    }

    fn media(&mut self, command: MediaCommand) {
        if let Some((_, media)) = &self.media {
            media.send(command);
        }
    }

    fn find_apps(&mut self) {
        apps::find(self.proxy());
    }

    fn app_name(&self, id: &str) -> String {
        apps::name(id)
    }

    fn show_app(&mut self, id: &str) {
        apps::show(id);
    }

    fn quit(&mut self) {
        self.window.close();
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
        self.clipboard.watch(on);
    }

    // The calendar of Windows is only for programs from its store. Those that a
    // link leads to work here too.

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

    fn boot_names(&self) -> Vec<String> {
        vec![session::name()]
    }

    fn copy(&mut self, clip: &Clip) {
        self.clipboard.write(clip);
    }

    fn paste(&mut self) -> Option<String> {
        clipboard::text(self.window.handle())
    }

    fn open(&mut self, path: &str) {
        files::open(path);
    }

    fn open_link(&mut self, link: &str) {
        files::open_link(link);
    }

    fn reveal(&mut self, path: &str) {
        files::reveal(path);
    }

    fn trash(&self) -> Trash {
        files::trash
    }

    fn picture_of(&mut self, path: &str, side: usize) {
        self.pictures.ask(path, side);
    }

    fn share(&mut self, paths: &[String]) -> Result<(), String> {
        self.share.offer(paths);
        Ok(())
    }

    fn drag(&mut self, paths: &[String]) {
        drag::begin(self.window.handle(), paths);
    }

    // There is nothing in these computers that could tap.
    fn tap(&mut self) {}

    fn ring(&mut self) {
        // The person may have chosen another sound for this, or none.
        let sound = w!("Notification.Reminder");
        let _ = unsafe { PlaySoundW(sound, None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) };
    }

    fn show_tray(&mut self, on: bool) {
        if !on {
            self.tray = None;
        } else if self.tray.is_none() {
            self.tray = Some(tray::Tray::new(self.window.handle(), self.main_scale()));
        }
    }

    fn shortcuts(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
        self.shortcuts.set(wanted)
    }

    fn open_at_login(&mut self, on: bool) -> Result<(), String> {
        login::set(login::NAME, on)
    }

    fn opens_at_login(&self) -> bool {
        login::is_on(login::NAME)
    }

    fn watch_clicks(&mut self, on: bool) {
        self.watching = on;
        self.window.watch_mice(on);
        if on {
            // It opens. Others may have come above it since.
            self.window.raise();
        }
    }

    fn suits(&self) -> Vec<(&'static str, Value)> {
        // Windows have their titles and tabs at the top of the screen.
        vec![("panel.hide_idle", true.into())]
    }
}
