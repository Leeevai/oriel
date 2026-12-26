//! The program: the interface, the state it shows, and what it does for it.

use crate::{
    clips::Store,
    command::{self, Command},
    disk::Disk,
    feeds::{Feeds, Times},
    files::Kept,
    notes,
    peeks::Peeks,
    translator::{self, Means, Translator},
    updates::{self, Updates},
    work::Work,
};
use jiff::{
    SignedDuration,
    civil::{Date, DateTime},
};
use oriel_core::{
    calendar::{self, Access, Event as Happening},
    clipboard::{ClipContent, ClipEntry, ClipboardHistory, Push},
    media::{MediaCommand, MediaState, NowPlaying},
    notes::Notes,
    settings::{Glance, Keep, Metric, Page, Settings, WORKED_ON},
    sound::{self, Sound},
    stats::{BatteryInfo, BatteryState, LowBattery},
    timers::Plan,
    versions::Search,
    when,
};
use oriel_draw::{Pixmap, Size};
use oriel_platform::{
    Answer, Clip, Display, Event, Folders, Found, Frame, Handler, Host, Lens, Line, Message,
    Request, Said, Sight, SystemEvent, Wanted,
};
use oriel_ui::{
    Action, Camera, Cover, Forgotten, Keyboard, News, Peek, Screen, Shell, State, View, Wishes,
};
use std::{
    collections::VecDeque,
    fs,
    ops::Range,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// How long changes to the settings wait before they are written, in seconds.
const SAVE_DELAY: f64 = 1.0;
/// How long changes to the clipboard history wait before they are written.
const CLIPS_SAVE_DELAY: f64 = 5.0;
/// How long somebody can bring back what they took out of it.
const REGRETS: f64 = 8.0;
/// The longest side of the pictures of files, in pixels.
const FILE_SIDE: usize = 128;
/// How long a change of power is announced, in seconds.
const POWER_SECONDS: f64 = 2.0;
/// How long the volume stays after it changed last, in seconds.
const VOLUME_SECONDS: f64 = 1.5;
/// How long the name of the device stays that the sound moved to, in seconds.
const SPEAKERS_SECONDS: f64 = 2.5;
/// How long it is announced that the battery is low, in seconds.
const LOW_BATTERY_SECONDS: f64 = 8.0;
/// How long to wait after notes could not be written, in seconds.
const RETRY_DELAY: f64 = 30.0;
/// How long the end of a timer is announced, in seconds.
const TIMER_SECONDS: f64 = 8.0;
/// How long something that begins soon is announced, in seconds.
const EVENT_SECONDS: f64 = 8.0;
/// How long a copy is announced, in seconds.
const COPIED_SECONDS: f64 = 1.5;
/// What the calendar of the system is called among all of them.
const SYSTEM_CALENDAR: &str = "system";
/// How much of a copy its announcement shows.
const PREVIEW_CHARS: usize = 40;
/// How long a camera has for its first picture, in seconds.
const CAMERA_WARM_UP: f64 = 10.0;
/// How long it has for each of the next ones.
const CAMERA_PATIENCE: f64 = 4.0;

/// How long the system has to notice what fills a screen that the panel comes to, before
/// it can be seen there, in seconds.
const ARRIVAL: f64 = 0.03;

/// The least time between two moments at which a screen reader is told what there is.
const READING: f64 = 0.1;

/// How long somebody has to stop typing before their text is translated.
const TYPING: f64 = 0.4;

/// What the system is asked to watch. It is only told when that changes.
#[derive(Default, PartialEq)]
struct Watching {
    stats: Option<Wanted>,
    battery: bool,
    media: bool,
    clipboard: bool,
    clicks: bool,
    /// The applications are not watched, but looked for when the launcher opens.
    apps: bool,
    /// The notes are read when their page opens.
    notes: bool,
    /// Whether the page is open that says what can be done about the calendar.
    calendar_page: bool,
    /// Whoever translates gets ready when the page for that opens.
    translate: bool,
    /// The days for which the calendar of the system is read.
    calendar: Option<Range<Date>>,
    /// Whether somebody looks into the mirror.
    mirror: bool,
    /// What is needed from the camera while it is on.
    lens: Option<Lens>,
    /// Whether the panel goes along to the display with the window in front.
    front: bool,
    sound: bool,
}

/// Something that was copied.
struct Copied {
    clip: Clip,
    /// The application in front.
    app: Option<String>,
    /// Whether that marked it as a secret.
    secret: bool,
}

pub struct App {
    state: State,
    shell: Shell,
    pixels: Pixmap,
    /// Which display the panel is on.
    display: usize,
    /// The display that it goes to once it is closed, and does not move any more.
    going: Option<usize>,
    work: Work,
    folders: Folders,
    /// Who writes the files that follow.
    disk: Disk,
    settings_file: Kept,
    /// Whether this is the first start.
    first: bool,
    timers_file: Kept,
    counters_file: Kept,
    /// What was opened with the launcher.
    uses_file: Kept,
    shelf_file: Kept,
    /// Who looks at files that can be anywhere, also on a computer that does not answer.
    elsewhere: Disk,
    updates: Updates,
    /// Whether to say on the error output what happens.
    pub trace: bool,
    /// Where other Oriels ask for something.
    pub line: Option<Line>,
    playing: NowPlaying<Arc<Cover>>,
    watching: Watching,
    /// Whether the computer is plugged in, once its battery has said so.
    plugged_in: Option<bool>,
    low_battery: LowBattery,
    speakers: sound::Listener,
    /// Where the clipboard history is kept.
    store: Store,
    /// When the clipboard history is to be written, if it changed.
    clips_save_at: Option<f64>,
    /// What was copied and is not in the history yet.
    copies: VecDeque<Copied>,
    /// Whether a copied picture is written to files right now.
    keeps_picture: bool,
    /// The entry that goes on the clipboard once it was read.
    takes_out: Option<u64>,
    peeks: Peeks,
    notes_folder: notes::Folder,
    /// When notes are to be written, if some have changed.
    notes_save_at: Option<f64>,
    /// Whether the computer sleeps, its screens are dark, or it is locked.
    resting: bool,
    /// Whether an application has the whole screen.
    fullscreen: bool,
    /// Whether the person asked for Oriel to stay out of sight.
    hidden: bool,
    /// Whether keys are recorded, which must not do anything meanwhile.
    recording: bool,
    /// Whether the person is asked for their calendar right now.
    asks_calendar: bool,
    /// When the camera has to have shown something.
    camera_due: Option<f64>,
    /// The calendars that links lead to.
    feeds: Feeds,
    /// When something begins that has to be said before, by the clock here.
    upcoming: Option<DateTime>,
    /// Everything that begins up to this time was said already.
    reminded: Option<DateTime>,
    /// When something was counted last, or the person was told to.
    counted: f64,
    /// Seconds that clocks here were ahead of UTC when calendars were read.
    offset: Option<i32>,
    translator: Translator,
    /// Who translated last.
    translated_by: Option<Means>,
    /// When to have the text translated that is on the page.
    translate_at: Option<f64>,
    /// When a screen reader can be told the next time what there is, if one listens.
    read_at: Option<f64>,
}

impl App {
    pub fn new(folders: Folders) -> Self {
        let disk = Disk::default();
        let kept = |name: &str| Kept::new(folders.data.join(name), &disk);
        let mut settings_file = Kept::new(folders.settings_file(), &disk);
        let known = settings_file.read();
        let first = known.is_none();
        if known.as_deref().is_some_and(Settings::are_all_in) {
            // From now on, it only has what was changed.
            settings_file.changed(0.0);
        }
        let settings = known.map_or_else(Settings::default, |text| {
            Settings::from_json(&text).unwrap_or_else(|error| {
                settings_file.set_aside(&error);
                Settings::default()
            })
        });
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
            pixels: Pixmap::new(0, 0),
            display: 0,
            going: None,
            work: Work::default(),
            settings_file,
            first,
            timers_file: kept("timers.json"),
            counters_file: kept("counters.json"),
            uses_file: kept("launcher.json"),
            shelf_file: kept("shelf.json"),
            elsewhere: Disk::default(),
            updates: Updates::new(folders.cache.join("newest"), &disk),
            notes_folder: notes::Folder::new(folders.notes(&state.settings.notes.folder)),
            notes_save_at: None,
            feeds: Feeds::new(folders.cache.join("calendars"), &disk),
            folders,
            disk,
            state,
            trace: false,
            line: None,
            playing: NowPlaying::default(),
            watching: Watching::default(),
            plugged_in: None,
            low_battery: LowBattery::default(),
            speakers: sound::Listener::default(),
            store: Store::nowhere(),
            clips_save_at: None,
            copies: VecDeque::new(),
            keeps_picture: false,
            takes_out: None,
            peeks: Peeks::default(),
            resting: false,
            fullscreen: false,
            hidden: false,
            recording: false,
            asks_calendar: false,
            camera_due: None,
            upcoming: None,
            reminded: None,
            counted: 0.0,
            offset: None,
            translator: Translator::default(),
            translated_by: None,
            translate_at: None,
            read_at: None,
        }
    }

    /// The store for the clipboard history, as the settings say to keep it.
    fn open_store(&self, host: &dyn Host) -> Store {
        let folder = self.folders.data.join("clipboard");
        let keep = self.state.settings.clipboard.keep;
        Store::open(&folder, keep, &host.boot_names()).after(&self.store)
    }

    /// Has the clipboard history written soon.
    fn clips_changed(&mut self, host: &dyn Host) {
        self.clips_save_at = Some(host.now() + CLIPS_SAVE_DELAY);
    }

    /// Whether the panel goes to the display that somebody works on.
    fn goes_along(&self) -> bool {
        self.state.settings.panel.screen == WORKED_ON
    }

    /// Picks the display the panel belongs on.
    fn choose_display(&mut self, host: &mut dyn Host) {
        let mut wanted = self.state.settings.panel.screen.clone();
        let mut worked = None;
        if self.goes_along() {
            // Whoever uses the panel should not have to look for it.
            let open = self.shell.is_open();
            let here = self.state.screens.get(self.display).filter(|_| open);
            wanted = here.cloned().unwrap_or_default();
            self.work = Work::default();
            worked = self.work.look(host.front_display(), host.pointer_display());
        }
        let displays = host.displays();
        let find = |is: &dyn Fn(&Display) -> bool| displays.iter().position(is);
        let index = find(&|display| !wanted.is_empty() && display.name == wanted)
            .or(worked.filter(|index| *index < displays.len()))
            .or_else(|| find(&|display| display.screen.notch.is_some()))
            .or_else(|| find(&|display| display.main));
        self.state.screens = displays.iter().map(|d| d.name.clone()).collect();
        self.go_to(displays, index.unwrap_or(0));
    }

    /// Puts the panel on a display, and takes the measurements of that.
    fn go_to(&mut self, displays: &[Display], index: usize) {
        (self.display, self.going) = (index, None);
        if let Some(display) = displays.get(index) {
            if display.screen.scale != self.state.screen.scale {
                self.state.icons.clear();
            }
            self.state.screen = display.screen;
        }
    }

    /// Goes to somebody who asks for the panel, if it goes along with them.
    fn come(&mut self, host: &mut dyn Host) {
        if self.goes_along() && !self.shell.is_open() {
            let worked = self.work.look(host.front_display(), host.pointer_display());
            if let Some(display) = worked.or(self.going) {
                self.go_to(host.displays(), display);
            }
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
        // What it needs depends on whether it is open.
        self.shell.tick(&self.state, now);
        let actions = self.shell.take_actions();
        if !actions.is_empty() {
            for action in actions {
                self.perform(host, action);
            }
            // What they changed can be shown anywhere, not only where the click was.
            self.shell.handle(&self.state, None, now);
        }
        if let Some(display) = self.going.filter(|_| self.shell.rests(now)) {
            self.go_to(host.displays(), display);
            self.shell.arrive(&self.state, now);
            // Nobody should see it in front of something that fills that screen.
            host.hide(display);
            host.wake_at(Some(now + ARRIVAL));
            return;
        }
        if !self.shell.is_open() || self.shell.view() != View::Settings {
            self.keep_to_limits(host);
        }
        if !self.shell.is_open() {
            // Something may have changed when somebody comes back.
            self.state.unsent = None;
            if self.state.versions.search != Search::Running {
                self.state.versions.search = Search::Never;
            }
        }
        if !self.shell.previews() {
            self.state.peek = None;
        }
        let covered = self.fullscreen && self.state.settings.panel.hide_fullscreen;
        let goes_on = self.shell.is_closing(now) || self.shell.insists(now);
        let shows = self.shell.is_open() || goes_on;
        self.shell.hide(self.hidden || (covered && !shows));
        self.sync_watching(host);
        if paint {
            let window = self.shell.window(&self.state, now);
            let changed = self.shell.paint(&self.state, &mut self.pixels, now);
            if window.is_empty() {
                host.hide(self.display);
            } else {
                host.present(&Frame {
                    display: self.display,
                    area: window,
                    body: self.shell.body(now),
                    beside: self.shell.beside(now),
                    pixels: &self.pixels,
                    changed: &changed,
                });
            }
            self.read_out(host, now);
            // What came into sight may need something, such as an icon.
            for action in self.shell.take_actions() {
                self.perform(host, action);
            }
            // The mirror may be larger than it was.
            self.sync_camera(host);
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

    /// Tells a screen reader what there is now, if one listens and something is new.
    fn read_out(&mut self, host: &mut dyn Host, now: f64) {
        if !host.is_read() {
            self.read_at = None;
            return;
        }
        if self.read_at.is_some_and(|at| now < at) {
            return;
        }
        if self.read_at.is_none() {
            // Whoever comes now has heard nothing.
            self.shell.forget_reading();
        }
        self.read_at = Some(now);
        if let Some(spoken) = self.shell.spoken(&self.state, now) {
            self.read_at = Some(now + READING);
            host.read_out(spoken);
        }
    }

    /// Asks the system for what the panel shows now, and no more.
    fn sync_watching(&mut self, host: &mut dyn Host) {
        let settings = &self.state.settings;
        let view = self.shell.view();
        let open = self.shell.is_open();
        let (left, right) = (&settings.panel.closed_left, &settings.panel.closed_right);
        let glances = || left.iter().chain(right).copied();
        let shows = self.shell.shows(&self.state);
        let (mut metrics, interval): (Vec<Metric>, f32) = match shows {
            None => {
                let metrics = self.shell.glances(&self.state).filter_map(Glance::metric);
                (metrics.collect(), settings.stats.closed_interval)
            }
            Some(View::Page(Page::Stats)) => (settings.stats.page.clone(), settings.stats.interval),
            Some(View::Page(Page::Home)) => (settings.stats.home.clone(), settings.stats.interval),
            Some(_) => (Vec::new(), 0.0),
        };
        metrics.retain(|metric| !metric.is_of_battery());
        let processes = shows == Some(View::Page(Page::Stats)) && settings.stats.processes;
        let shown = settings.stats.enabled && !self.resting && (open || !self.shell.is_hidden());
        let stats = (shown && (!metrics.is_empty() || processes)).then(|| Wanted {
            interval: f64::from(interval),
            processes,
            temperature: metrics.contains(&Metric::Temperature),
            gpu: metrics.contains(&Metric::Gpu),
            drives: metrics.contains(&Metric::DiskSpeed),
            address: metrics.contains(&Metric::Address),
        });
        let awake = !self.resting;
        let battery = settings.panel.show_battery
            || settings.panel.announce_power
            || settings.panel.low_battery > 0
            || settings.panel.very_low_battery > 0
            || settings.stats.enabled
            || glances().any(|glance| glance == Glance::Battery);
        let wanted = Watching {
            stats,
            battery: awake && battery,
            media: settings.player.enabled,
            clipboard: awake && settings.clipboard.enabled,
            clicks: self.shell.is_open(),
            apps: self.shell.is_open() && view == View::Page(Page::Launcher),
            notes: self.shell.is_open() && view == View::Page(Page::Notes),
            calendar_page: self.shell.is_open() && view == View::Page(Page::Calendar),
            translate: self.shell.is_open() && view == View::Page(Page::Translate),
            calendar: (settings.calendar.enabled && settings.calendar.system)
                .then(|| calendar::known_range(self.state.time.date())),
            mirror: self.watching.mirror,
            lens: self.watching.lens.take(),
            front: self.goes_along(),
            sound: awake && settings.panel.announce_volume && !self.shell.is_hidden(),
        };
        if wanted.front != self.watching.front {
            host.follow_front(wanted.front);
        }
        if wanted.stats != self.watching.stats {
            host.watch_stats(wanted.stats);
        }
        if wanted.battery != self.watching.battery {
            host.watch_battery(wanted.battery);
        }
        if wanted.media != self.watching.media {
            host.watch_media(wanted.media, self.trace);
            if !wanted.media {
                self.playing = NowPlaying::default();
                self.show_playing();
            }
        }
        if wanted.sound != self.watching.sound {
            self.speakers = sound::Listener::default();
            host.watch_sound(wanted.sound);
        }
        if wanted.clipboard != self.watching.clipboard {
            host.watch_clipboard(wanted.clipboard);
        }
        if wanted.clicks != self.watching.clicks {
            host.watch_clicks(wanted.clicks);
            if wanted.clicks {
                // Somebody may have opened it for what they have only just copied.
                host.check_clipboard();
            }
        }
        if wanted.apps && !self.watching.apps {
            host.find_apps();
        }
        if wanted.notes && !self.watching.notes {
            self.notes_folder.find(&mut self.state.notes, host.proxy());
        }
        if wanted.calendar_page && !self.watching.calendar_page {
            host.check_calendar();
            self.feeds.refresh(self.state.unix);
        }
        if wanted.translate && !self.watching.translate {
            self.open_translator(host);
        }
        if wanted.calendar != self.watching.calendar {
            if wanted.calendar.is_none() {
                self.state.agenda.remove(SYSTEM_CALENDAR);
                self.look_ahead();
            }
            host.watch_calendar(wanted.calendar.clone());
        }
        self.watching = wanted;
        self.sync_camera(host);
        self.sync_feeds(host);
        self.sync_updates(host);
    }

    /// Asks for the newest version once a day, if the settings say so.
    fn sync_updates(&mut self, host: &dyn Host) {
        let (unix, versions) = (self.state.unix, &mut self.state.versions);
        let daily = self.state.settings.general.look_for_updates;
        if self.updates.want(daily, unix) {
            if let Some(newest) = self.updates.known() {
                versions.learn(newest);
            } else if !daily {
                (versions.newer, versions.search) = (None, Search::Never);
            }
            self.shell.handle(&self.state, None, host.now());
        }
        if !self.resting && self.updates.due().is_some_and(|due| due <= unix) {
            self.look_for_updates(host);
            self.shell.handle(&self.state, None, host.now());
        }
    }

    fn look_for_updates(&mut self, host: &dyn Host) {
        self.state.versions.search = Search::Running;
        self.updates.ask(host.proxy());
    }

    /// Who translates, as the settings say.
    fn translates(&self) -> Means {
        let settings = &self.state.settings.translate;
        Means::find(&settings.server, &settings.key)
    }

    /// Gets ready to translate, when the page for that opens.
    fn open_translator(&mut self, host: &dyn Host) {
        let means = self.translates();
        let translation = &mut self.state.translation;
        translation.nobody = means == Means::Nobody;
        if translation.nobody {
            return;
        }
        if self.translated_by.as_ref() != Some(&means) {
            // Another one knows other languages, and may know the text better. What
            // was typed only goes to a server once its whole address is there, so
            // this waits until somebody comes back from the settings.
            translation.languages.clear();
            self.translate_at = translation.asked.is_some().then_some(host.now());
        }
        self.translated_by = Some(means.clone());
        self.translator.prepare(means, host.proxy());
    }

    /// Has the text on the page translated, if nobody types any more.
    fn translate(&mut self, host: &dyn Host) {
        if self.translate_at.take_if(|at| *at <= host.now()).is_none() {
            return;
        }
        if let Some(question) = self.state.translation.asked.clone() {
            self.translator
                .ask(question, self.translates(), host.proxy());
        }
    }

    /// Reads the calendars that links lead to, whenever it is time to.
    fn sync_feeds(&mut self, host: &dyn Host) {
        let settings = &self.state.settings.calendar;
        let links = if settings.enabled {
            settings.links.as_slice()
        } else {
            &[]
        };
        if self.feeds.want(links, self.state.unix) {
            let feeds = &self.feeds;
            let is_known = |name: &str| name == SYSTEM_CALENDAR || feeds.has(name);
            self.state.agenda.keep(is_known);
            self.state.lost_calendars = feeds.lost(self.state.unix);
            self.look_ahead();
        }
        if !self.resting {
            let days = calendar::known_range(self.state.time.date());
            self.feeds.read(self.state.unix, &days, host.proxy());
        }
    }

    /// Takes in what a calendar says that a link leads to.
    fn feed(&mut self, link: &str, events: Result<Vec<Happening>, String>, kept: Option<u64>) {
        if !self.feeds.has(link) {
            // It is gone since.
            return;
        }
        let times = Times {
            now: self.state.unix,
            refresh: u64::from(self.state.settings.calendar.refresh) * 60_000,
        };
        if self.trace
            && let Err(error) = &events
        {
            eprintln!("oriel: a calendar could not be read: {error}");
        }
        let error = events.as_ref().err().map(String::as_str);
        self.feeds.heard(link, kept, error, times);
        if let Ok(events) = events {
            self.state.agenda.set(link, events);
            self.look_ahead();
        }
        self.state.lost_calendars = self.feeds.lost(self.state.unix);
    }

    fn keep_time(&mut self, host: &dyn Host) {
        self.shell.look_ahead(host.ahead());
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        let preferences = host.preferences();
        self.state.set_time(unix, preferences.offset);
        let habits = |state: &State| (state.twelve_hours, state.system_region, state.first_day);
        let before = habits(&self.state);
        self.state.twelve_hours = preferences.twelve_hours;
        self.state.system_region = preferences.region;
        self.state.first_day = preferences.first_day;
        let known = self.offset.replace(preferences.offset);
        if known.is_some() && habits(&self.state) != before {
            // They are written all over the panel.
            self.shell.handle(&self.state, None, host.now());
        }
        if known.is_some_and(|known| known != preferences.offset) {
            // Everything happens at another time on the clocks of another country.
            self.watching.calendar = None;
            self.feeds.read_again(self.state.unix);
        }
        self.state.wishes = Wishes {
            stillness: preferences.reduce_motion,
            contrast: preferences.more_contrast,
        };
        // Some counters begin with 0 every day.
        if self.state.counters.begin(self.state.counting_day()) {
            self.counters_file.changed(host.now() + SAVE_DELAY);
        }
    }

    fn perform(&mut self, host: &mut dyn Host, action: Action) {
        match action {
            Action::Set(key, value) => {
                if self.state.settings.set(key, &value) {
                    self.settings_file.changed(host.now() + SAVE_DELAY);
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
                let clip = Clip::Text(text.into());
                host.copy(&clip);
                self.copied(host, clip, None, false);
            }
            Action::Paste => {
                if let Some(text) = host.paste() {
                    let now = host.now();
                    self.shell
                        .handle(&self.state, Some(Event::Pasted(text)), now);
                }
            }
            Action::UseClip(id) => self.use_clip(host, id, false),
            Action::UsePlainClip(id) => self.use_clip(host, id, true),
            Action::PinClip(id, pinned) => {
                if self.state.clips.set_pinned(id, pinned) {
                    self.clips_changed(host);
                }
            }
            Action::ForgetClip(id) => {
                let gone = self.state.clips.remove(id);
                self.forget(host, gone.into_iter().collect());
            }
            Action::ClearClips => {
                let gone = self.state.clips.clear(true);
                self.forget(host, gone);
            }
            Action::RestoreClips => {
                if let Some(last) = self.state.forgotten.pop() {
                    self.state.clips.restore(last.entries);
                    self.clips_changed(host);
                }
            }
            Action::Peek(entry, side) => self.peek(host, entry, side),
            Action::Thumbs(paths) => {
                let proxy = host.proxy();
                let done = move |pictures| proxy.send(Message::Thumbs(pictures));
                self.store.read_thumbs(paths, done);
            }
            Action::Shelve(paths) => self.shelve(host, paths, None),
            Action::Open(path) => host.open(&path),
            Action::OpenLink(link) => host.open_link(&link),
            Action::Reveal(path) => host.reveal(&path),
            Action::CopyFiles(paths) => {
                host.copy(&Clip::Files(paths.clone()));
                self.copied(host, Clip::Files(paths), None, false);
            }
            Action::Unshelve(id) => {
                self.state.shelf.remove(id);
                self.shelf_changed(host.now());
            }
            Action::ClearShelf => {
                self.state.shelf.clear();
                self.shelf_changed(host.now());
            }
            Action::Share(paths) => {
                self.state.unsent = host.share(&paths).err();
                if let Some(why) = &self.state.unsent {
                    eprintln!("oriel: cannot send files: {why}");
                }
            }
            Action::Timer(command) => {
                let plan = Plan::new(&self.state.settings.timers);
                self.state.timers.obey(command, self.state.unix, &plan);
                self.timers_file.changed(host.now() + SAVE_DELAY);
            }
            Action::Counter(command) => {
                self.state.counters.obey(command, self.state.counting_day());
                self.counted = host.now();
                self.counters_file.changed(self.counted + SAVE_DELAY);
            }
            Action::Translate(Some(question)) => {
                let last = self.state.translation.asked.as_ref();
                let wait = if question.goes_on(last) { TYPING } else { 0.0 };
                self.translate_at = Some(host.now() + wait);
                self.state.translation.asked = Some(question);
            }
            Action::ShowTranslation(text) => {
                self.shell.translate(&self.state, text, host.now());
            }
            Action::Translate(None) => {
                self.translate_at = None;
                self.state.translation.clear();
            }
            Action::Launch(path) => {
                self.state.uses.count(&path, self.state.unix);
                self.uses_file.changed(host.now() + SAVE_DELAY);
                host.open(&path);
                self.shell.close(&self.state, host.now());
            }
            Action::Icon(path) => {
                // Until the answer comes, nobody has to ask again.
                if self.state.icons.insert(path.clone(), None).is_none() {
                    let side = self.state.settings.launcher.icons * self.state.screen.scale;
                    host.picture_of(&path, side.ceil() as usize);
                }
            }
            Action::KeepIcons(paths) => self.state.icons.retain(|path, _| paths.contains(path)),
            Action::AskCalendar => {
                self.asks_calendar = true;
                host.ask_calendar();
            }
            Action::Camera(on) => {
                self.state.camera = if on { Camera::Starting } else { Camera::Off };
            }
            Action::WriteNote { file, text } => {
                self.state.notes.write(&file, text, self.state.unix);
                self.notes_save_at.get_or_insert(host.now() + SAVE_DELAY);
            }
            Action::DeleteNote(file) => {
                self.state.notes.remove(&file);
                self.notes_folder.delete(&file, host.trash());
            }
            Action::OpenNote(file) => {
                self.save_notes(host);
                self.notes_folder.show(&file, false, host.proxy());
            }
            Action::RevealNote(file) => {
                self.save_notes(host);
                self.notes_folder.show(&file, true, host.proxy());
            }
            Action::Close => self.shell.close(&self.state, host.now()),
            Action::Hide => self.asked(host, Request::Hide),
            Action::LookForUpdates => self.look_for_updates(host),
            Action::Quit => host.quit(),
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
            "panel.screen" => self.choose_display(host),
            // It may be about what plays right now.
            "player.ignore_apps" => self.show_playing(),
            "stats.history" => {
                let points = self.state.settings.stats.history as usize;
                self.state.history.set_points(points);
            }
            "clipboard.keep" => {
                self.let_go(f64::INFINITY);
                self.store = self.open_store(host);
                self.store.save(&self.state.clips);
                self.store.tidy(&self.state.clips);
            }
            "shelf.keep" => self.shelf_file.changed(host.now() + SAVE_DELAY),
            "notes.folder" => {
                // What was typed belongs into the folder it was typed for.
                self.save_notes(host);
                let folder = self.folders.notes(&self.state.settings.notes.folder);
                self.notes_folder.leave_for(folder);
                self.state.notes = Notes::default();
            }
            // Nobody could be asked before they wanted it.
            "calendar.system" if self.state.settings.calendar.system => {
                self.asks_calendar = true;
                host.ask_calendar();
            }
            // They are asked for again in the new size.
            "launcher.icons" => self.state.icons.clear(),
            "translate.server" => {
                self.state.translation.nobody = self.translates() == Means::Nobody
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

    /// Takes in whether the calendar of the system can be read.
    fn calendar_access(&mut self, host: &dyn Host, access: Access) {
        let before = std::mem::replace(&mut self.state.access, access);
        if access == Access::Asked {
            return;
        }
        let answers = std::mem::take(&mut self.asks_calendar);
        if access != Access::Granted {
            self.state.agenda.remove(SYSTEM_CALENDAR);
            self.look_ahead();
            return;
        }
        if answers {
            self.state.settings.calendar.system = true;
            self.settings_file.changed(host.now() + SAVE_DELAY);
        }
        if answers || !matches!(before, Access::Missing | Access::Granted) {
            // Whoever watches already has not seen anything yet.
            self.watching.calendar = None;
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
        let show = |page| Request::Show(View::Page(page));
        let wanted = [
            (Request::Toggle, keys.toggle.clone()),
            (show(Page::Clipboard), keys.clipboard.clone()),
            (show(Page::Launcher), keys.launcher.clone()),
            (Request::Translate, keys.translate.clone()),
            (show(Page::Notes), keys.notes.clone()),
            (show(Page::Calendar), keys.calendar.clone()),
            (show(Page::Timers), keys.timers.clone()),
            (show(Page::Counters), keys.counters.clone()),
            (show(Page::Shelf), keys.shelf.clone()),
            (show(Page::Stats), keys.stats.clone()),
            (show(Page::Mirror), keys.mirror.clone()),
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
        self.state.taken_keys = host.shortcuts(&wanted);
    }

    /// Takes in what the computer does by itself.
    fn system(&mut self, host: &mut dyn Host, event: SystemEvent) {
        if self.trace {
            eprintln!("oriel: the system says {event:?}");
        }
        match event {
            SystemEvent::Resting => self.resting = true,
            SystemEvent::Active => {
                self.resting = false;
                // Nobody has to count in their sleep.
                self.counted = host.now();
            }
            SystemEvent::FullScreen(full) => self.fullscreen = full,
            SystemEvent::Power => host.check_battery(),
            SystemEvent::Went(display) => {
                self.work.look(Some(display), host.pointer_display());
                let away = self.goes_along() && display != self.display;
                self.going = away.then_some(display);
            }
        }
    }

    /// Does what the menu bar or a shortcut asks.
    fn asked(&mut self, host: &mut dyn Host, request: Request) {
        let now = host.now();
        if !matches!(request, Request::Hide | Request::Media(_) | Request::Quit) {
            if self.resting {
                self.system(host, SystemEvent::Active);
            }
            self.come(host);
        }
        match request {
            Request::Toggle => {
                if self.hidden {
                    self.hidden = false;
                } else if self.shell.is_open() {
                    self.shell.close(&self.state, now);
                } else {
                    self.shell.open(&self.state, None, now);
                    self.shell.listen_to_launch(&self.state, now);
                }
            }
            Request::Open => {
                self.hidden = false;
                self.shell.open(&self.state, None, now);
                self.shell.listen_to_launch(&self.state, now);
            }
            Request::Show(view) => {
                self.hidden = false;
                self.shell.open(&self.state, Some(view), now);
                self.shell.listen(&self.state, now);
            }
            Request::Translate => {
                self.hidden = false;
                let last = self.state.clips.iter().next();
                let text = match last.map(|entry| &entry.content) {
                    Some(ClipContent::Text { text, .. }) => text.clone(),
                    _ => String::new(),
                };
                self.shell.translate(&self.state, text, now);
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

    /// Does what another Oriel was started for, and says what became of it.
    fn told(&mut self, host: &mut dyn Host, words: &[String], answer: Answer) {
        let said = match Command::read(words) {
            // There is an answer once somebody has looked at the files.
            Ok(Command::Add(paths)) => return self.shelve(host, paths, Some(answer)),
            Ok(command) => self.obey(host, command),
            Err(error) => Err(error),
        };
        answer.give(said);
    }

    fn obey(&mut self, host: &mut dyn Host, command: Command) -> Said {
        match command {
            // Whoever starts a second one wants to see the first.
            Command::Start { .. } => self.asked(host, Request::Open),
            Command::Ask(request) => self.asked(host, request),
            Command::Timer(text) => {
                let wanted = when::read(&text, self.state.here()).map_err(|missing| {
                    format!("{missing} (try `tea 4 min`, `1:30` or `lunch at 12:30`)")
                })?;
                // It may be something else than what was meant.
                let promise = self.state.promise(wanted.end).join(", ");
                let start = self.state.count_down(wanted);
                self.perform(host, Action::Timer(start));
                return Ok(promise);
            }
            Command::Translate(text) if text.is_empty() => self.asked(host, Request::Translate),
            Command::Translate(text) => {
                self.hidden = false;
                self.shell.translate(&self.state, text, host.now());
                self.shell.listen(&self.state, host.now());
            }
            Command::Set(key, value) => self.perform(host, Action::Set(key, value)),
            Command::Theme(theme) => {
                for (key, value) in theme.changes(&self.state.settings) {
                    self.perform(host, Action::Set(key, value));
                }
            }
            Command::Get(entries) => {
                return Ok(command::describe(&entries, &self.state.settings));
            }
            Command::Path(place) => {
                return Ok(place.path(&self.folders, &self.state.settings));
            }
            // These were answered before they came here.
            Command::Add(_) | Command::Help | Command::Version => {}
        }
        Ok(String::new())
    }

    /// Takes in what was copied, unless the settings say to leave it.
    fn copied(&mut self, host: &mut dyn Host, clip: Clip, app: Option<String>, concealed: bool) {
        let settings = &self.state.settings.clipboard;
        let wanted = match clip {
            Clip::Text(_) => true,
            Clip::Image { .. } => settings.images,
            Clip::Files(_) => settings.files,
        };
        if !settings.enabled || !wanted || (concealed && settings.skip_secrets) {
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
        self.copies.push_back(Copied {
            clip,
            app,
            secret: concealed,
        });
        self.keep_copies(host);
    }

    /// Takes everything that was copied into the history, in the order in which that
    /// happened. A picture can be large, so what comes after it waits.
    fn keep_copies(&mut self, host: &mut dyn Host) {
        while !self.keeps_picture
            && let Some(Copied { clip, app, secret }) = self.copies.pop_front()
        {
            let content = match clip {
                Clip::Text(text) => self.store.add_text(text),
                Clip::Files(paths) => ClipContent::Files { paths },
                Clip::Image { png, width, height } => {
                    let proxy = host.proxy();
                    self.keeps_picture = true;
                    self.store.add_image(png, (width, height), move |content| {
                        proxy.send(Message::Kept {
                            content,
                            app,
                            concealed: secret,
                        });
                    });
                    continue;
                }
            };
            self.keep(host, content, app, secret);
        }
    }

    /// Puts something that was copied into the history, and says so.
    fn keep(
        &mut self,
        host: &mut dyn Host,
        content: ClipContent,
        app: Option<String>,
        secret: bool,
    ) {
        let preview = content.preview(PREVIEW_CHARS);
        match self.state.clips.push(content, app, self.state.unix) {
            Push::Ignored => return,
            Push::Added(id) | Push::Refreshed(id) if secret => self.state.clips.mark_secret(id),
            _ => {}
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

    /// Lets go of what is beyond the limits, if those have changed. While somebody still
    /// moves the slider in the settings, it may pass a number that nobody wants.
    fn keep_to_limits(&mut self, host: &dyn Host) {
        let settings = &self.state.settings;
        let (clips, files) = (settings.clipboard.limit, settings.shelf.limit);
        if self.state.clips.max_entries() != clips as usize {
            self.state.clips.set_max_entries(clips as usize);
            self.clips_changed(host);
        }
        // Nothing needs the files of those that made room.
        let gone = self.state.clips.take_dropped();
        self.erase(&gone);
        if self.state.shelf.max_items() != files.max(1) as usize {
            self.state.shelf.set_max_items(files as usize);
            self.shelf_changed(host.now());
        }
    }

    /// Has read what the preview of an entry shows, unless that is on its way.
    fn peek(&mut self, host: &mut dyn Host, entry: u64, side: usize) {
        let known = self.state.peek.as_ref().map(|peek| peek.entry);
        let Some(found) = self.state.clips.get(entry) else {
            return;
        };
        if known != Some(entry) {
            self.peeks.read(entry, &found.content, side, host.proxy());
            self.state.peek = Some(Peek {
                entry,
                ..Peek::default()
            });
        }
    }

    /// Keeps what was taken out of the history for a moment, in case somebody wants it
    /// back. Secrets are gone at once.
    fn forget(&mut self, host: &dyn Host, gone: Vec<ClipEntry>) {
        if gone.is_empty() {
            return;
        }
        self.clips_changed(host);
        let (secrets, entries): (Vec<_>, Vec<_>) = gone.into_iter().partition(|e| e.secret);
        if !secrets.is_empty() {
            self.erase(&secrets);
            self.clips_save_at = Some(host.now());
        }
        if !entries.is_empty() {
            let until = host.now() + REGRETS;
            self.state.forgotten.push(Forgotten { entries, until });
        }
    }

    /// Removes for good what nobody wanted back in time.
    fn let_go(&mut self, now: f64) {
        let forgotten = &mut self.state.forgotten;
        let over = forgotten.partition_point(|gone| gone.until <= now);
        let gone = forgotten.drain(..over).flat_map(|gone| gone.entries);
        let gone: Vec<ClipEntry> = gone.collect();
        if !gone.is_empty() {
            self.erase(&gone);
            // It may still be in the history on the disk.
            self.clips_save_at = self.clips_save_at.map(|at| at.min(now));
        }
    }

    /// Removes the files of entries that are gone.
    fn erase(&self, gone: &[ClipEntry]) {
        let waiting = self.state.forgotten.iter().flat_map(|gone| &gone.entries);
        self.store
            .forget(gone, self.state.clips.iter().chain(waiting));
    }

    /// Puts an entry back on the clipboard, and closes the panel. If it is `plain`,
    /// text has no formatting then.
    fn use_clip(&mut self, host: &mut dyn Host, id: u64, plain: bool) {
        let Some(entry) = self.state.clips.get(id) else {
            return;
        };
        let plain = plain || self.state.settings.clipboard.plain_text;
        let proxy = host.proxy();
        let done = move |clip| proxy.send(Message::TakenOut { id, clip });
        let clip = self.store.take_out(&entry.content, plain, done);
        // If somebody is quicker than the disk, what they chose last counts.
        self.takes_out = clip.is_none().then_some(id);
        if let Some(clip) = clip {
            self.put_back(host, id, &clip);
        }
    }

    fn put_back(&mut self, host: &mut dyn Host, id: u64, clip: &Clip) {
        host.copy(clip);
        let now = host.now();
        self.shell.close(&self.state, now);
        if let Some(entry) = self.state.clips.get(id) {
            let news = News::Copied(entry.content.preview(PREVIEW_CHARS));
            self.state.clips.touch(id, self.state.unix);
            self.clips_changed(host);
            self.shell.tell(&self.state, news, COPIED_SECONDS, now);
        }
    }

    /// Takes in what the battery says. Notices tell when the charger comes or goes, and
    /// when little is left.
    fn power(&mut self, host: &mut dyn Host, battery: Option<BatteryInfo>) {
        let before = self.plugged_in.filter(|_| battery.is_some());
        let state = battery.as_ref().map(|battery| battery.state);
        // While it does not say, nothing has changed.
        self.plugged_in = state.and_then(BatteryState::plugged_in).or(before);
        let flipped = before.is_some() && self.plugged_in != before;
        self.state.battery = battery;
        let panel = &self.state.settings.panel;
        let levels = [panel.low_battery, panel.very_low_battery];
        // Nobody would see it now, so it is said later.
        let unseen = self.hidden || self.shell.is_open();
        let used = self.plugged_in == Some(false) && !unseen;
        let percent = self.state.battery.as_ref().map(|battery| battery.percent);
        let news = if percent.is_some_and(|percent| self.low_battery.falls(percent, used, levels)) {
            Some((News::LowBattery, LOW_BATTERY_SECONDS))
        } else {
            (flipped && panel.announce_power).then_some((News::Power, POWER_SECONDS))
        };
        if let Some((news, seconds)) = news {
            self.shell.tell(&self.state, news, seconds, host.now());
        }
    }

    /// Takes in what the speakers do, and tells of it.
    fn heard(&mut self, host: &mut dyn Host, sound: Sound) {
        let now = host.now();
        let change = self.speakers.hear(&sound, now);
        self.state.sound = sound;
        let (news, seconds) = match change {
            Some(sound::Change::Volume) => (News::Volume, VOLUME_SECONDS),
            Some(sound::Change::Device) => (News::Speakers, SPEAKERS_SECONDS),
            None => return,
        };
        // Some notices matter more.
        if self.watching.sound && !self.shell.insists(now) {
            self.shell.tell(&self.state, news, seconds, now);
        }
    }

    /// Looks at files that go on the shelf. Whoever waits for an `answer` has made a
    /// mistake if one of them is not there.
    fn shelve(&self, host: &dyn Host, paths: Vec<String>, answer: Option<Answer>) {
        let proxy = host.proxy();
        self.elsewhere.meanwhile(move || {
            let files: Vec<_> = paths.into_iter().map(look_at).collect();
            if let Some(answer) = answer {
                if let Some((gone, _)) = files.iter().find(|(_, is_there)| !is_there) {
                    return answer.give(Err(format!("there is no file {}", gone.path)));
                }
                answer.give(Ok(String::new()));
            }
            let files = files.into_iter().map(|(file, _)| file);
            proxy.send(Message::Found(files.collect()));
        });
    }

    /// Puts files on the shelf.
    fn put_on_shelf(&mut self, host: &mut dyn Host, files: &[Found]) {
        for Found { path, size, is_dir } in files {
            let added = self.state.shelf.add(path, *size, *is_dir, self.state.unix);
            if added.is_some() {
                host.picture_of(path, FILE_SIDE);
            }
        }
        self.shelf_changed(host.now());
    }

    /// Has the names of the files on the shelf written, and lets go of the pictures of
    /// those that are no longer there.
    fn shelf_changed(&mut self, now: f64) {
        self.shelf_file.changed(now + SAVE_DELAY);
        let items = self.state.shelf.items();
        self.state
            .pictures
            .retain(|path, _| items.iter().any(|item| item.path == *path));
    }

    /// Ends the timers that are over, and says so.
    fn end_timers(&mut self, host: &mut dyn Host) {
        let settings = &self.state.settings.timers;
        let plan = Plan::new(settings);
        let mut over = self.state.timers.tick(self.state.unix, &plan);
        let Some(last) = over.pop() else {
            return;
        };
        self.timers_file.changed(host.now() + SAVE_DELAY);
        if settings.enabled {
            if settings.sound {
                host.ring();
            }
            // Loading the sound may have taken a moment.
            let now = host.now();
            self.shell
                .tell(&self.state, News::Timer(last), TIMER_SECONDS, now);
        }
    }

    /// Finds out what begins next.
    fn look_ahead(&mut self) {
        // What began already is no news, and neither is what was said.
        let time = self.state.time;
        let after = self.reminded.map_or(time, |reminded| reminded.max(time));
        let next = self.state.agenda.next(after);
        self.upcoming = next.first().map(|event| event.start);
    }

    /// When to say that something begins.
    fn reminder(&self) -> Option<DateTime> {
        let settings = &self.state.settings.calendar;
        let ahead = SignedDuration::from_mins(settings.remind.into());
        let wanted = settings.enabled && settings.remind > 0 && !self.resting;
        let start = self.upcoming.filter(|_| wanted)?;
        Some(start.saturating_sub(ahead))
    }

    /// Says what begins soon.
    fn remind(&mut self, host: &mut dyn Host) {
        let time = self.state.time;
        if self.upcoming.is_some_and(|start| start <= time) {
            // The computer slept through it.
            self.look_ahead();
        }
        if self.reminder().is_none_or(|due| due > time) {
            return;
        }
        let Some(start) = self.upcoming else {
            return;
        };
        let before = start.saturating_sub(SignedDuration::from_millis(1));
        let events = self.state.agenda.next(before);
        let Some(first) = events.first() else {
            return;
        };
        let title = match events.len() {
            1 => first.title.clone(),
            count => format!("{} and {} more", first.title, count - 1),
        };
        let left = start.duration_since(time).as_secs().max(0);
        let news = News::Event {
            title,
            minutes: u32::try_from((left + 59) / 60).unwrap_or(0),
            call: events.iter().any(|event| event.is_call()),
        };
        self.reminded = Some(start);
        self.look_ahead();
        if self.state.settings.calendar.sound {
            host.ring();
        }
        self.shell
            .tell(&self.state, news, EVENT_SECONDS, host.now());
    }

    /// When to say that there is still a goal.
    fn next_nudge(&self) -> Option<f64> {
        let settings = &self.state.settings.counters;
        let wanted = settings.enabled && settings.remind > 0 && !self.resting;
        let behind = wanted && self.state.counters.behind().is_some();
        behind.then(|| self.counted + f64::from(settings.remind) * 3600.0)
    }

    /// Says how much is left of a goal, if nothing was counted for a while.
    fn nudge(&mut self, host: &mut dyn Host) {
        let now = host.now();
        if self.next_nudge().is_none_or(|due| due > now) {
            return;
        }
        if let Some((counter, tally)) = self.state.counters.behind() {
            let news = News::Goal {
                name: counter.name.clone(),
                progress: tally.progress(self.state.region()),
            };
            self.counted = now;
            self.shell.tell(&self.state, news, EVENT_SECONDS, now);
        }
    }

    /// When something has to happen next.
    fn next_wake(&self, now: f64) -> Option<f64> {
        let at = |unix: u64| now + unix.saturating_sub(self.state.unix) as f64 / 1000.0;
        let plan = Plan::new(&self.state.settings.timers);
        let wakes = [
            // Nobody sees what moves while the screen is dark or locked.
            self.shell.next_wake().filter(|_| !self.resting),
            self.settings_file.due(),
            self.timers_file.due(),
            self.counters_file.due(),
            self.uses_file.due(),
            self.shelf_file.due(),
            self.clips_save_at,
            self.state.forgotten.first().map(|gone| gone.until),
            self.notes_save_at,
            self.playing.due().map(at),
            self.state.timers.next_end(&plan).map(at),
            self.next_nudge(),
            self.translate_at,
            self.camera_due,
            self.read_at.filter(|_| self.shell.has_untold()),
            self.feeds.due().filter(|_| !self.resting).map(at),
            self.updates.due().filter(|_| !self.resting).map(at),
            self.reminder().map(|due| {
                let left = due.duration_since(self.state.time);
                now + left.as_secs_f64().max(0.0)
            }),
        ];
        wakes.into_iter().flatten().min_by(f64::total_cmp)
    }

    /// Has the camera on while somebody looks into the mirror, and never else.
    fn sync_camera(&mut self, host: &mut dyn Host) {
        let settings = &self.state.settings.mirror;
        let mirror = self.shell.is_open()
            && self.shell.view() == View::Page(Page::Mirror)
            && settings.enabled
            && !self.resting;
        let came = mirror && !self.watching.mirror;
        self.watching.mirror = mirror;
        let changes = if mirror {
            came && settings.starts && self.state.camera == Camera::Off
        } else {
            self.state.camera != Camera::Off
        };
        if changes {
            self.state.camera = if mirror {
                Camera::Starting
            } else {
                Camera::Off
            };
            self.shell.handle(&self.state, None, host.now());
        }
        let on = matches!(
            self.state.camera,
            Camera::Starting | Camera::Asking | Camera::On(_)
        );
        let settings = &self.state.settings.mirror;
        let lens = (on && self.shell.glass() != (0, 0)).then(|| Lens {
            camera: settings.camera.clone(),
            size: self.shell.glass(),
            flipped: settings.flipped,
            zoom: settings.zoom,
        });
        if lens != self.watching.lens {
            let camera = |lens: &Option<Lens>| lens.as_ref().map(|lens| lens.camera.clone());
            if camera(&lens) != camera(&self.watching.lens) {
                self.camera_due = None;
            }
            host.watch_camera(lens.as_ref());
            self.watching.lens = lens;
        }
    }

    /// Takes in what became of the camera. Returns whether that is only a new picture.
    fn see(&mut self, now: f64, sight: Sight) -> bool {
        if self.watching.lens.is_none() {
            // It was turned off since.
            return true;
        }
        let shows = matches!(self.state.camera, Camera::On(_));
        if self.trace && !(shows && matches!(sight, Sight::Picture(_))) {
            eprintln!("oriel: the camera says {sight:?}");
        }
        self.camera_due = None;
        match sight {
            Sight::Asked => self.state.camera = Camera::Asking,
            Sight::On { names, used } => {
                self.state.cameras = names;
                self.state.used = used;
                self.camera_due = Some(now + CAMERA_WARM_UP);
                if !shows {
                    self.state.camera = Camera::Starting;
                }
            }
            Sight::Picture(film) => {
                self.camera_due = Some(now + CAMERA_PATIENCE);
                if let Some(picture) = film.take() {
                    self.state.camera = Camera::On(picture);
                }
                return shows;
            }
            Sight::Denied => self.state.camera = Camera::Denied,
            Sight::Missing => self.state.camera = Camera::Missing,
            Sight::Broken => self.state.camera = Camera::Broken,
        }
        false
    }

    /// Notices when the camera shows nothing any more.
    fn check_camera(&mut self, now: f64) {
        if self.camera_due.take_if(|due| *due <= now).is_some() {
            self.state.camera = Camera::Broken;
            self.shell.handle(&self.state, None, now);
        }
    }

    fn save_notes(&mut self, host: &dyn Host) {
        self.notes_save_at = None;
        self.notes_folder.save(&mut self.state.notes, &host.proxy());
    }

    fn save_if_due(&mut self, host: &dyn Host, now: f64) {
        if self.notes_save_at.is_some_and(|at| at <= now) {
            self.save_notes(host);
        }
        self.settings_file
            .save(now, || self.state.settings.to_json());
        self.timers_file.save(now, || {
            serde_json::to_string(&self.state.timers).unwrap_or_default()
        });
        self.counters_file.save(now, || {
            serde_json::to_string(&self.state.counters).unwrap_or_default()
        });
        self.uses_file.save(now, || {
            serde_json::to_string(&self.state.uses).unwrap_or_default()
        });
        self.shelf_file.save(now, || {
            let mut paths = self.state.shelf.paths();
            paths.retain(|_| self.state.settings.shelf.keep);
            serde_json::to_string(&paths).unwrap_or_default()
        });
        if !self.state.forgotten.is_empty() {
            self.let_go(now);
        }
        if self.clips_save_at.is_some_and(|at| at <= now) {
            self.clips_save_at = None;
            self.store.save(&self.state.clips);
        }
    }

    /// Takes in what a player says.
    fn hear(&mut self, host: &mut dyn Host, state: MediaState, cover: Option<Arc<Cover>>) {
        // This may have been on its way when the player was switched off.
        if !self.watching.media {
            return;
        }
        let mut state = state;
        if state.app_name.is_empty() && !state.app_id.is_empty() {
            state.app_name = host.app_name(&state.app_id);
        }
        if self.trace {
            let artwork = cover.as_ref().map_or("no".to_owned(), |cover| {
                let pixels = cover.picture.pixels();
                format!("{} x {} pixels of", pixels.width(), pixels.height())
            });
            eprintln!(
                "oriel: {} \"{}\" by \"{}\" from {}, {artwork} artwork",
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
        let changes = self.playing.report(state, cover, self.state.unix);
        let now = host.now();
        let player = &self.state.settings.player;
        if changes.track && player.announce && player.enabled && !self.is_ignored() {
            let seconds = f64::from(player.announce_seconds);
            self.state.media = self.playing.state().clone();
            self.shell.tell(&self.state, News::Track, seconds, now);
        }
        self.show_playing();
    }

    /// Whether nobody wants to know about the application that plays.
    fn is_ignored(&self) -> bool {
        let media = self.playing.state();
        let (id, name) = (media.app_id.to_lowercase(), media.app_name.to_lowercase());
        let ignored = &self.state.settings.player.ignore_apps;
        ignored
            .iter()
            .map(|app| app.to_lowercase())
            .any(|app| app == id || app == name)
    }

    /// Shows what plays.
    fn show_playing(&mut self) {
        if self.is_ignored() {
            self.state.media = MediaState::unavailable();
            self.state.cover = None;
        } else {
            self.state.media = self.playing.state().clone();
            self.state.cover = self.playing.artwork().cloned();
        }
    }
}

impl Handler for App {
    fn start(&mut self, host: &mut dyn Host) {
        self.keep_time(host);
        if self.first {
            for (key, value) in host.suits() {
                self.state.settings.set(key, &value);
            }
            self.settings_file.changed(host.now() + SAVE_DELAY);
        }
        self.state.versions.command = updates::command();
        self.state.languages = translator::own_languages();
        self.state.translation.nobody = self.translates() == Means::Nobody;
        self.choose_display(host);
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
        self.state.clips.take_dropped();
        self.store.tidy(&self.state.clips);
        let timers = self.timers_file.read();
        self.state.timers = timers
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        // What ended while Oriel did not run is shown, but it is too late to ring.
        let plan = Plan::new(&self.state.settings.timers);
        self.state.timers.tick(self.state.unix, &plan);
        let counters = self.counters_file.read();
        self.state.counters = counters
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        self.state.counters.begin(self.state.counting_day());
        self.counted = host.now();
        let uses = self.uses_file.read();
        self.state.uses = uses
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if let Some(text) = self.shelf_file.read() {
            let paths: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
            let files = paths.into_iter().map(look_at);
            let files = files.filter_map(|(file, is_there)| is_there.then_some(file));
            let files: Vec<_> = files.collect();
            self.put_on_shelf(host, &files);
        }
        host.show_tray(self.state.settings.general.tray_icon);
        self.register_shortcuts(host);
        // The list of login items is the system's, and may have been changed there.
        let opens = host.opens_at_login();
        if self.state.settings.general.launch_at_login != opens {
            self.state.settings.general.launch_at_login = opens;
            self.settings_file.changed(host.now() + SAVE_DELAY);
        }
        if let Some(line) = &mut self.line {
            line.listen(host.proxy());
        }
        if self.first {
            let hello = Some(View::Welcome);
            self.shell.open(&self.state, hello, host.now());
            self.shell.listen(&self.state, host.now());
        }
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn event(&mut self, host: &mut dyn Host, event: Event) {
        self.keep_time(host);
        let there = matches!(
            event,
            Event::Moved(_) | Event::Pressed { .. } | Event::Scrolled { .. } | Event::Key { .. }
        );
        if there && self.resting {
            // Not every system says that somebody is back.
            self.system(host, SystemEvent::Active);
        }
        self.shell.handle(&self.state, Some(event), host.now());
        self.flush(host);
    }

    fn message(&mut self, host: &mut dyn Host, message: Message) {
        self.keep_time(host);
        match message {
            Message::Media { state, cover } => self.hear(host, state, cover),
            Message::FilePicture { path, picture } => {
                if let Some(icon) = self.state.icons.get_mut(&path) {
                    icon.clone_from(&picture);
                }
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
            Message::Found(files) => self.put_on_shelf(host, &files),
            Message::Taken(files) => {
                if self.state.settings.shelf.clear_after_use {
                    self.state.shelf.remove_paths(&files);
                    self.shelf_changed(host.now());
                }
            }
            Message::Apps(apps) => self.state.set_apps(apps),
            Message::Notes { folder, notes } => {
                // The person may have chosen another one since.
                if self.notes_folder.is_at(&folder) {
                    self.state.notes.take_in(notes);
                }
            }
            Message::NotesLost => {
                if self.notes_folder.take_back(&mut self.state.notes) {
                    let due = host.now() + RETRY_DELAY;
                    self.notes_save_at.get_or_insert(due);
                }
            }
            Message::NoteKept => self.notes_folder.find(&mut self.state.notes, host.proxy()),
            Message::NoteReady { path, reveal } => {
                if reveal {
                    host.reveal(&path);
                } else {
                    host.open(&path);
                }
            }
            Message::CalendarAccess(access) => self.calendar_access(host, access),
            Message::Calendar(events) => {
                // It may have been turned off since.
                if self.watching.calendar.is_some() {
                    self.state.agenda.set(SYSTEM_CALENDAR, events);
                    self.look_ahead();
                }
            }
            Message::Camera(sight) => {
                if self.see(host.now(), sight) {
                    // This happens many times a second, and nothing else is different.
                    self.shell.refresh(&self.state, host.now());
                    self.flush(host);
                    return;
                }
            }
            Message::Note(_) => {}
            Message::Stats(snapshot) => {
                self.state.history.push(&snapshot);
                self.state.stats = Some(*snapshot);
                self.state.measured = host.now();
            }
            Message::Battery(battery) => self.power(host, battery),
            Message::Sound(sound) => self.heard(host, sound),
            Message::Feed { link, events, kept } => self.feed(&link, events, kept),
            Message::Translated { question, answer } => {
                self.state.translation.hear(question, answer);
            }
            Message::Newest(newest) => {
                if self.updates.heard(&newest, self.state.unix) {
                    self.state.versions.hear(newest);
                }
            }
            Message::Languages(languages) => self.state.translation.languages = languages,
            Message::Clipboard {
                clip,
                app,
                concealed,
            } => self.copied(host, clip, app, concealed),
            Message::Kept {
                content,
                app,
                concealed,
            } => {
                self.keeps_picture = false;
                if let Some(content) = content {
                    self.keep(host, content, app, concealed);
                }
                self.keep_copies(host);
            }
            Message::TakenOut { id, clip } => {
                if self.takes_out.take_if(|wanted| *wanted == id).is_some()
                    && let Some(clip) = clip
                {
                    self.put_back(host, id, &clip);
                }
            }
            Message::Thumbs(pictures) => self.shell.take_thumbs(pictures),
            Message::Peeked(peek) => {
                // Somebody may look at another one by now, or at none.
                let wanted = self.state.peek.as_ref().map(|peek| peek.entry);
                if wanted == Some(peek.entry) {
                    self.state.peek = Some(peek);
                }
            }
            Message::Asked(request) => self.asked(host, request),
            Message::Words { words, answer } => self.told(host, &words, answer),
            Message::System(event) => self.system(host, event),
            Message::Wished(id, wish) => return self.event(host, Event::Wished(id, wish)),
            Message::Listening => {
                // It waits for the answer, and cannot wait for a frame.
                self.read_at = None;
                let now = host.now();
                self.read_out(host, now);
            }
        }
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn wake(&mut self, host: &mut dyn Host) {
        self.keep_time(host);
        let now = host.now();
        let regrets = self.state.forgotten.len();
        self.save_if_due(host, now);
        if self.state.forgotten.len() < regrets {
            self.shell.handle(&self.state, None, now);
        }
        self.end_timers(host);
        self.remind(host);
        self.nudge(host);
        self.translate(host);
        self.check_camera(now);
        if self.playing.settle(self.state.unix) {
            self.show_playing();
            self.shell.handle(&self.state, None, now);
        }
        self.follow(host, true);
    }

    fn displays_changed(&mut self, host: &mut dyn Host) {
        self.keep_time(host);
        self.choose_display(host);
        self.shell.handle(&self.state, None, host.now());
        self.flush(host);
    }

    fn stop(&mut self, host: &mut dyn Host) {
        self.line = None;
        // Nobody should have to look at it while the disk takes its time.
        host.hide(self.display);
        // Whatever waits to be written cannot wait any longer.
        self.save_if_due(host, f64::INFINITY);
        // What was kept for a session goes with it, its pictures too.
        if self.state.settings.clipboard.keep == Keep::Session {
            self.store.tidy(&ClipboardHistory::new(0));
        }
        // All of them work meanwhile, so nobody waits for more than one that does not answer.
        self.store.finish();
        self.disk.finish();
        self.notes_folder.finish();
        if self.notes_folder.take_back(&mut self.state.notes) {
            // Once more, as there is no later.
            self.save_notes(host);
        }
    }
}

/// What the file system says about a file, and whether it is there.
fn look_at(path: String) -> (Found, bool) {
    let about = fs::metadata(&path).ok();
    let file = Found {
        path,
        size: about.as_ref().map_or(0, fs::Metadata::len),
        is_dir: about.as_ref().is_some_and(fs::Metadata::is_dir),
    };
    (file, about.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;
    use oriel_core::{counters, settings::Motion, translate::Question};
    use oriel_draw::{Picture, Pixmap, Point};
    use oriel_platform::{Preferences, Proxy, Text, Trash};
    use oriel_ui::{Button, Key, Modifiers};
    use std::{
        path::{Path, PathBuf},
        sync::{
            Mutex,
            mpsc::{Receiver, Sender, channel},
        },
        time::Duration,
    };

    /// A window system that remembers what it was asked.
    #[derive(Default)]
    struct Recorder {
        asked: Vec<String>,
        clipboard: Option<Clip>,
        displays: Vec<Display>,
        /// How often something was presented.
        frames: usize,
        /// Which display that was on.
        display: usize,
        /// Which ones the window in front and the pointer are on.
        front: Option<usize>,
        pointer: Option<usize>,
        /// Whether the display asks for frames.
        in_step: bool,
        time: f64,
        /// How far that is ahead of the time that really has passed.
        ahead: f64,
        preferences: Preferences,
        /// Whether there is nobody who could be sent something.
        alone: bool,
        /// How many pixels were different in the last frame.
        changed: usize,
        /// Where messages of other threads go, if a test waits for them.
        post: Option<Sender<Message>>,
        /// Where they are otherwise, until somebody delivers them.
        inbox: Arc<Mutex<Vec<Message>>>,
        /// Whether a screen reader listens.
        listens: bool,
        /// How often it was told something, and what it was in the end.
        told: (usize, String),
        /// When it wants to be woken up.
        wake: Option<f64>,
    }

    impl Host for Recorder {
        fn now(&self) -> f64 {
            self.time
        }

        fn ahead(&self) -> f64 {
            self.ahead
        }

        fn preferences(&self) -> Preferences {
            self.preferences
        }

        fn displays(&self) -> &[Display] {
            &self.displays
        }

        fn present(&mut self, frame: &Frame) {
            self.frames += 1;
            self.display = frame.display;
            let sizes = frame
                .changed
                .iter()
                .map(|area| area.width() * area.height());
            self.changed = sizes.sum();
        }

        fn hide(&mut self, display: usize) {
            self.display = display;
            self.asked.push("hide".into());
        }

        fn follow_front(&mut self, on: bool) {
            self.asked.push(format!("follow {on}"));
        }

        fn front_display(&mut self) -> Option<usize> {
            self.front
        }

        fn pointer_display(&mut self) -> Option<usize> {
            self.pointer
        }

        fn in_step(&self) -> bool {
            self.in_step
        }

        fn is_read(&self) -> bool {
            self.listens
        }

        fn read_out(&mut self, spoken: oriel_ui::spoken::Spoken) {
            self.told = (self.told.0 + 1, spoken.to_string());
        }

        fn wake_at(&mut self, time: Option<f64>) {
            self.wake = time;
        }

        fn show_pointer(&mut self, _pointer: oriel_platform::Pointer) {}

        fn take_keys(&mut self, _needed: Keyboard) {}

        fn proxy(&self) -> Proxy {
            let (post, inbox) = (self.post.clone(), self.inbox.clone());
            Proxy::new(move |message| match &post {
                Some(post) => drop(post.send(message)),
                None => inbox.lock().unwrap().push(message),
            })
        }

        fn watch_sound(&mut self, on: bool) {
            self.asked.push(format!("sound {on}"));
        }

        fn watch_media(&mut self, on: bool, _trace: bool) {
            self.asked.push(format!("media {on}"));
        }

        fn media(&mut self, _command: oriel_core::media::MediaCommand) {}

        fn find_apps(&mut self) {
            self.asked.push("apps".into());
        }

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

        fn check_battery(&mut self) {
            self.asked.push("check battery".into());
        }

        fn watch_clipboard(&mut self, on: bool) {
            self.asked.push(format!("clipboard {on}"));
        }

        fn check_clipboard(&mut self) {
            self.asked.push("check clipboard".into());
        }

        fn check_calendar(&mut self) {
            self.asked.push("check calendar".into());
        }

        fn ask_calendar(&mut self) {
            self.asked.push("ask calendar".into());
        }

        fn watch_calendar(&mut self, days: Option<Range<Date>>) {
            self.asked.push(format!("calendar {}", days.is_some()));
        }

        fn watch_camera(&mut self, lens: Option<&Lens>) {
            let off = "camera off".to_string();
            let on = lens.map(|lens| format!("camera {} on", lens.camera));
            self.asked.push(on.unwrap_or(off));
        }

        fn boot_names(&self) -> Vec<String> {
            vec!["test".into()]
        }

        fn copy(&mut self, clip: &Clip) {
            self.clipboard = Some(clip.clone());
        }

        fn paste(&mut self) -> Option<String> {
            match &self.clipboard {
                Some(Clip::Text(text)) => Some(text.plain.clone()),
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

        fn trash(&self) -> Trash {
            |path| fs::remove_file(path).map_err(|error| error.to_string())
        }

        fn picture_of(&mut self, path: &str, side: usize) {
            self.asked.push(format!("picture {path} {side}"));
        }

        fn share(&mut self, paths: &[String]) -> Result<(), String> {
            self.asked.push(format!("share {}", paths.join(" ")));
            if self.alone {
                return Err("There is nobody".into());
            }
            Ok(())
        }

        fn drag(&mut self, paths: &[String]) {
            self.asked.push(format!("drag {}", paths.join(" ")));
        }

        fn tap(&mut self) {
            self.asked.push("tap".into());
        }

        fn ring(&mut self) {
            self.asked.push("ring".into());
        }

        fn show_tray(&mut self, on: bool) {
            self.asked.push(format!("tray {on}"));
        }

        fn shortcuts(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
            let keys = wanted.iter().map(|(_, keys)| keys.clone());
            let set: Vec<String> = keys.filter(|keys| !keys.is_empty()).collect();
            self.asked.push(format!("{} shortcuts", set.len()));
            // Another program has these.
            let taken = |keys: &String| keys.ends_with("+H");
            set.into_iter().filter(taken).collect()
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

        fn suits(&self) -> Vec<(&'static str, serde_json::Value)> {
            vec![("panel.hide_idle", true.into())]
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

    /// Hands the program what was sent to it.
    fn deliver(app: &mut App, host: &mut Recorder) {
        let sent = std::mem::take(&mut *host.inbox.lock().unwrap());
        for message in sent {
            app.message(host, message);
        }
    }

    /// Files are dropped on the panel.
    fn shelve(app: &mut App, host: &mut Recorder, paths: &[&str]) {
        let paths = paths.iter().map(|&path| path.into()).collect();
        app.perform(host, Action::Shelve(paths));
        deliver(app, host);
    }

    /// A program in a folder of its own, started on a recorder.
    fn start(name: &str) -> (App, Recorder, PathBuf) {
        let folder = std::env::temp_dir().join(format!("oriel-app-{}-{name}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        // Not for the first time.
        let folders = Folders::under(&folder);
        files::write(&folders.settings_file(), "{}").unwrap();
        let mut app = App::new(folders);
        // Tests look at files right after what changed them.
        app.disk.finish();
        app.notes_folder.finish();
        app.elsewhere.finish();
        app.store.finish();
        let mut host = Recorder::default();
        app.start(&mut host);
        (app, host, folder)
    }

    #[test]
    fn a_pointer_that_passes_while_frames_are_painted_does_not_open_it() {
        let (mut app, mut host, folder) = start("passing");
        let body = app.shell.body(5.0);
        let (mut real, mut seen) = (5.0, 0.0_f64);
        // It says where it is every 4 milliseconds, and every fourth time a frame is
        // painted that is seen later.
        for step in 1..90_u8 {
            real += 0.004;
            if step % 4 == 0 {
                seen = real + 0.033;
                (host.time, host.ahead) = (seen, 0.033);
                app.wake(&mut host);
            }
            (host.time, host.ahead) = (seen.max(real), (seen - real).max(0.0));
            let at = Point::new(body.x + 2.0 * f32::from(step), 2.0);
            app.event(&mut host, Event::Moved(at));
            assert!(!app.shell.is_open(), "after {step} moves");
        }
        (host.time, host.ahead) = (real + 0.1, 0.0);
        app.wake(&mut host);
        assert!(app.shell.is_open(), "it stopped there");
        app.stop(&mut host);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_first_start_says_hello_and_no_other() {
        let folder = std::env::temp_dir().join(format!("oriel-first-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        for hello in [true, false] {
            let mut app = App::new(Folders::under(&folder));
            let mut host = Recorder::default();
            app.start(&mut host);
            assert_eq!(app.shell.is_open(), hello);
            assert_eq!(app.shell.view() == View::Welcome, hello);
            assert!(app.state.settings.panel.hide_idle, "as the system suggests");
            app.stop(&mut host);
        }
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_second_one_asks_the_first() {
        let (mut app, mut host, folder) = start("told");
        let mut ask = |app: &mut App, text: &str| {
            let (answer, arrives) = Answer::new();
            let words = text.split(' ').filter(|word| !word.is_empty());
            let words = words.map(str::to_owned).collect();
            app.message(&mut host, Message::Words { words, answer });
            deliver(app, &mut host);
            arrives.try_recv().expect("the answer comes right away")
        };
        assert_eq!(ask(&mut app, ""), Ok(String::new()));
        assert!(
            app.shell.is_open(),
            "whoever starts it again wants to see it"
        );
        ask(&mut app, "toggle").unwrap();
        assert!(!app.shell.is_open());
        let said = ask(&mut app, "timer tea 4 min").unwrap();
        assert!(said.starts_with("4 min, until "), "{said}");
        assert!(ask(&mut app, "timer soon").unwrap_err().contains("4 min"));
        assert_eq!(app.state.timers.countdowns[0].name, "tea");
        assert!(ask(&mut app, "set stats.interval 3").is_ok());
        assert_eq!(app.state.settings.stats.interval, 3.0);
        assert_eq!(ask(&mut app, "get stats.interval"), Ok("3".into()));
        assert!(ask(&mut app, "theme paper").is_ok());
        assert_eq!(
            ask(&mut app, "get appearance.background"),
            Ok("solid".into())
        );
        let missing = ask(&mut app, "add /no/such/file").unwrap_err();
        assert!(missing.contains("/no/such/file"));
        let file = folder.join("a.txt");
        fs::create_dir_all(&folder).unwrap();
        fs::write(&file, "a").unwrap();
        ask(&mut app, &format!("add {}", file.display())).unwrap();
        assert_eq!(app.state.shelf.items().len(), 1);
        assert!(ask(&mut app, "dance").is_err());
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn every_song_comes_with_its_own_cover() {
        let (mut app, mut host, folder) = start("cover");
        app.state.settings.player.ignore_apps = vec!["Loud".into()];
        let cover = |color| {
            let picture = Pixmap::from_pixels(2, 2, vec![color; 4]);
            Cover::new(&picture.to_png(), 2).map(Arc::new)
        };
        let (red, blue) = (cover(0xFFFF_0000), cover(0xFF00_00FF));
        assert!(red.is_some() && red != blue);
        for (title, app_id, cover, shown) in [
            ("One", "player", &red, &red),
            // It is not known yet, so the last one stays for a moment.
            ("Two", "player", &None, &red),
            ("Two", "player", &blue, &blue),
            ("Two", "player", &None, &blue),
            ("Three", "loud", &red, &None),
        ] {
            let state = MediaState {
                available: true,
                playing: true,
                app_id: app_id.into(),
                title: title.into(),
                ..MediaState::default()
            };
            let cover = cover.clone();
            app.message(&mut host, Message::Media { state, cover });
            assert_eq!(&app.state.cover, shown, "{title}");
        }
        // Whoever changes their mind does not wait for the next song.
        let mut ignore = |apps: &[&str]| {
            let set = Action::Set("player.ignore_apps", serde_json::json!(apps));
            app.perform(&mut host, set);
            (app.state.media.title.clone(), app.state.cover.clone())
        };
        assert_eq!(ignore(&[]), ("Three".into(), red));
        assert_eq!(ignore(&["LOUD"]), (String::new(), None));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn nothing_is_drawn_while_nobody_can_see_it() {
        let (mut app, mut host, folder) = start("dark");
        let state = MediaState {
            available: true,
            playing: true,
            title: "One".into(),
            ..MediaState::default()
        };
        app.message(&mut host, Message::Media { state, cover: None });
        rest(&mut app, &mut host);
        let moves = |host: &Recorder| host.wake.is_some_and(|at| at < host.time + 0.5);
        assert!(moves(&host), "the bars dance");
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(host.wake, None);
        app.message(&mut host, Message::System(SystemEvent::Active));
        assert!(moves(&host));

        // Nobody says it, but there is somebody.
        app.message(&mut host, Message::System(SystemEvent::Resting));
        app.event(&mut host, Event::Left);
        assert_eq!(host.wake, None);
        app.event(&mut host, Event::Moved(Point::new(-50.0, -50.0)));
        assert!(moves(&host));
        app.message(&mut host, Message::System(SystemEvent::Resting));
        app.message(&mut host, Message::Asked(Request::Open));
        assert!(moves(&host));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_player_can_be_switched_off_and_on() {
        let (mut app, mut host, folder) = start("player");
        assert!(host.asked.contains(&"media true".to_string()));
        let one = MediaState {
            available: true,
            title: "One".into(),
            ..MediaState::default()
        };
        // What the panel shows once a player has said this.
        let hear = |app: &mut App, host: &mut Recorder| {
            let (state, cover) = (one.clone(), None);
            app.message(host, Message::Media { state, cover });
            app.state.media.title.clone()
        };
        assert_eq!(hear(&mut app, &mut host), "One");
        for (on, then) in [(false, ""), (true, "One")] {
            host.asked.clear();
            app.perform(&mut host, Action::Set("player.enabled", on.into()));
            app.flush(&mut host);
            assert_eq!(host.asked, [format!("media {on}")]);
            assert_eq!(app.state.media.title, "", "nobody has said it again");
            assert_eq!(hear(&mut app, &mut host), then, "on: {on}");
        }
        fs::remove_dir_all(folder).ok();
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
    fn plugging_in_and_out_is_announced() {
        let (mut app, mut host, folder) = start("charger");
        let says = |app: &mut App, host: &mut Recorder, state: Option<BatteryState>| {
            // The last notice is over by now.
            for _ in 0..3 {
                host.time += 5.0;
                app.wake(host);
            }
            let closed = app.shell.body(host.time).h;
            let battery = state.map(|state| BatteryInfo {
                percent: 50.0,
                state,
                ..BatteryInfo::default()
            });
            app.message(host, Message::Battery(battery));
            host.time += 1.0;
            app.wake(host);
            app.shell.body(host.time).h > closed + 10.0
        };
        for (state, said) in [
            // It begins like that.
            (Some(BatteryState::Discharging), false),
            (Some(BatteryState::Unknown), false),
            (Some(BatteryState::Waiting), true),
            (Some(BatteryState::Charging), false),
            (Some(BatteryState::Unknown), false),
            (Some(BatteryState::Full), false),
            (Some(BatteryState::Discharging), true),
            // Another battery begins anew.
            (None, false),
            (Some(BatteryState::Charging), false),
        ] {
            assert_eq!(says(&mut app, &mut host, state), said, "{state:?}");
        }
        app.state.settings.panel.announce_power = false;
        let unplugged = Some(BatteryState::Discharging);
        assert!(!says(&mut app, &mut host, unplugged), "not wanted");
        app.message(&mut host, Message::System(SystemEvent::Power));
        assert_eq!(host.asked.last().unwrap(), "check battery");
        fs::remove_dir_all(folder).ok();
    }

    /// Tells the charge of a battery that is used.
    fn drain(app: &mut App, host: &mut Recorder, percent: f32) {
        let battery = BatteryInfo {
            percent,
            state: BatteryState::Discharging,
            ..BatteryInfo::default()
        };
        app.message(host, Message::Battery(Some(battery)));
    }

    /// Goes on until nothing is left to do.
    fn settle(app: &mut App, host: &mut Recorder) {
        while let Some(wake) = app.shell.next_wake() {
            host.time = wake.max(host.time + 0.016);
            app.wake(host);
        }
    }

    #[test]
    fn the_volume_is_shown_while_it_changes() {
        let (mut app, mut host, folder) = start("volume");
        rest(&mut app, &mut host);
        assert!(!host.asked.contains(&"sound true".to_owned()), "it is off");
        app.perform(&mut host, Action::Set("panel.announce_volume", true.into()));
        app.flush(&mut host);
        assert_eq!(host.asked.last().map(String::as_str), Some("sound true"));
        let mut hear = |app: &mut App, device: &str, volume: f32| {
            let sound = Sound {
                device: device.into(),
                volume: Some(volume),
                muted: false,
            };
            app.message(&mut host, Message::Sound(sound));
            let height = app.shell.body(host.time + 1.0).h;
            host.time += 1.0;
            app.wake(&mut host);
            height
        };
        let closed = hear(&mut app, "Speakers", 0.5);
        for volume in [0.6, 0.7, 0.8] {
            let height = hear(&mut app, "Speakers", volume);
            assert!(height > closed + 20.0, "it stays while that goes on");
        }
        rest(&mut app, &mut host);
        assert_eq!(app.shell.body(host.time).h, closed);
        let mut told = |volume| {
            let sound = Sound {
                device: "Headphones".into(),
                volume: Some(volume),
                muted: false,
            };
            app.message(&mut host, Message::Sound(sound));
            app.shell.rests(host.time)
        };
        assert!(!told(0.3), "it moved to another device");
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert!(host.asked.contains(&"sound false".to_owned()));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_low_battery_is_seen_in_full_screen() {
        for motion in [Motion::Smooth, Motion::Off] {
            let (mut app, mut host, folder) = start("low-battery");
            app.state.settings.appearance.motion = motion;
            app.message(&mut host, Message::System(SystemEvent::FullScreen(true)));
            drain(&mut app, &mut host, 21.0);
            assert!(app.shell.is_hidden());
            drain(&mut app, &mut host, 20.0);
            assert!(!app.shell.is_hidden());
            let begin = host.time;
            settle(&mut app, &mut host);
            assert!(app.shell.is_hidden(), "it goes when it was seen");
            assert!(host.time - begin >= LOW_BATTERY_SECONDS);
            // Whatever moves on the closed shape later does not bring it back.
            drain(&mut app, &mut host, 19.0);
            app.state.settings.panel.closed_left = vec![Glance::Date];
            app.wake(&mut host);
            assert!(app.shell.is_hidden());
            drain(&mut app, &mut host, 9.0);
            assert!(!app.shell.is_hidden(), "the second level");
            fs::remove_dir_all(folder).ok();
        }
    }

    #[test]
    fn a_low_battery_waits_until_it_can_be_seen() {
        let (mut app, mut host, folder) = start("low-battery-later");
        app.message(&mut host, Message::Asked(Request::Toggle));
        drain(&mut app, &mut host, 20.0);
        app.message(&mut host, Message::Asked(Request::Toggle));
        app.message(&mut host, Message::Asked(Request::Hide));
        drain(&mut app, &mut host, 19.0);
        assert!(app.shell.is_hidden(), "nobody wants to see it");
        app.message(&mut host, Message::Asked(Request::Hide));
        assert!(!app.shell.insists(host.time));
        drain(&mut app, &mut host, 18.0);
        assert!(app.shell.insists(host.time));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_shelf_says_why_files_were_not_sent() {
        const SHELF: View = View::Page(Page::Shelf);
        let (mut app, mut host, folder) = start("unsent");
        app.message(&mut host, Message::Asked(Request::Show(SHELF)));
        host.alone = true;
        app.perform(&mut host, Action::Share(vec!["/tmp/a.txt".into()]));
        app.wake(&mut host);
        assert_eq!(app.state.unsent.as_deref(), Some("There is nobody"));
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert_eq!(app.state.unsent, None, "later may be different");
        app.message(&mut host, Message::Asked(Request::Show(SHELF)));
        app.perform(&mut host, Action::Share(vec!["/tmp/a.txt".into()]));
        host.alone = false;
        app.perform(&mut host, Action::Share(vec!["/tmp/a.txt".into()]));
        assert_eq!(app.state.unsent, None);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn timers_end_and_survive_a_restart() {
        let (mut app, mut host, folder) = start("timers");
        for (name, length) in [("Long", 60_000), ("Short", 1)] {
            let name = name.into();
            let command = oriel_core::timers::Command::Add { name, length };
            app.perform(&mut host, Action::Timer(command));
        }
        assert!(app.next_wake(0.0).is_some_and(|at| at < 0.1));
        std::thread::sleep(std::time::Duration::from_millis(3));
        app.wake(&mut host);
        let over = |app: &App| {
            let countdowns = app.state.timers.countdowns.iter();
            countdowns.map(|c| c.over).collect::<Vec<_>>()
        };
        assert_eq!(over(&app), [true, false]);
        assert_eq!(
            host.asked.iter().filter(|asked| *asked == "ring").count(),
            1
        );
        assert!(app.next_wake(0.0).is_some_and(|at| at <= SAVE_DELAY));
        app.stop(&mut host);
        let mut again = App::new(Folders::under(&folder));
        again.start(&mut host);
        assert_eq!(over(&again), [true, false]);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn counters_are_kept_and_their_goals_are_not_forgotten() {
        let (mut app, mut host, folder) = start("counters");
        let (name, what) = counters::read("Water 2 glasses", app.state.here()).unwrap();
        let count = |app: &App| match &app.state.counters.list[0].what {
            counters::What::Tally(tally) => tally.count,
            counters::What::Date(date) => panic!("{date:?}"),
        };
        app.perform(
            &mut host,
            Action::Counter(counters::Command::Add { name, what }),
        );
        assert_eq!(app.next_nudge(), None, "only if the person wants it");
        app.perform(&mut host, Action::Set("counters.remind", 2.into()));
        assert_eq!(app.next_nudge(), Some(7200.0));
        host.time = 7200.0;
        app.wake(&mut host);
        assert_eq!(app.next_nudge(), Some(14_400.0), "and not all the time");
        host.time = 9000.0;
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(app.next_nudge(), None);
        app.message(&mut host, Message::System(SystemEvent::Active));
        assert_eq!(app.next_nudge(), Some(9000.0 + 7200.0));
        let id = app.state.counters.list[0].id;
        for _ in 0..2 {
            let command = counters::Command::Step { id, back: false };
            app.perform(&mut host, Action::Counter(command));
        }
        assert_eq!(app.next_nudge(), None, "it is enough");
        app.stop(&mut host);
        let mut again = App::new(Folders::under(&folder));
        again.start(&mut host);
        assert_eq!(count(&again), counters::Amount::whole(2));
        // The next day has not seen any water yet.
        let tomorrow = again.state.counting_day().tomorrow().unwrap();
        assert!(again.state.counters.begin(tomorrow));
        assert!(count(&again).is_zero());
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn text_is_translated_once_nobody_types_any_more() {
        let (mut app, mut host, folder) = start("translate");
        let ask = |text: &str| {
            Action::Translate(Some(Question {
                text: text.into(),
                from: None,
                to: "en".into(),
                second: "es".into(),
            }))
        };
        host.time = 5.0;
        app.perform(&mut host, ask("G"));
        host.time = 5.2;
        app.perform(&mut host, ask("Gu"));
        assert_eq!(app.translate_at, Some(5.2 + TYPING), "there may be more");
        app.perform(&mut host, ask("Guten Morgen"));
        assert_eq!(app.translate_at, Some(5.2), "that was pasted");
        assert!(app.state.translation.is_waiting());
        app.perform(&mut host, Action::Translate(None));
        assert!(app.translate_at.is_none() && !app.state.translation.is_waiting());
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_shortcut_translates_what_was_copied_last() {
        let (mut app, mut host, folder) = start("translate-copied");
        for text in ["first", "Guten Morgen"] {
            let copied = Message::Clipboard {
                clip: Clip::Text(text.into()),
                app: None,
                concealed: false,
            };
            app.message(&mut host, copied);
        }
        app.message(&mut host, Message::Asked(Request::Translate));
        assert_eq!(app.shell.view(), View::Page(Page::Translate));
        let asked = app.state.translation.asked.as_ref();
        assert_eq!(
            asked.map(|question| question.text.as_str()),
            Some("Guten Morgen")
        );
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_text_goes_to_a_server_only_with_its_whole_address() {
        let (mut app, mut host, folder) = start("server");
        let page = Request::Show(View::Page(Page::Translate));
        app.message(&mut host, Message::Asked(page.clone()));
        let question = Question {
            text: "Guten Morgen".into(),
            from: None,
            to: "en".into(),
            second: "es".into(),
        };
        app.perform(&mut host, Action::Translate(Some(question)));
        app.translate_at = None;
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        for address in ["127.0.0.1:", "127.0.0.1:9"] {
            let set = Action::Set("translate.server", address.into());
            app.perform(&mut host, set);
            assert_eq!(app.translate_at, None, "it is still being typed");
        }
        assert!(!app.state.translation.nobody);
        app.message(&mut host, Message::Asked(page));
        assert!(app.translate_at.is_some(), "now it is");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn notes_are_written_to_their_folder() {
        let (mut app, mut host, folder) = start("notes");
        let write = |app: &mut App, host: &mut Recorder, text: &str| {
            let (file, text) = ("one.md".into(), text.into());
            app.perform(host, Action::WriteNote { file, text });
        };
        write(&mut app, &mut host, "text");
        let path = folder.join("data").join("notes").join("one.md");
        assert!(!path.exists(), "it waits for more to be typed");
        assert_eq!(app.next_wake(0.0), Some(SAVE_DELAY));
        host.time = SAVE_DELAY;
        app.wake(&mut host);
        assert_eq!(fs::read_to_string(&path).unwrap(), "text");
        // Another application needs what was typed last.
        write(&mut app, &mut host, "more");
        app.perform(&mut host, Action::OpenNote("one.md".into()));
        assert_eq!(fs::read_to_string(&path).unwrap(), "more");
        deliver(&mut app, &mut host);
        let opened = format!("open {}", path.display());
        assert!(host.asked.contains(&opened), "{:?}", host.asked);
        app.perform(&mut host, Action::DeleteNote("one.md".into()));
        assert!(!path.exists() && app.state.notes.is_empty());
        // With another folder, the notes are others.
        write(&mut app, &mut host, "old");
        let new = folder.join("new");
        let value = serde_json::Value::from(new.to_string_lossy());
        app.perform(&mut host, Action::Set("notes.folder", value));
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert!(app.state.notes.is_empty());
        write(&mut app, &mut host, "here");
        app.stop(&mut host);
        assert_eq!(fs::read_to_string(new.join("one.md")).unwrap(), "here");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_calendar_is_only_read_once_it_is_wanted() {
        let (mut app, mut host, folder) = start("calendar");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        let view = View::Page(Page::Calendar);
        app.message(&mut host, Message::Asked(Request::Show(view)));
        assert!(asks(&host, "check calendar"));
        app.message(&mut host, Message::CalendarAccess(Access::Granted));
        assert!(!asks(&host, "ask calendar") && !asks(&host, "calendar true"));

        app.perform(&mut host, Action::AskCalendar);
        app.message(&mut host, Message::CalendarAccess(Access::Asked));
        assert!(asks(&host, "ask calendar") && !asks(&host, "calendar true"));
        app.message(&mut host, Message::CalendarAccess(Access::Granted));
        assert!(app.state.settings.calendar.system);
        assert_eq!(host.asked.last().unwrap(), "calendar true");
        app.message(&mut host, Message::Calendar(Vec::new()));
        assert!(app.state.agenda.is_known());

        // On a journey, everything is at another time.
        host.asked.clear();
        app.wake(&mut host);
        assert!(!asks(&host, "calendar true"));
        host.preferences.offset = 3600;
        app.wake(&mut host);
        assert!(asks(&host, "calendar true"));

        // The person can take it back in the settings of the system, and allow it there.
        app.message(&mut host, Message::CalendarAccess(Access::Denied));
        assert!(!app.state.agenda.is_known());
        host.asked.clear();
        app.message(&mut host, Message::CalendarAccess(Access::Granted));
        assert!(asks(&host, "calendar true"));
        app.message(&mut host, Message::Calendar(Vec::new()));
        assert!(app.state.agenda.is_known());
        app.perform(&mut host, Action::Set("calendar.system", false.into()));
        app.wake(&mut host);
        assert_eq!(host.asked.last().unwrap(), "calendar false");
        assert!(!app.state.agenda.is_known());
        app.message(&mut host, Message::Calendar(Vec::new()));
        assert!(!app.state.agenda.is_known(), "it comes too late");
        fs::remove_dir_all(folder).ok();
    }

    /// The app with the mirror open.
    fn before_the_mirror(name: &str, starts: bool) -> (App, Recorder, PathBuf) {
        let (mut app, mut host, folder) = start(name);
        app.perform(&mut host, Action::Set("mirror.starts", starts.into()));
        app.perform(&mut host, Action::Set("mirror.camera", "Front".into()));
        let mirror = Request::Show(View::Page(Page::Mirror));
        app.message(&mut host, Message::Asked(mirror));
        rest(&mut app, &mut host);
        (app, host, folder)
    }

    /// Lets everything that moves come to an end.
    fn rest(app: &mut App, host: &mut Recorder) {
        for _ in 0..100 {
            host.time += 0.02;
            app.wake(host);
        }
    }

    #[test]
    fn a_screen_reader_is_told_what_is_new() {
        let (mut app, mut host, folder) = start("reader");
        rest(&mut app, &mut host);
        app.message(&mut host, Message::Asked(Request::Open));
        rest(&mut app, &mut host);
        assert_eq!(host.told.0, 0, "nobody listens");
        host.listens = true;
        app.message(&mut host, Message::Listening);
        assert_eq!(host.told.0, 1, "it waits for that");
        assert!(host.told.1.contains("Tab \"Settings\""), "{}", host.told.1);
        rest(&mut app, &mut host);
        let before = host.told.0;
        rest(&mut app, &mut host);
        // Every wake-up could have something new, but it is told now and then.
        assert!(host.told.0 - before <= 21, "{} times", host.told.0 - before);
        app.message(&mut host, Message::Asked(Request::Toggle));
        settle(&mut app, &mut host);
        while let Some(at) = app.read_at.filter(|_| app.shell.has_untold()) {
            assert!(host.wake.is_some_and(|wake| wake <= at), "it comes to that");
            host.time = at;
            app.wake(&mut host);
        }
        assert!(
            host.told.1.starts_with("Button \"Oriel\""),
            "{}",
            host.told.1
        );
        host.listens = false;
        let before = host.told.0;
        app.message(&mut host, Message::Asked(Request::Open));
        rest(&mut app, &mut host);
        assert_eq!(host.told.0, before);
        assert_eq!(app.read_at, None);
        fs::remove_dir_all(folder).ok();
    }

    /// What the camera was asked last.
    fn last_of_camera(host: &Recorder) -> &str {
        let mut asked = host.asked.iter().rev();
        let last = asked.find(|asked| asked.starts_with("camera"));
        last.map_or("nothing", String::as_str)
    }

    fn a_sight() -> Message {
        let picture = Picture::new(Pixmap::new(8, 8));
        Message::Camera(Sight::Picture(picture.into()))
    }

    #[test]
    fn the_camera_is_only_on_while_somebody_looks() {
        let (mut app, mut host, folder) = before_the_mirror("mirror", false);
        assert_eq!(last_of_camera(&host), "nothing");
        app.message(&mut host, a_sight());
        assert_eq!(app.state.camera, Camera::Off, "nobody asked for it");

        app.perform(&mut host, Action::Camera(true));
        app.wake(&mut host);
        assert_eq!(last_of_camera(&host), "camera Front on");
        let sight = Sight::On {
            names: vec!["Front".into(), "Back".into()],
            used: "Front".into(),
        };
        app.message(&mut host, Message::Camera(sight));
        assert_eq!(app.state.camera, Camera::Starting);
        assert_eq!((app.state.cameras.len(), &*app.state.used), (2, "Front"));
        app.message(&mut host, a_sight());
        assert!(matches!(app.state.camera, Camera::On(_)));
        app.perform(&mut host, Action::Set("mirror.camera", "Back".into()));
        app.wake(&mut host);
        assert_eq!(last_of_camera(&host), "camera Back on");

        app.shell.close(&app.state, host.time);
        app.wake(&mut host);
        assert_eq!(last_of_camera(&host), "camera off");
        assert_eq!(app.state.camera, Camera::Off);
        app.message(&mut host, a_sight());
        assert_eq!(app.state.camera, Camera::Off, "it comes too late");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_mirror_can_turn_the_camera_on_by_itself() {
        let (mut app, mut host, folder) = before_the_mirror("mirror-starts", true);
        assert_eq!(last_of_camera(&host), "camera Front on");
        app.perform(&mut host, Action::Camera(false));
        app.wake(&mut host);
        assert_eq!(last_of_camera(&host), "camera off");
        app.wake(&mut host);
        assert_eq!(app.state.camera, Camera::Off, "until it is opened again");
        app.message(&mut host, Message::System(SystemEvent::Resting));
        app.message(&mut host, Message::System(SystemEvent::Active));
        assert_eq!(last_of_camera(&host), "camera Front on");
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(last_of_camera(&host), "camera off");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_camera_that_shows_nothing_is_given_up() {
        let (mut app, mut host, folder) = before_the_mirror("mirror-broken", true);
        app.message(&mut host, Message::Camera(Sight::Asked));
        host.time += 60.0;
        app.wake(&mut host);
        assert_eq!(app.state.camera, Camera::Asking, "people take their time");
        let (names, used) = (vec!["Front".into()], "Front".into());
        app.message(&mut host, Message::Camera(Sight::On { names, used }));
        assert_eq!(app.state.camera, Camera::Starting);
        host.time += CAMERA_WARM_UP - 1.0;
        app.message(&mut host, a_sight());
        host.time += CAMERA_PATIENCE - 1.0;
        app.message(&mut host, a_sight());
        assert!(matches!(app.state.camera, Camera::On(_)));
        let due = app.next_wake(host.time).unwrap();
        assert!(due <= host.time + CAMERA_PATIENCE);
        host.time += CAMERA_PATIENCE + 1.0;
        app.wake(&mut host);
        assert_eq!(app.state.camera, Camera::Broken);
        assert_eq!(last_of_camera(&host), "camera off");

        app.perform(&mut host, Action::Camera(true));
        app.wake(&mut host);
        app.message(&mut host, Message::Camera(Sight::Denied));
        assert_eq!(app.state.camera, Camera::Denied);
        assert_eq!(last_of_camera(&host), "camera off");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_next_picture_of_the_camera_is_all_that_is_painted() {
        let (mut app, mut host, folder) = before_the_mirror("mirror-film", true);
        app.message(&mut host, a_sight());
        rest(&mut app, &mut host);
        app.message(&mut host, a_sight());
        let (width, height) = app.shell.glass();
        assert!(host.changed > width * height / 2);
        assert!(host.changed <= (width + 12) * (height + 12));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn calendars_come_and_go_with_their_links() {
        let (mut app, mut host, folder) = start("links");
        let link = "https://example.org/a.ics";
        let set = |app: &mut App, host: &mut Recorder, links: &[&str]| {
            app.perform(host, Action::Set("calendar.links", links.into()));
            app.wake(host);
        };
        assert_eq!(app.next_wake(0.0), None);
        set(&mut app, &mut host, &[link]);
        let wakes = app.feeds.due().unwrap() - app.state.unix;
        assert!((1..5000).contains(&wakes), "somebody may still be typing");
        let feed = |app: &mut App, host: &mut Recorder| {
            let (link, events) = (link.into(), Ok(Vec::new()));
            let kept = None;
            app.message(host, Message::Feed { link, events, kept });
        };
        feed(&mut app, &mut host);
        assert!(app.state.agenda.is_known());
        set(&mut app, &mut host, &[]);
        assert!(!app.state.agenda.is_known());
        assert_eq!(app.feeds.due(), None);
        feed(&mut app, &mut host);
        assert!(!app.state.agenda.is_known(), "it comes too late");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn newer_versions_are_only_looked_for_when_somebody_wants_that() {
        let (mut app, mut host, folder) = start("versions");
        let answer = || Message::Newest(Ok("999.0.0".into()));
        app.wake(&mut host);
        assert_eq!(app.updates.due(), None);
        app.message(&mut host, answer());
        let newer = |app: &App| app.state.versions.newer.clone();
        assert_eq!(newer(&app), None, "nobody asked");

        let set = |app: &mut App, host: &mut Recorder, on: bool| {
            app.perform(host, Action::Set("general.look_for_updates", on.into()));
            // Then it is also written.
            host.time += 5.0;
            app.wake(host);
        };
        set(&mut app, &mut host, true);
        assert!(app.updates.due().is_some());
        assert!(app.next_wake(host.time).unwrap() < host.time + 5.0);
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(app.next_wake(host.time), None, "not in its sleep");
        // From here on, it waits for an answer, so nothing connects to anybody.
        app.updates.begin();
        app.message(&mut host, Message::System(SystemEvent::Active));
        assert_eq!(app.next_wake(host.time), None);
        app.message(&mut host, answer());
        assert_eq!(newer(&app).as_deref(), Some("999.0.0"));
        let tomorrow = app.next_wake(host.time).unwrap() - host.time;
        assert!((80_000.0..90_000.0).contains(&tomorrow), "{tomorrow}");
        app.stop(&mut host);

        let mut again = App::new(Folders::under(&folder));
        again.disk.finish();
        again.start(&mut host);
        assert_eq!(newer(&again).as_deref(), Some("999.0.0"), "it is known");
        assert!(again.updates.due().unwrap() > again.state.unix + 80_000_000);
        set(&mut again, &mut host, false);
        assert_eq!((newer(&again), again.updates.due()), (None, None));
        assert!(!folder.join("cache/newest").exists());

        // What somebody found by a click stays when it is looked for every day.
        again.updates.begin();
        again.message(&mut host, answer());
        set(&mut again, &mut host, true);
        assert_eq!(newer(&again).as_deref(), Some("999.0.0"));
        assert!(again.updates.due().unwrap() > again.state.unix + 80_000_000);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn what_begins_soon_is_said_once() {
        let (mut app, mut host, folder) = start("reminders");
        app.state.settings.calendar.sound = true;
        let time = app.state.time;
        let event = |title: &str, minutes: i64| Happening {
            title: title.into(),
            start: time + SignedDuration::from_mins(minutes),
            end: time + SignedDuration::from_mins(minutes + 30),
            all_day: false,
            place: String::new(),
            link: String::new(),
            color: None,
        };
        let events = vec![event("Over", -5), event("Soon", 3), event("Later", 60)];
        app.watching.calendar = Some(calendar::known_range(time.date()));
        app.state.settings.calendar.system = true;
        app.message(&mut host, Message::Calendar(events));
        let rings = |host: &Recorder| host.asked.iter().filter(|asked| *asked == "ring").count();
        assert_eq!(rings(&host), 0);
        assert_eq!(
            app.next_wake(7.0),
            Some(7.0),
            "there are only 3 minutes left"
        );
        for _ in 0..3 {
            app.wake(&mut host);
            assert_eq!(rings(&host), 1);
        }
        let next = app.next_wake(0.0).unwrap();
        assert!(next < 60.0, "the notice goes again");
        let due = time + SignedDuration::from_mins(55);
        assert_eq!(app.reminder(), Some(due));
        // Nobody is there to hear it.
        app.message(&mut host, Message::System(SystemEvent::Resting));
        assert_eq!(app.reminder(), None);
        app.message(&mut host, Message::System(SystemEvent::Active));
        app.perform(&mut host, Action::Set("calendar.remind", 0.into()));
        assert_eq!(app.reminder(), None);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn what_a_click_changed_is_painted_wherever_it_is() {
        let (mut app, mut host, folder) = start("painted");
        shelve(&mut app, &mut host, &["/one", "/two"]);
        let view = View::Page(Page::Shelf);
        app.message(&mut host, Message::Asked(Request::Show(view)));
        host.time = 5.0;
        app.wake(&mut host);
        app.wake(&mut host);
        // The button that takes everything off the shelf is at its right end.
        let body = app.shell.body(host.time);
        let broom = Point::new(body.right() - 35.0, body.bottom() - 80.0);
        app.event(&mut host, Event::Moved(broom));
        app.event(
            &mut host,
            Event::Pressed {
                button: Button::Primary,
                clicks: 1,
                held: Modifiers::default(),
            },
        );
        app.event(&mut host, Event::Released(Button::Primary));
        assert!(app.state.shelf.is_empty());
        let scale = app.state.screen.scale;
        assert!(host.changed as f32 >= body.w * body.h * scale * scale);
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
            .open(&app.state, Some(View::Page(Page::Stats)), now);
        app.wake(&mut host);
        assert!(asks(&host, "stats every 2s"), "{:?}", host.asked);
        host.asked.clear();
        app.shell.close(&app.state, now);
        app.wake(&mut host);
        assert!(asks(&host, "stats off"), "{:?}", host.asked);
        // The battery is read anyway.
        host.asked.clear();
        let glances = Action::Set("panel.closed_right", serde_json::json!(["power"]));
        app.perform(&mut host, glances);
        app.shell.handle(&app.state, None, host.now());
        app.wake(&mut host);
        let measures = |asked: &String| asked.starts_with("stats");
        assert!(!host.asked.iter().any(measures), "{:?}", host.asked);
        // On the closed shape, it takes its time.
        let glances = Action::Set("panel.closed_right", serde_json::json!(["time", "cpu"]));
        app.perform(&mut host, glances);
        app.shell.handle(&app.state, None, host.now());
        app.wake(&mut host);
        assert!(asks(&host, "stats every 5s"), "{:?}", host.asked);
        // What there is no room for is not measured either.
        host.asked.clear();
        app.state.settings.panel.idle_width = 40.0;
        let width = std::mem::replace(&mut app.state.screen.size.w, 120.0);
        app.shell.handle(&app.state, None, host.now());
        app.wake(&mut host);
        assert!(asks(&host, "stats off"), "{:?}", host.asked);
        app.state.screen.size.w = width;
        app.shell.handle(&app.state, None, host.now());
        app.wake(&mut host);
        host.asked.clear();
        app.message(&mut host, Message::Asked(Request::Hide));
        assert!(asks(&host, "stats off"), "nobody sees it");
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn the_clipboard_history_is_written_when_the_program_stops() {
        let (mut app, mut host, folder) = start("stops");
        app.state.clips.push(ClipContent::plain("kept"), None, 1);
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
    fn what_was_deleted_can_come_back_until_it_is_gone_for_good() {
        let (mut app, mut host, folder) = start("regrets");
        let clip = Clip::Text(Text {
            plain: "hello".into(),
            styled: vec![("html".into(), b"<b>hello</b>".to_vec())],
        });
        let copied = Message::Clipboard {
            clip,
            app: None,
            concealed: false,
        };
        app.message(&mut host, copied);
        let styles = |app: &App| {
            let entry = app.state.clips.iter().next();
            let file = entry.and_then(|entry| entry.content.stored().next().map(PathBuf::from));
            file.expect("it has formatting")
        };
        let file = styles(&app);
        app.perform(&mut host, Action::ForgetClip(1));
        assert!(app.state.clips.is_empty() && file.exists());
        host.time += REGRETS - 0.1;
        app.wake(&mut host);
        app.perform(&mut host, Action::RestoreClips);
        assert_eq!(styles(&app), file);
        app.perform(&mut host, Action::ClearClips);
        let due = app.next_wake(host.time).expect("it is not over");
        assert!(due <= host.time + REGRETS);
        host.time += REGRETS;
        app.wake(&mut host);
        assert!(app.state.forgotten.is_empty() && !file.exists());
        app.perform(&mut host, Action::RestoreClips);
        assert!(app.state.clips.is_empty());
        fs::remove_dir_all(&folder).ok();
    }

    /// All that the files of the clipboard say.
    fn on_disk(folder: &Path) -> String {
        let files = fs::read_dir(folder.join("data/clipboard")).into_iter();
        let texts = files.flatten().flatten().map(|file| {
            let text = fs::read(file.path()).unwrap_or_default();
            String::from_utf8_lossy(&text).into_owned()
        });
        texts.collect()
    }

    /// A program that has kept a text with its formatting. From now on, its disk only goes on
    /// once somebody says so.
    fn slow(name: &str, text: &str, concealed: bool) -> (App, Recorder, PathBuf, Sender<()>) {
        let (_, mut host, folder) = start(name);
        let mut app = App::new(Folders::under(&folder));
        app.start(&mut host);
        app.state.settings.clipboard.skip_secrets = false;
        let clip = Clip::Text(Text {
            plain: text.into(),
            styled: vec![("html".into(), format!("<b>{text}</b>").into_bytes())],
        });
        let copied = Message::Clipboard {
            clip,
            app: None,
            concealed,
        };
        app.message(&mut host, copied);
        app.save_if_due(&host, f64::INFINITY);
        let go = app.store.hold();
        assert!(on_disk(&folder).matches(text).count() > 1, "text and style");
        (app, host, folder, go)
    }

    /// Quits while the disk takes its time.
    fn stop_slowly(app: &mut App, host: &mut Recorder, go: Sender<()>) {
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            go.send(()).ok();
        });
        app.stop(host);
        slow.join().unwrap();
    }

    #[test]
    fn quitting_waits_until_deleted_copies_are_gone_from_the_disk() {
        let (mut app, mut host, folder, go) = slow("gone-in-time", "some words", false);
        app.perform(&mut host, Action::ForgetClip(1));
        host.time += REGRETS;
        app.wake(&mut host);
        assert!(app.state.forgotten.is_empty(), "nobody wanted it back");
        assert!(on_disk(&folder).contains("some words"), "the disk is busy");
        stop_slowly(&mut app, &mut host, go);
        assert!(!on_disk(&folder).contains("some words"));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_secret_that_is_deleted_is_gone_at_once_and_for_good() {
        let (mut app, mut host, folder, go) = slow("secret", "a password", true);
        app.perform(&mut host, Action::ForgetClip(1));
        app.perform(&mut host, Action::RestoreClips);
        assert!(app.state.clips.is_empty() && app.state.forgotten.is_empty());
        // No time passes, and it does not take the end of the program either.
        app.wake(&mut host);
        go.send(()).unwrap();
        let go = app.store.hold();
        assert!(!on_disk(&folder).contains("a password"));
        go.send(()).unwrap();
        app.stop(&mut host);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn what_can_still_be_brought_back_is_gone_once_it_has_quit() {
        let (mut app, mut host, folder, go) = slow("no-regrets", "some words", false);
        app.perform(&mut host, Action::ForgetClip(1));
        app.wake(&mut host);
        assert_eq!(app.state.forgotten.len(), 1, "there is a way back");
        assert!(on_disk(&folder).contains("some words"));
        stop_slowly(&mut app, &mut host, go);
        assert!(!on_disk(&folder).contains("some words"));
        let mut again = App::new(Folders::under(&folder));
        again.start(&mut host);
        assert!(again.state.clips.is_empty() && again.state.forgotten.is_empty());
        again.stop(&mut host);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn nothing_that_was_deleted_stays_on_the_disk() {
        let (mut app, mut host, folder) = start("gone");
        let on_disk = || on_disk(&folder);
        app.state.settings.clipboard.skip_secrets = false;
        copy(&mut app, &mut host, "a password", "Keys", true);
        copy(&mut app, &mut host, "some words", "Notes", false);
        app.save_if_due(&host, f64::INFINITY);
        assert!(on_disk().contains("a password") && on_disk().contains("some words"));
        app.perform(&mut host, Action::ForgetClip(1));
        assert!(app.state.forgotten.is_empty(), "nobody keeps a secret");
        app.wake(&mut host);
        assert!(!on_disk().contains("a password"));
        app.perform(&mut host, Action::ForgetClip(2));
        app.stop(&mut host);
        assert!(!on_disk().contains("some words"));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_slow_disk_loses_nothing_that_was_copied() {
        let (_, mut host, folder) = start("slow-copies");
        let mut app = App::new(Folders::under(&folder));
        app.start(&mut host);
        let go = app.store.hold();
        let picture = Clip::Image {
            png: Pixmap::new(3, 3).to_png(),
            width: 3,
            height: 3,
        };
        copy(&mut app, &mut host, "first", "Mail", false);
        app.save_if_due(&host, f64::INFINITY);
        copy(&mut app, &mut host, "second", "Mail", false);
        app.save_if_due(&host, f64::INFINITY);
        // Another folder for the history begins where this one ends.
        app.perform(&mut host, Action::Set("clipboard.keep", "forever".into()));
        let sent = copy_all(&mut app, &mut host, vec![picture]);
        assert!(!folder.join("data/clipboard/forever.json").exists());
        go.send(()).unwrap();
        keep_next(&mut app, &mut host, &sent);
        let go = app.store.hold();
        copy(&mut app, &mut host, "last", "Mail", false);
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            go.send(()).ok();
        });
        app.stop(&mut host);
        slow.join().unwrap();

        let mut again = App::new(Folders::under(&folder));
        again.start(&mut host);
        let kept: Vec<_> = again.state.clips.iter().collect();
        assert_eq!(kept.len(), 4);
        assert_eq!(kept[0].content.preview(9), "last");
        for file in kept[1].content.stored() {
            assert!(Path::new(file).exists(), "{file}");
        }
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn small_pictures_come_into_sight_once_they_are_read() {
        let (mut app, mut host, folder) = start("small-pictures");
        let picture = Clip::Image {
            png: Pixmap::new(300, 300).to_png(),
            width: 300,
            height: 300,
        };
        let sent = copy_all(&mut app, &mut host, vec![picture]);
        keep_next(&mut app, &mut host, &sent);
        let page = View::Page(Page::Clipboard);
        app.shell.open(&app.state, Some(page), host.time);
        let rest = |app: &mut App, host: &mut Recorder| {
            for _ in 0..3 {
                host.time += 1.0;
                app.wake(host);
            }
        };
        rest(&mut app, &mut host);
        let read = next(&sent, |sent| matches!(sent, Message::Thumbs(_)));
        assert!(matches!(&read, Message::Thumbs(all)
            if matches!(&all[..], [(_, Some(small))] if small.pixels().width() == 96)));
        let before = host.frames;
        app.message(&mut host, read);
        assert!(host.frames > before);
        rest(&mut app, &mut host);
        let more = sent
            .try_iter()
            .any(|sent| matches!(sent, Message::Thumbs(_)));
        assert!(!more, "once is enough");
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
            .open(&app.state, Some(View::Page(Page::Clipboard)), now);
        assert!(app.shell.is_open());
        app.perform(&mut host, Action::UseClip(id));
        assert_eq!(host.clipboard, Some(Clip::Text("hello".into())));
        assert!(!app.shell.is_open());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn what_was_chosen_last_goes_on_the_clipboard() {
        let (mut app, mut host, folder) = start("chosen-last");
        copy(&mut app, &mut host, "plain", "Mail", false);
        let picture = Clip::Image {
            png: Pixmap::new(3, 3).to_png(),
            width: 3,
            height: 3,
        };
        let sent = copy_all(&mut app, &mut host, vec![picture.clone()]);
        keep_next(&mut app, &mut host, &sent);
        let ids: Vec<u64> = app.state.clips.iter().map(|entry| entry.id).collect();
        let open = |app: &mut App, host: &Recorder| {
            let page = Some(View::Page(Page::Clipboard));
            app.shell.open(&app.state, page, host.time);
        };
        open(&mut app, &host);
        app.perform(&mut host, Action::UseClip(ids[0]));
        assert!(host.clipboard.is_none() && app.shell.is_open());
        // Somebody does not want to wait for the picture.
        app.perform(&mut host, Action::UseClip(ids[1]));
        assert!(!app.shell.is_open());
        take_next(&mut app, &mut host, &sent);
        assert_eq!(host.clipboard, Some(Clip::Text("plain".into())));

        open(&mut app, &host);
        app.perform(&mut host, Action::UseClip(ids[0]));
        take_next(&mut app, &mut host, &sent);
        assert_eq!(host.clipboard, Some(picture));
        assert!(!app.shell.is_open());
        // Without the file, everything stays as it is.
        fs::remove_dir_all(folder.join("data")).unwrap();
        open(&mut app, &host);
        app.perform(&mut host, Action::UseClip(ids[0]));
        host.clipboard = None;
        take_next(&mut app, &mut host, &sent);
        assert!(host.clipboard.is_none() && app.shell.is_open());
        fs::remove_dir_all(&folder).ok();
    }

    /// Has something copied, one after the other, and returns what other threads send.
    fn copy_all(app: &mut App, host: &mut Recorder, clips: Vec<Clip>) -> Receiver<Message> {
        let (post, sent) = channel();
        host.post = Some(post);
        for clip in clips {
            let copied = Message::Clipboard {
                clip,
                app: None,
                concealed: false,
            };
            app.message(host, copied);
        }
        sent
    }

    /// The next message of a kind.
    fn next(sent: &Receiver<Message>, is_it: impl FnMut(&Message) -> bool) -> Message {
        let next = || sent.recv_timeout(Duration::from_secs(20)).unwrap();
        std::iter::repeat_with(next).find(is_it).unwrap()
    }

    /// Hands on the next message about a picture that was written to files.
    fn keep_next(app: &mut App, host: &mut Recorder, sent: &Receiver<Message>) {
        app.message(
            host,
            next(sent, |sent| matches!(sent, Message::Kept { .. })),
        );
    }

    /// Hands on the next message about an entry that was read.
    fn take_next(app: &mut App, host: &mut Recorder, sent: &Receiver<Message>) {
        app.message(
            host,
            next(sent, |sent| matches!(sent, Message::TakenOut { .. })),
        );
    }

    #[test]
    fn copies_stay_in_order_while_pictures_are_written() {
        let (mut app, mut host, folder) = start("copied-pictures");
        let picture = |side: usize| Clip::Image {
            png: Pixmap::new(side, side).to_png(),
            width: side as u32,
            height: side as u32,
        };
        let (first, last) = (Clip::Text("first".into()), Clip::Text("last".into()));
        let between = Clip::Text("between".into());
        let clips = vec![first, picture(2), between, picture(3), last];
        let sent = copy_all(&mut app, &mut host, clips);
        assert_eq!(app.state.clips.len(), 1, "the rest waits for the picture");
        keep_next(&mut app, &mut host, &sent);
        assert_eq!(app.state.clips.len(), 3, "until the next one");
        keep_next(&mut app, &mut host, &sent);
        let all: Vec<_> = app.state.clips.iter().map(|entry| &entry.content).collect();
        let texts = all.iter().filter_map(|content| match content {
            ClipContent::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(texts.collect::<Vec<_>>(), ["last", "between", "first"]);
        let ClipContent::Image {
            width, thumbnail, ..
        } = all[1]
        else {
            panic!("the last picture was copied before the last text");
        };
        assert_eq!(*width, 3);
        assert!(Path::new(thumbnail).exists());
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_picture_that_makes_no_sense_holds_nothing_up() {
        let (mut app, mut host, folder) = start("copied-nonsense");
        let nonsense = Clip::Image {
            png: b"nothing".to_vec(),
            width: 1,
            height: 1,
        };
        let clips = vec![nonsense, Clip::Text("fine".into())];
        let sent = copy_all(&mut app, &mut host, clips);
        assert_eq!(app.state.clips.len(), 0);
        keep_next(&mut app, &mut host, &sent);
        assert_eq!(app.state.clips.len(), 1, "only the text is kept");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_preview_is_read_while_it_can_be_seen() {
        let (mut app, mut host, folder) = start("previews");
        let picture = Clip::Image {
            png: Pixmap::new(2000, 1000).to_png(),
            width: 2000,
            height: 1000,
        };
        let sent = copy_all(&mut app, &mut host, vec![picture]);
        keep_next(&mut app, &mut host, &sent);
        fs::write(folder.join("data/a.txt"), "12345").unwrap();
        let paths = ["data/a.txt", "data", "gone"].map(|name| folder.join(name));
        let paths = paths.map(|path| path.to_string_lossy().into_owned());
        let sent = copy_all(&mut app, &mut host, vec![Clip::Files(paths.to_vec())]);
        let page = View::Page(Page::Clipboard);
        app.shell.open(&app.state, Some(page), host.time);
        app.shell.listen(&app.state, host.time);
        let after = |app: &mut App, host: &mut Recorder, event: Event| {
            app.event(host, event);
            for _ in 0..4 {
                host.time += 1.0;
                app.wake(host);
            }
        };
        let read = |app: &mut App, host: &mut Recorder| {
            let entry = app.state.peek.as_ref().expect("it is on its way").entry;
            let mut next = || sent.recv_timeout(Duration::from_secs(20)).unwrap();
            let read = std::iter::repeat_with(&mut next)
                .find(|sent| matches!(sent, Message::Peeked(peek) if peek.entry == entry));
            app.message(host, read.unwrap());
            app.state.peek.clone().expect("it can still be seen")
        };
        let down = Event::Key {
            key: Key::Down,
            held: Modifiers::default(),
        };
        after(&mut app, &mut host, Event::Typed(" ".into()));
        let files = read(&mut app, &mut host);
        assert_eq!(files.sizes, [Some(5), None, None]);
        after(&mut app, &mut host, down);
        let large = read(&mut app, &mut host).picture.unwrap();
        let (width, height) = (large.pixels().width(), large.pixels().height());
        assert!(
            width == 2 * height && (200..2000).contains(&width),
            "{width}"
        );
        // What comes too late is for nobody.
        app.message(&mut host, Message::Peeked(files.clone()));
        assert_ne!(app.state.peek.as_ref().unwrap().entry, files.entry);
        after(&mut app, &mut host, Event::Typed(" ".into()));
        assert!(app.state.peek.is_none(), "nothing of it stays");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn text_keeps_its_formatting_unless_nobody_wants_it() {
        let (mut app, mut host, folder) = start("styled");
        let text = Text {
            plain: "hello".into(),
            styled: vec![("text/html".into(), b"<b>hello</b> \xE9\0".to_vec())],
        };
        let message = |text: &Text| Message::Clipboard {
            clip: Clip::Text(text.clone()),
            app: None,
            concealed: false,
        };
        app.message(&mut host, message(&text));
        let id = app.state.clips.iter().next().unwrap().id;
        app.perform(&mut host, Action::UseClip(id));
        deliver(&mut app, &mut host);
        assert_eq!(host.clipboard, Some(Clip::Text(text.clone())));
        app.perform(&mut host, Action::UsePlainClip(id));
        assert_eq!(host.clipboard, Some(Clip::Text("hello".into())));
        app.state.settings.clipboard.plain_text = true;
        host.clipboard = None;
        app.perform(&mut host, Action::UseClip(id));
        assert_eq!(host.clipboard, Some(Clip::Text("hello".into())));
        // It goes with the entry, or when the same text comes without it.
        let files = || fs::read_dir(folder.join("data/clipboard")).unwrap();
        let styles =
            || files().any(|file| file.unwrap().path().extension() == Some("styles".as_ref()));
        assert!(styles());
        app.message(&mut host, message(&"hello".into()));
        assert!(!styles());
        app.message(&mut host, message(&text));
        assert!(styles());
        app.perform(&mut host, Action::ForgetClip(id));
        host.time += REGRETS;
        app.wake(&mut host);
        assert!(!styles());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn files_have_a_picture_while_they_are_on_the_shelf() {
        let (mut app, mut host, folder) = start("pictures");
        shelve(&mut app, &mut host, &["/a.png"]);
        shelve(&mut app, &mut host, &["/a.png"]);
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
    fn files_stay_on_the_shelf_between_starts() {
        let (mut app, mut host, folder) = start("stays");
        let name = |name: &str| folder.join(name).to_string_lossy().into_owned();
        let (here, gone) = (name("here.txt"), name("gone.txt"));
        for path in [&here, &gone] {
            files::write(Path::new(path), "text").unwrap();
        }
        shelve(&mut app, &mut host, &[&here, &gone]);
        app.stop(&mut host);
        fs::remove_file(&gone).unwrap();
        let again = |folder: &Path| {
            let (mut app, mut host) = (App::new(Folders::under(folder)), Recorder::default());
            app.start(&mut host);
            (app, host)
        };
        let (mut app, mut host) = again(&folder);
        assert_eq!(app.state.shelf.paths(), [here]);
        app.perform(&mut host, Action::Set("shelf.keep", false.into()));
        app.stop(&mut host);
        assert!(again(&folder).0.state.shelf.is_empty());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn files_that_nobody_can_look_at_hold_nothing_up() {
        let (_, mut host, folder) = start("far-away");
        let mut app = App::new(Folders::under(&folder));
        app.start(&mut host);
        let (post, sent) = channel();
        host.post = Some(post);
        let far = app.elsewhere.hold(false);
        let (here, path) = (folder.join("here"), folder.to_string_lossy());
        fs::write(&here, "text").unwrap();
        let paths = vec![here.to_string_lossy().into_owned(), path.into_owned()];
        app.perform(&mut host, Action::Shelve(paths.clone()));
        assert!(app.state.shelf.is_empty(), "it went on");
        far.send(()).unwrap();
        app.message(
            &mut host,
            sent.recv_timeout(Duration::from_secs(20)).unwrap(),
        );
        let items = app.state.shelf.items();
        assert_eq!(app.state.shelf.paths(), paths);
        assert!(items[0].size == 4 && !items[0].is_dir && items[1].is_dir);
        app.stop(&mut host);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn the_limit_of_the_shelf_counts_at_once() {
        let (mut app, mut host, folder) = start("shelf-limit");
        shelve(&mut app, &mut host, &["/a", "/b", "/c"]);
        app.perform(&mut host, Action::Set("shelf.limit", 2.into()));
        app.wake(&mut host);
        assert_eq!(app.state.shelf.paths(), ["/b", "/c"]);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_limit_takes_nothing_away_while_somebody_still_chooses_it() {
        let (mut app, mut host, folder) = start("limits");
        for text in ["one", "two", "three"] {
            copy(&mut app, &mut host, text, "Mail", false);
        }
        shelve(&mut app, &mut host, &["/a", "/b", "/c"]);
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        let left = |app: &App| (app.state.clips.len(), app.state.shelf.len());
        for limit in [1, 2] {
            for key in ["clipboard.limit", "shelf.limit"] {
                app.perform(&mut host, Action::Set(key, limit.into()));
            }
            app.wake(&mut host);
            assert_eq!(left(&app), (3, 3), "the slider passed {limit}");
        }
        let page = View::Page(Page::Clipboard);
        app.message(&mut host, Message::Asked(Request::Show(page)));
        assert_eq!(left(&app), (2, 2));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn what_makes_room_in_the_history_leaves_no_files() {
        let (mut app, mut host, folder) = start("room");
        app.perform(&mut host, Action::Set("clipboard.limit", 1.into()));
        for word in ["one", "two"] {
            let clip = Clip::Text(Text {
                plain: word.into(),
                styled: vec![("html".into(), format!("<b>{word}</b>").into_bytes())],
            });
            let copied = Message::Clipboard {
                clip,
                app: None,
                concealed: false,
            };
            app.message(&mut host, copied);
        }
        let said = on_disk(&folder);
        assert!(!said.contains("<b>one</b>") && said.contains("<b>two</b>"));
        app.stop(&mut host);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn files_leave_the_shelf_after_use_if_that_is_wanted() {
        let (mut app, mut host, folder) = start("taken");
        shelve(&mut app, &mut host, &["/a", "/b", "/c"]);
        let taken = || Message::Taken(vec!["/a".into(), "/c".into()]);
        app.message(&mut host, taken());
        assert_eq!(app.state.shelf.len(), 3);
        app.state.settings.shelf.clear_after_use = true;
        app.message(&mut host, taken());
        assert_eq!(app.state.shelf.paths(), ["/b"]);
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn there_is_no_icon_unless_somebody_wants_one() {
        let (mut app, mut host, folder) = start("icon");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        assert!(!asks(&host, "tray true"));
        for on in [true, false] {
            host.asked.clear();
            app.perform(&mut host, Action::Set("general.tray_icon", on.into()));
            assert!(asks(&host, &format!("tray {on}")));
        }
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_request_from_outside_opens_the_panel() {
        let (mut app, mut host, folder) = start("asked");
        let asks = |host: &Recorder, what: &str| host.asked.iter().any(|asked| asked == what);
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(app.shell.is_open());
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        assert_eq!(app.shell.view(), View::Settings);
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(!app.shell.is_open());
        app.perform(&mut host, Action::Hide);
        assert!(app.hidden, "the launcher can do that");
        for _ in 0..2 {
            app.message(&mut host, Message::Asked(Request::Open));
            assert!(app.shell.is_open() && !app.hidden, "however it was");
        }
        app.message(&mut host, Message::Asked(Request::Quit));
        assert!(asks(&host, "quit"));
        host.asked.clear();
        app.perform(&mut host, Action::Quit);
        assert!(asks(&host, "quit"), "the settings can end it, too");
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
        let find = Event::Key {
            key: Key::Character('f'),
            held: Modifiers {
                command: true,
                control: true,
                ..Modifiers::default()
            },
        };
        app.event(&mut host, find);
        app.event(&mut host, Event::Typed("open or close the panel".into()));
        // The only row that was found is somewhere near the top.
        let body = app.shell.body(host.time);
        for y in (40..160).step_by(10) {
            if app.shell.keyboard() == Keyboard::Recording {
                break;
            }
            let (button, held) = (Button::Primary, Modifiers::default());
            let at = Point::new(body.right() - 60.0, body.y + y as f32);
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
        assert_eq!(app.state.taken_keys, [app.state.settings.shortcuts.hide]);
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
            .open(&app.state, Some(View::Page(Page::Stats)), now);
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

    /// Paints 60 times in a second for some time. Returns after how much of it the panel
    /// was hidden, if it was.
    fn go_on(app: &mut App, host: &mut Recorder, seconds: f64) -> Option<f64> {
        let mut hidden = None;
        for step in 0..=(seconds * 60.0) as u32 {
            if app.shell.is_hidden() {
                hidden.get_or_insert(f64::from(step) / 60.0);
            }
            host.time += 1.0 / 60.0;
            app.wake(host);
        }
        hidden
    }

    #[test]
    fn full_screen_hides_the_panel_until_it_is_asked_for() {
        let (mut app, mut host, folder) = start("fullscreen");
        app.message(&mut host, Message::System(SystemEvent::FullScreen(true)));
        assert!(app.shell.is_hidden());
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert!(app.shell.is_open() && !app.shell.is_hidden());
        app.message(&mut host, Message::Asked(Request::Toggle));
        go_on(&mut app, &mut host, 1.5);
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
    fn in_full_screen_the_panel_closes_as_it_does_elsewhere() {
        for motion in [Motion::Smooth, Motion::Off] {
            let (mut app, mut host, folder) = start("closes-in-fullscreen");
            app.state.settings.appearance.motion = motion;
            app.message(&mut host, Message::System(SystemEvent::FullScreen(true)));
            app.message(&mut host, Message::Asked(Request::Toggle));
            assert_eq!(go_on(&mut app, &mut host, 1.0), None);
            app.message(&mut host, Message::Asked(Request::Toggle));
            let hidden = go_on(&mut app, &mut host, 1.5).expect("it is closed");
            if motion == Motion::Off {
                assert_eq!(hidden, 0.0);
            } else {
                assert!(hidden > 0.2, "it was seen on its way: {hidden}");
            }
            assert!(host.asked.contains(&"hide".to_owned()));
            // The closed shape alone is no reason to come back.
            app.state.settings.panel.closed_left = vec![Glance::Date];
            app.wake(&mut host);
            assert!(app.shell.is_hidden());
            fs::remove_dir_all(folder).ok();
        }
    }

    #[test]
    fn what_was_only_just_copied_is_looked_for_when_it_opens() {
        let (mut app, mut host, folder) = start("just-copied");
        let looks = |host: &Recorder| {
            let is_it = |asked: &&String| *asked == "check clipboard";
            host.asked.iter().filter(is_it).count()
        };
        assert_eq!(looks(&host), 0);
        app.message(&mut host, Message::Asked(Request::Toggle));
        assert_eq!(looks(&host), 1);
        app.wake(&mut host);
        assert_eq!(looks(&host), 1, "once is enough");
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
    fn a_page_is_looked_after_on_every_visit() {
        for motion in [Motion::Smooth, Motion::Off] {
            let (mut app, mut host, folder) = start("visits");
            app.state.settings.appearance.motion = motion;
            for _ in 0..2 {
                host.asked.clear();
                let view = View::Page(Page::Calendar);
                app.message(&mut host, Message::Asked(Request::Show(view)));
                assert!(host.asked.contains(&"check calendar".to_owned()));
                app.event(&mut host, Event::Moved(Point { x: 720.0, y: 60.0 }));
                app.event(&mut host, Event::Left);
                while app.shell.is_open() {
                    let soon = host.time + 0.016;
                    host.time = app.next_wake(host.time).unwrap().max(soon);
                    app.wake(&mut host);
                }
                assert!(host.asked.contains(&"clicks false".to_owned()));
            }
            fs::remove_dir_all(folder).ok();
        }
    }

    #[test]
    fn settings_survive_a_restart() {
        let (mut app, mut host, folder) = start("settings");
        app.perform(&mut host, Action::Set("panel.width", 777.into()));
        app.stop(&mut host);
        let again = App::new(Folders::under(&folder));
        assert_eq!(again.state.settings.panel.width, 777.0);
        // A file that makes no sense gives the defaults.
        fs::write(again.folders.settings_file(), "nonsense").unwrap();
        let again = App::new(Folders::under(&folder));
        assert_eq!(again.state.settings, Settings::default());
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_slow_disk_holds_nothing_up_and_loses_nothing() {
        let (_, mut host, folder) = start("slow-disk");
        let mut app = App::new(Folders::under(&folder));
        app.start(&mut host);
        let go = app.disk.hold(true);
        let path = app.folders.settings_file();
        let set = |app: &mut App, host: &mut Recorder, width: u32| {
            app.perform(host, Action::Set("panel.width", width.into()));
        };
        for width in [500, 600, 700] {
            set(&mut app, &mut host, width);
            host.time += SAVE_DELAY;
            app.wake(&mut host);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}", "it went on");
        // This does not wait long enough to be written, but the end does.
        set(&mut app, &mut host, 640);
        host.asked.clear();
        let slow = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            go.send(()).ok();
        });
        app.stop(&mut host);
        slow.join().unwrap();
        assert_eq!(host.asked, ["hide"], "nobody has to look at it meanwhile");
        let kept = Settings::from_json(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(kept.panel.width, 640.0);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_file_of_an_earlier_version_is_written_anew() {
        let (app, _, folder) = start("earlier");
        let path = app.folders.settings_file();
        let mut settings = Settings::default();
        settings.panel.width = 777.0;
        let kept = |text: &str| {
            fs::write(&path, text).unwrap();
            let mut app = App::new(Folders::under(&folder));
            app.save_if_due(&Recorder::default(), 0.0);
            app.disk.finish();
            assert_eq!(app.state.settings, settings);
            fs::read_to_string(&path).unwrap()
        };
        // It had everything, also what nobody had changed.
        let whole = serde_json::to_string(&settings).unwrap();
        assert_eq!(kept(&whole), settings.to_json());
        // What somebody wrote by hand stays as it is.
        let mine = r#"{ "panel": { "width": 777, "height": 100 } }"#;
        assert_eq!(kept(mine), mine);
        fs::remove_dir_all(folder).ok();
    }

    /// The main display, and a laptop with a notch beside it.
    fn two_displays() -> Vec<Display> {
        let screen = |notch| Screen {
            size: Size {
                w: 1000.0,
                h: 600.0,
            },
            scale: 2.0,
            notch,
        };
        vec![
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
        ]
    }

    /// A panel that goes along with somebody who works on the first of two displays.
    fn start_along(name: &str) -> (App, Recorder, PathBuf) {
        let (mut app, mut host, folder) = start(name);
        host.displays = two_displays();
        (host.front, host.pointer) = (Some(0), Some(0));
        app.displays_changed(&mut host);
        assert_eq!(host.display, 1, "the one with a notch");
        app.perform(&mut host, Action::Set("panel.screen", WORKED_ON.into()));
        rest(&mut app, &mut host);
        assert_eq!(host.display, 0);
        assert!(host.asked.contains(&"follow true".to_owned()));
        (app, host, folder)
    }

    fn go(app: &mut App, host: &mut Recorder, display: usize) {
        host.front = Some(display);
        app.message(host, Message::System(SystemEvent::Went(display)));
    }

    #[test]
    fn the_closed_shape_goes_where_somebody_works() {
        let (mut app, mut host, folder) = start_along("along");
        let frames = host.frames;
        go(&mut app, &mut host, 1);
        let asked = host.asked.last().map(String::as_str);
        assert_eq!((host.display, asked), (1, Some("hide")));
        assert_eq!(host.frames, frames, "something may fill that screen");
        host.time += ARRIVAL;
        app.wake(&mut host);
        assert_eq!(host.frames, frames + 1);
        assert!(
            app.shell.body(host.time).h < 32.0,
            "it comes out of the edge"
        );
        rest(&mut app, &mut host);
        assert_eq!(app.shell.body(host.time).h, 32.0);
        assert_eq!(app.state.screen, host.displays[1].screen);
        // The pointer alone does not take it along.
        host.pointer = Some(1);
        go(&mut app, &mut host, 1);
        host.pointer = Some(0);
        rest(&mut app, &mut host);
        assert_eq!(host.display, 1);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_shortcut_opens_the_panel_where_somebody_works() {
        let (mut app, mut host, folder) = start_along("asked-along");
        let toggle = |app: &mut App, host: &mut Recorder| {
            app.message(host, Message::Asked(Request::Toggle));
            host.display
        };
        assert_eq!(toggle(&mut app, &mut host), 0);
        // While it is open, it stays.
        go(&mut app, &mut host, 1);
        rest(&mut app, &mut host);
        assert!(app.shell.is_open());
        assert_eq!(toggle(&mut app, &mut host), 0, "it closes there first");
        rest(&mut app, &mut host);
        assert_eq!(host.display, 1);
        // Neither the pointer nor a window that was taken along was told of.
        host.pointer = Some(1);
        assert_eq!(toggle(&mut app, &mut host), 1);
        toggle(&mut app, &mut host);
        host.pointer = Some(0);
        assert_eq!(toggle(&mut app, &mut host), 0);
        toggle(&mut app, &mut host);
        assert_eq!(toggle(&mut app, &mut host), 0, "nobody went anywhere");
        toggle(&mut app, &mut host);
        host.front = Some(0);
        assert_eq!(toggle(&mut app, &mut host), 0);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn going_along_does_not_take_the_open_panel_away() {
        let (mut app, mut host, folder) = start_along("open-along");
        app.perform(&mut host, Action::Set("panel.screen", "Built-in".into()));
        app.message(&mut host, Message::Asked(Request::Show(View::Settings)));
        assert_eq!(host.display, 1);
        app.perform(&mut host, Action::Set("panel.screen", WORKED_ON.into()));
        rest(&mut app, &mut host);
        assert_eq!(host.display, 1, "that is where they chose it");
        // The other one is gone, and with it the place where they worked.
        host.displays.remove(0);
        (host.front, host.pointer) = (None, None);
        app.displays_changed(&mut host);
        assert_eq!(host.display, 0);
        assert!(app.state.screen.notch.is_some());
        app.perform(&mut host, Action::Set("panel.screen", "".into()));
        app.flush(&mut host);
        assert_eq!(host.asked.last().map(String::as_str), Some("follow false"));
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_display_with_a_notch_wins() {
        let (mut app, mut host, folder) = start("screens");
        host.displays = two_displays();
        app.displays_changed(&mut host);
        assert_eq!(host.display, 1);
        assert_eq!(app.state.screens, ["Outside", "Built-in"]);
        app.perform(&mut host, Action::Set("panel.screen", "Outside".into()));
        app.flush(&mut host);
        assert_eq!(host.display, 0, "unless somebody wants another one");
        // Something fills that one. What is on the other counts from now on.
        let full = Message::System(SystemEvent::FullScreen(true));
        app.message(&mut host, full);
        rest(&mut app, &mut host);
        assert_eq!(host.asked.last().map(String::as_str), Some("hide"));
        app.perform(&mut host, Action::Set("panel.screen", "".into()));
        app.flush(&mut host);
        assert_eq!(host.asked.last().map(String::as_str), Some("hide"));
        assert_eq!(host.display, 1);
        fs::remove_dir_all(folder).ok();
    }
}
