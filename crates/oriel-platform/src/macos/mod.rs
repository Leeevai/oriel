//! macOS: an application without a Dock icon, and its one window.

mod apps;
mod boot;
mod calendar;
mod camera;
mod clipboard;
mod events;
mod front;
mod keys;
mod layout;
mod login;
mod media;
mod pasteboard;
mod pictures;
mod power;
mod present;
pub(crate) mod registry;
mod screens;
mod share;
mod signals;
mod sound;
mod tray;
mod window;

use crate::{
    Clip, Display, Frame, Handler, Host, Lens, Message, Preferences, Proxy, Request, Trash, Wanted,
    clock::Clock,
    gate::Gate,
    reader,
    rest::Rest,
    runtime::{self, Runtime, with},
    sampler::Sampler,
    zone,
};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use jiff::civil::{Date, Weekday};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSEvent, NSEventMask,
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
    NSHapticFeedbackPerformer, NSPasteboard, NSRunningApplication, NSSound, NSWorkspace,
};
use objc2_foundation::{
    NSCalendar, NSDateFormatter, NSDateFormatterStyle, NSFileManager, NSLocale, NSObjectProtocol,
    NSRect, NSTimer, ns_string,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange, CATransaction};
use oriel_core::{
    media::MediaCommand,
    region::{Region, has_month_first},
};
use oriel_draw::{Point, Rect};
use oriel_ui::{Keyboard, Pointer, spoken::Spoken};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    ptr::NonNull,
    sync::mpsc::{Receiver, channel},
};

/// What is to happen within this many seconds waits for the display to ask for
/// the next frame. A frame takes 0.0167 seconds on most displays.
const SOON: f64 = 0.016;

/// How often to look for the pointer while the panel is open, in seconds.
const LOOKS: f64 = 0.5;

/// Runs the program as an application that only lives in its window.
pub(crate) fn run(handler: Box<dyn Handler>) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("the program has to start on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = Delegate::new(mtm, handler);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
    Ok(())
}

/// Ends the application, which lets the program write what it has not written yet.
fn end() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).terminate(None);
    }
}

struct DelegateIvars {
    /// The program, until the application has started.
    handler: RefCell<Option<Box<dyn Handler>>>,
}

define_class!(
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielDelegate"]
    #[ivars = DelegateIvars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &objc2_foundation::NSNotification) {
            let Some(handler) = self.ivars().handler.borrow_mut().take() else {
                return;
            };
            let host = MacHost::new(self.mtm());
            runtime::start(host, handler);
        }

        /// Nobody can start a second one: opening it once more leads here.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn opened_again(&self, _app: &NSApplication, _visible: bool) -> bool {
            with(|runtime| runtime.message(Message::Asked(Request::Open)));
            false
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &objc2_foundation::NSNotification) {
            with(|runtime| runtime.handler.stop(&mut runtime.host));
        }

        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn screens_changed(&self, _notification: &objc2_foundation::NSNotification) {
            with(|runtime| {
                let host = &mut runtime.host;
                let (displays, places) = screens::find(host.mtm);
                // It also says this when the Dock moves, or a display can be brighter.
                let same = displays == host.displays && places == host.places;
                (host.displays, host.places) = (displays, places);
                // It may have moved the window, or the display that this is on.
                if let Some((display, area)) = host.placed
                    && let Some(place) = host.places.get(display)
                {
                    host.window.place(*place, area);
                }
                if !same {
                    runtime.handler.displays_changed(host);
                    power::follow_full_screen();
                }
            });
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, handler: Box<dyn Handler>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            handler: RefCell::new(Some(handler)),
        });
        unsafe { msg_send![super(this), init] }
    }
}

/// The window system, for the program.
pub(crate) struct MacHost {
    mtm: MainThreadMarker,
    clock: Clock,
    displays: Vec<Display>,
    /// Where each display is, in the system's own coordinates.
    places: Vec<NSRect>,
    window: window::Window,
    /// The display that the window is on, or will be on when it can be seen again.
    display: usize,
    /// Where the window is: the display, and the area on it.
    placed: Option<(usize, Rect)>,
    timer: Option<Retained<NSTimer>>,
    link: Option<Retained<CADisplayLink>>,
    proxy: Proxy,
    pub(crate) inbox: Receiver<Message>,
    pointer: Pointer,
    keyboard: Keyboard,
    /// What the system said, and when it was last asked.
    preferences: Cell<(f64, Preferences)>,
    /// How dates and numbers are written, until the system says that this changed.
    region: Cell<Option<Region>>,
    media: Option<(Gate, media::Helper)>,
    /// The thread that measures, once something is to be measured.
    sampler: Option<Sampler>,
    clipboard: Option<clipboard::Watcher>,
    calendar: Option<calendar::Watcher>,
    camera: Option<camera::Camera>,
    speakers: Option<sound::Speakers>,
    tray: Option<tray::Tray>,
    shortcuts: Option<keys::Shortcuts>,
    /// What the system is asked to tell about itself.
    _power: power::Observers,
    /// Why nobody can see the panel, if that is so.
    rest: Rest,
    _signals: signals::Signals,
    /// Whether the window was ordered out, for an empty area.
    hidden: bool,
    /// Whether an application has the whole screen the window is on.
    full: bool,
    /// Whether to tell when somebody goes to another window, the one that they were in
    /// last, and its display.
    follows: bool,
    worked: Option<(i64, usize)>,
    /// What watches for clicks in other applications.
    clicks: Option<Retained<AnyObject>>,
    /// What looks for the pointer meanwhile.
    looks: Option<Retained<NSTimer>>,
    front: front::Front,
}

/// Does something after so many seconds, once or again and again.
fn after(seconds: f64, again: bool, what: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| what());
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, again, &block) }
}

impl MacHost {
    fn new(mtm: MainThreadMarker) -> Self {
        let (sender, inbox) = channel();
        let proxy = Proxy::new(move |message| {
            if sender.send(message).is_ok() {
                DispatchQueue::main().exec_async(|| with(Runtime::deliver));
            }
        });
        let (displays, places) = screens::find(mtm);
        Self {
            mtm,
            clock: Clock::new(),
            displays,
            places,
            window: window::Window::new(mtm),
            display: 0,
            placed: None,
            timer: None,
            link: None,
            proxy,
            inbox,
            pointer: Pointer::Arrow,
            keyboard: Keyboard::default(),
            preferences: Cell::new((f64::MIN, Preferences::default())),
            region: Cell::new(None),
            media: None,
            sampler: None,
            clipboard: None,
            calendar: None,
            camera: None,
            speakers: None,
            tray: None,
            shortcuts: None,
            _power: power::Observers::start(mtm),
            rest: Rest::default(),
            _signals: signals::Signals::start(),
            hidden: false,
            full: false,
            follows: false,
            worked: None,
            clicks: None,
            looks: None,
            front: front::Front::default(),
        }
    }

    fn sampler(&mut self) -> &Sampler {
        let proxy = self.proxy.clone();
        self.sampler.get_or_insert_with(|| Sampler::start(proxy))
    }

    fn go_to(&mut self, display: usize) {
        if std::mem::replace(&mut self.display, display) != display {
            // An application may have the whole of that screen.
            power::follow_full_screen();
        }
    }

    fn stop_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
    }

    /// Runs frames along with the display, or stops doing so.
    fn animate(&mut self, on: bool) {
        self.clock.run(on);
        if !on && self.link.is_none() {
            return;
        }
        let link = self.link.get_or_insert_with(|| self.window.display_link());
        if link.isPaused() == on {
            if on {
                // As fast as the display can, which may be another one by now.
                let rate = self.window.rate();
                let range = CAFrameRateRange::new(rate.min(60.0), rate, rate);
                link.setPreferredFrameRateRange(range);
            }
            link.setPaused(!on);
        }
    }
}

impl Host for MacHost {
    fn now(&self) -> f64 {
        self.clock.now()
    }

    fn ahead(&self) -> f64 {
        self.clock.ahead()
    }

    fn preferences(&self) -> Preferences {
        let (asked, mut preferences) = self.preferences.get();
        let now = self.now();
        if now - asked >= 30.0 {
            preferences = read_preferences();
            self.preferences.set((now, preferences));
        }
        let region = self.region.get().unwrap_or_else(read_region);
        self.region.set(Some(region));
        preferences.region = region;
        // This takes no time, and clocks have to be right as soon as somebody arrives.
        preferences.offset = zone::offset_at(zone::utc());
        preferences
    }

    fn displays(&self) -> &[Display] {
        &self.displays
    }

    fn present(&mut self, frame: &Frame) {
        let &Frame { display, area, .. } = frame;
        let moved = self.placed != Some((display, area));
        if !moved && frame.changed.is_empty() {
            return;
        }
        let Some(on) = self.displays.get(display) else {
            return;
        };
        CATransaction::begin();
        // Everything moves by itself. The system would add slow fades to that.
        CATransaction::setDisableActions(true);
        if moved && let Some(place) = self.places.get(display) {
            self.window.place(*place, area);
            self.placed = Some((display, area));
        }
        if !frame.changed.is_empty() {
            let parts = window::parts(area, frame.body, frame.beside);
            self.window
                .show(frame.pixels, frame.changed, on.screen.scale, parts);
        }
        CATransaction::commit();
        if std::mem::take(&mut self.hidden) {
            self.window.set_hidden(false);
        }
        self.go_to(display);
    }

    fn hide(&mut self, display: usize) {
        if !std::mem::replace(&mut self.hidden, true) {
            self.window.set_hidden(true);
        }
        self.go_to(display);
    }

    fn follow_front(&mut self, on: bool) {
        self.follows = on;
        self.worked = screens::front(&self.places).filter(|_| on);
    }

    fn front_display(&mut self) -> Option<usize> {
        screens::front(&self.places).map(|(_, display)| display)
    }

    fn pointer_display(&mut self) -> Option<usize> {
        screens::pointer(&self.places)
    }

    fn is_read(&self) -> bool {
        let listens = self.preferences().screen_reader || reader::was_asked();
        if !listens && reader::is_awake() {
            reader::sleep();
        }
        listens
    }

    fn read_out(&mut self, spoken: Spoken) {
        let Some((display, area)) = self.placed else {
            return;
        };
        let scale = self.displays.get(display).map_or(1.0, |on| on.screen.scale);
        reader::read_out(spoken, Point::new(area.x, area.y), scale);
        if !reader::is_awake() {
            // It has not come here yet, but should hear the news.
            self.window.ask();
        }
    }

    fn in_step(&self) -> bool {
        self.clock.in_step()
    }

    fn wake_at(&mut self, time: Option<f64>) {
        self.stop_timer();
        let soon = time.is_some_and(|time| time - self.clock.now() < SOON);
        self.animate(soon);
        let Some(time) = time.filter(|_| !soon) else {
            return;
        };
        let wait = time - self.clock.elapsed();
        let block = RcBlock::new(|_timer: NonNull<NSTimer>| with(Runtime::wake));
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(wait.max(0.0), false, &block)
        };
        // The system may group this with other work, to wake up less often.
        timer.setTolerance((wait * 0.1).clamp(0.001, 0.25));
        self.timer = Some(timer);
    }

    fn show_pointer(&mut self, pointer: Pointer) {
        if pointer != self.pointer {
            self.pointer = pointer;
            window::show_pointer(pointer);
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
        if on && self.media.is_none() {
            let (gate, proxy) = Gate::new(self.proxy.clone());
            match media::Helper::start(proxy, trace) {
                Ok(helper) => self.media = Some((gate, helper)),
                Err(error) => eprintln!("oriel: cannot read what plays: {error}"),
            }
        } else if !on {
            self.media = None;
        }
    }

    fn media(&mut self, command: MediaCommand) {
        if let Some((_, helper)) = &mut self.media {
            helper.send(command);
        }
    }

    fn find_apps(&mut self) {
        let proxy = self.proxy();
        std::thread::Builder::new()
            .name("apps".into())
            .spawn(move || proxy.send(Message::Apps(apps::installed())))
            .ok();
    }

    fn app_name(&self, id: &str) -> String {
        let workspace = NSWorkspace::sharedWorkspace();
        let url = workspace
            .URLForApplicationWithBundleIdentifier(&objc2_foundation::NSString::from_str(id));
        let name = url.and_then(|url| url.path()).map(|path| {
            NSFileManager::defaultManager()
                .displayNameAtPath(&path)
                .to_string()
        });
        let name = name.unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_string());
        name.strip_suffix(".app").unwrap_or(&name).to_string()
    }

    fn show_app(&mut self, id: &str) {
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &objc2_foundation::NSString::from_str(id),
        );
        if let Some(app) = apps.iter().next() {
            app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty());
        }
    }

    fn quit(&mut self) {
        // Later, because the program cannot be told while it is at work.
        DispatchQueue::main().exec_async(end);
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
        if on && self.clipboard.is_none() {
            self.clipboard = Some(clipboard::Watcher::start(self.proxy()));
        } else if !on {
            self.clipboard = None;
        }
    }

    fn check_clipboard(&mut self) {
        if let Some(watcher) = &self.clipboard {
            watcher.look();
        }
    }

    fn check_calendar(&mut self) {
        calendar::check(self.proxy());
    }

    fn ask_calendar(&mut self) {
        calendar::ask(self.proxy());
    }

    fn watch_calendar(&mut self, days: Option<Range<Date>>) {
        let Some(days) = days else {
            self.calendar = None;
            return;
        };
        let proxy = self.proxy();
        let watcher = self
            .calendar
            .get_or_insert_with(|| calendar::Watcher::start(proxy));
        watcher.read(days);
    }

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
        boot::names()
    }

    fn copy(&mut self, clip: &Clip) {
        clipboard::write(clip);
        // What Oriel puts there is not read back as something new.
        if let Some(watcher) = &self.clipboard {
            watcher.skip();
        }
    }

    fn paste(&mut self) -> Option<String> {
        clipboard::text(&NSPasteboard::generalPasteboard())
    }

    fn open(&mut self, path: &str) {
        share::open(path);
    }

    fn open_link(&mut self, link: &str) {
        share::open_link(link);
    }

    fn reveal(&mut self, path: &str) {
        share::reveal(path);
    }

    fn trash(&self) -> Trash {
        share::trash
    }

    fn picture_of(&mut self, path: &str, side: usize) {
        pictures::ask(path, side, self.proxy());
    }

    fn share(&mut self, paths: &[String]) -> Result<(), String> {
        share::airdrop(self.mtm, paths)
    }

    fn drag(&mut self, paths: &[String]) {
        self.window.drag(paths);
    }

    fn tap(&mut self) {
        NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern::Generic,
            NSHapticFeedbackPerformanceTime::Now,
        );
    }

    fn ring(&mut self) {
        let sound = NSSound::soundNamed(ns_string!("Glass"));
        if let Some(sound) = sound {
            sound.play();
        }
    }

    fn show_tray(&mut self, on: bool) {
        if on && self.tray.is_none() {
            self.tray = Some(tray::Tray::new(self.mtm));
        } else if !on {
            self.tray = None;
        }
    }

    fn shortcuts(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
        if self.shortcuts.is_none() {
            match keys::Shortcuts::new(self.proxy.clone()) {
                Ok(shortcuts) => self.shortcuts = Some(shortcuts),
                Err(error) => eprintln!("oriel: shortcuts are not available: {error}"),
            }
        }
        match &mut self.shortcuts {
            Some(shortcuts) => shortcuts.set(wanted),
            None => wanted.iter().map(|(_, keys)| keys.clone()).collect(),
        }
    }

    fn open_at_login(&mut self, on: bool) -> Result<(), String> {
        login::set(on)
    }

    fn opens_at_login(&self) -> bool {
        login::is_on()
    }

    fn watch_clicks(&mut self, on: bool) {
        if on && self.clicks.is_none() {
            let block = RcBlock::new(|_: NonNull<NSEvent>| {
                with(|runtime| runtime.event(crate::Event::PressedOutside));
            });
            let buttons = NSEventMask::LeftMouseDown
                | NSEventMask::RightMouseDown
                | NSEventMask::OtherMouseDown;
            self.clicks = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(buttons, &block);
        } else if !on && let Some(monitor) = self.clicks.take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        // Nobody has to look while the panel is closed.
        if !on && let Some(timer) = self.looks.take() {
            timer.invalidate();
        } else if on && self.looks.is_none() {
            let look = || with(|runtime| runtime.host.window.look());
            let timer = after(LOOKS, true, look);
            timer.setTolerance(LOOKS / 5.0);
            self.looks = Some(timer);
        }
    }
}

/// The person changed how dates, times or numbers are written.
fn region_changed() {
    with(|runtime| {
        let host = &runtime.host;
        host.preferences.set((f64::MIN, Preferences::default()));
        host.region.set(None);
        runtime.wake();
    });
}

/// Asks the system how dates and numbers are written, with what the person changed there.
fn read_region() -> Region {
    let locale = NSLocale::currentLocale();
    let pattern = |locale: &NSLocale, style| {
        let dates = NSDateFormatter::new();
        dates.setLocale(Some(locale));
        dates.setDateStyle(style);
        dates.dateFormat().to_string()
    };
    let short = pattern(&locale, NSDateFormatterStyle::ShortStyle);
    let usual = NSLocale::localeWithLocaleIdentifier(&locale.localeIdentifier());
    // The settings of the system only have the short date. One that begins with the year says
    // nothing about how dates are written with words.
    let is_chosen = short != pattern(&usual, NSDateFormatterStyle::ShortStyle);
    let pattern = if is_chosen && !short.starts_with('y') {
        short
    } else {
        pattern(&locale, NSDateFormatterStyle::LongStyle)
    };
    Region::new(
        has_month_first(&pattern).unwrap_or_default(),
        &locale.decimalSeparator().to_string(),
        &locale.groupingSeparator().to_string(),
    )
}

/// Asks the system how it is set up, except for its region and how far clocks are ahead.
fn read_preferences() -> Preferences {
    let locale = NSLocale::currentLocale();
    let format = NSDateFormatter::dateFormatFromTemplate_options_locale(
        &objc2_foundation::NSString::from_str("j"),
        0,
        Some(&locale),
    );
    let twelve_hours = format.is_some_and(|format| format.to_string().contains('a'));
    // It counts from Sunday, which is 1.
    let first_day = match NSCalendar::currentCalendar().firstWeekday() {
        1 => Weekday::Sunday,
        7 => Weekday::Saturday,
        _ => Weekday::Monday,
    };
    let workspace = NSWorkspace::sharedWorkspace();
    Preferences {
        twelve_hours,
        first_day,
        reduce_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        more_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        screen_reader: workspace.isVoiceOverEnabled(),
        ..Preferences::default()
    }
}
