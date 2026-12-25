//! What the interface shows.

use crate::{Screen, Wishes};
use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, DateTime, Weekday},
    tz::Offset,
};
use oriel_core::{
    calendar::{self, Access, Agenda},
    clipboard::{ClipEntry, ClipboardHistory},
    counters::Counters,
    format,
    launcher::{App, Uses},
    media::MediaState,
    notes::Notes,
    region::Region,
    settings::{Clock, Dates, Numbers, Settings, WeekStart},
    shelf::Shelf,
    sound::Sound,
    stats::{BatteryInfo, StatsHistory, StatsSnapshot},
    timers::{self, Timers},
    translate::Translation,
    versions::Versions,
    when::{End, Here, Wanted},
};
use oriel_draw::{Color, Picture};
use std::{collections::HashMap, sync::Arc};

/// Everything that is known about the computer. The interface only reads it.
pub struct State {
    pub settings: Settings,
    pub screen: Screen,
    /// The time in milliseconds since 1970.
    pub unix: u64,
    /// The time that clocks show here.
    pub time: DateTime,
    /// Whether the system writes times like 3:05 PM.
    pub twelve_hours: bool,
    /// How the system writes dates and numbers. [`State::region`] is how Oriel does.
    pub system_region: Region,
    /// What the system asks of everything on the screen.
    pub wishes: Wishes,
    pub media: MediaState,
    /// The artwork of what is playing.
    pub cover: Option<Arc<Cover>>,
    pub battery: Option<BatteryInfo>,
    /// Where the sound comes out, while somebody wants to know.
    pub sound: Sound,
    /// The last measurement, once there is one.
    pub stats: Option<StatsSnapshot>,
    /// When it came, on the clock that the interface goes by.
    pub measured: f64,
    pub history: StatsHistory,
    pub clips: ClipboardHistory,
    /// What was taken out of it just now, the last thing at the end.
    pub forgotten: Vec<Forgotten>,
    /// What was read for the preview of an entry.
    pub peek: Option<Peek>,
    pub shelf: Shelf,
    /// What the files on the shelf look like, by their paths.
    pub pictures: HashMap<String, Picture>,
    /// Why files could not be sent just now.
    pub unsent: Option<String>,
    /// The names of all screens.
    pub screens: Vec<String>,
    /// Shortcuts that do nothing, because something else has their keys.
    pub taken_keys: Vec<String>,
    pub timers: Timers,
    pub counters: Counters,
    /// The applications that are installed, sorted by their names.
    pub apps: Arc<[App]>,
    /// What was opened with the launcher.
    pub uses: Uses,
    /// The icons of applications, by their paths. Where there is none, it was
    /// asked for.
    pub icons: HashMap<String, Option<Picture>>,
    pub notes: Notes,
    /// What the calendars say.
    pub agenda: Agenda,
    /// Whether the system lets its calendar be read.
    pub access: Access,
    /// Links to calendars that could not be read, and why.
    pub lost_calendars: Vec<(String, String)>,
    /// The day on which weeks begin in the settings of the system.
    pub first_day: Weekday,
    /// The languages of the person, the most important one first.
    pub languages: Vec<&'static str>,
    pub translation: Translation,
    /// Whether there is a newer Oriel, for those who asked.
    pub versions: Versions,
    pub camera: Camera,
    /// The names of all cameras, once one was turned on.
    pub cameras: Vec<String>,
    /// The name of the one that was turned on.
    pub used: String,
}

/// What the preview of an entry shows beside what the history knows. It is there while
/// that can be seen, and empty until it has been read.
#[derive(Clone, Debug, Default)]
pub struct Peek {
    /// The entry it belongs to.
    pub entry: u64,
    /// A copied picture, as large as it is shown.
    pub picture: Option<Picture>,
    /// How many bytes each copied file has, if it is one and still there.
    pub sizes: Vec<Option<u64>>,
}

/// Clipboard entries that can still be brought back.
#[derive(Clone, Debug)]
pub struct Forgotten {
    pub entries: Vec<ClipEntry>,
    /// When they are gone for good, on the clock that the interface goes by.
    pub until: f64,
}

/// What the camera does. It is only needed for the mirror.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Camera {
    #[default]
    Off,
    /// It was turned on, and saw nothing yet.
    Starting,
    /// The system asks the person whether Oriel may use it.
    Asking,
    /// It is on, and this is what it sees.
    On(Picture),
    /// The person or the system does not let Oriel use it.
    Denied,
    /// There is none.
    Missing,
    /// It does not work, or another program has it.
    Broken,
}

impl State {
    pub fn new(settings: Settings, screen: Screen) -> Self {
        Self {
            history: StatsHistory::new(settings.stats.history as usize),
            clips: ClipboardHistory::new(settings.clipboard.limit as usize),
            forgotten: Vec::new(),
            peek: None,
            shelf: Shelf::new(settings.shelf.limit as usize),
            pictures: HashMap::new(),
            unsent: None,
            settings,
            screen,
            unix: 0,
            time: DateTime::default(),
            twelve_hours: false,
            system_region: Region::default(),
            wishes: Wishes::default(),
            media: MediaState::default(),
            cover: None,
            battery: None,
            sound: Sound::default(),
            stats: None,
            measured: f64::NEG_INFINITY,
            screens: Vec::new(),
            taken_keys: Vec::new(),
            timers: Timers::default(),
            counters: Counters::default(),
            apps: Arc::default(),
            uses: Uses::default(),
            icons: HashMap::new(),
            notes: Notes::default(),
            agenda: Agenda::default(),
            access: Access::default(),
            lost_calendars: Vec::new(),
            first_day: Weekday::Monday,
            languages: vec!["en"],
            translation: Translation::default(),
            versions: Versions::default(),
            camera: Camera::default(),
            cameras: Vec::new(),
            used: String::new(),
        }
    }

    /// How dates and numbers are written.
    pub fn region(&self) -> Region {
        let (system, settings) = (self.system_region, &self.settings.general);
        let (decimal, group) = match settings.numbers {
            Numbers::Auto => (system.decimal, system.group),
            Numbers::Point => ('.', ','),
            Numbers::Comma => (',', '.'),
            Numbers::Space => (',', '\u{202f}'),
            Numbers::Apostrophe => ('.', '’'),
        };
        Region {
            month_first: match settings.dates {
                Dates::Auto => system.month_first,
                Dates::DayFirst => false,
                Dates::MonthFirst => true,
            },
            decimal,
            group,
        }
    }

    /// The day on which weeks begin.
    pub fn week_start(&self) -> Weekday {
        match self.settings.calendar.week_start {
            WeekStart::Auto => self.first_day,
            WeekStart::Monday => Weekday::Monday,
            WeekStart::Saturday => Weekday::Saturday,
            WeekStart::Sunday => Weekday::Sunday,
        }
    }

    /// The day that counters are at. It may begin some hours after midnight.
    pub fn counting_day(&self) -> Date {
        let hours = SignedDuration::from_hours(self.settings.counters.new_day.into());
        self.time.saturating_sub(hours).date()
    }

    /// Takes in which applications are installed.
    pub fn set_apps(&mut self, mut apps: Vec<App>) {
        apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.path.clone()));
        apps.dedup_by(|a, b| a.path == b.path);
        if apps != *self.apps {
            self.icons
                .retain(|path, _| apps.iter().any(|app| app.path == *path));
            self.apps = apps.into();
        }
    }

    /// The time as clocks write it here.
    pub fn clock(&self) -> String {
        self.clock_in(0)
    }

    /// What clocks will show in some milliseconds.
    pub fn clock_in(&self, milliseconds: u64) -> String {
        let after = SignedDuration::from_millis(milliseconds as i64);
        self.clock_at(self.time.saturating_add(after))
    }

    /// What clocks show at some time here.
    pub fn clock_at(&self, time: DateTime) -> String {
        format::clock(time.hour(), time.minute(), self.here().twelve_hours)
    }

    /// What tells how to read the times, dates and numbers that somebody types.
    pub fn here(&self) -> Here {
        let twelve_hours = match self.settings.general.clock {
            Clock::Auto => self.twelve_hours,
            Clock::Twelve => true,
            Clock::TwentyFour => false,
        };
        Here {
            time: self.time,
            twelve_hours,
            region: self.region(),
        }
    }

    /// When some milliseconds have passed: `15:05`, or `Fri 15:05` if that is not before
    /// the next morning.
    pub fn until(&self, milliseconds: u64) -> String {
        const NIGHT: u64 = 12 * 3_600_000;
        let clock = self.clock_in(milliseconds);
        let after = SignedDuration::from_millis(milliseconds as i64);
        let day = self.time.saturating_add(after).date();
        match (day - self.time.date()).get_days() {
            0 => clock,
            1 if milliseconds < NIGHT => clock,
            1..7 => format!("{} {clock}", &calendar::day_name(day.weekday())[..3]),
            _ => {
                let month = &calendar::month_name(day.month())[..3];
                self.region().day(day.day(), month)
            }
        }
    }

    /// What a countdown that somebody typed comes to: how long it takes, and until when.
    pub fn promise(&self, end: End) -> [String; 2] {
        let left = end.length(self.time);
        // Until a time of the day, seconds only confuse.
        let shown = match end {
            End::At(_) if left > 60_000 => left.div_ceil(60_000) * 60_000,
            _ => left,
        };
        let until = match end {
            End::At(time) if time <= self.time => self.clock_at(time),
            _ => self.until(left),
        };
        [format::length(shown), format!("until {until}")]
    }

    /// How long it takes until clocks show the next minute, in seconds.
    pub fn next_minute(&self) -> f64 {
        let passed = f64::from(self.time.second()) + f64::from(self.time.millisecond()) / 1000.0;
        60.0 - passed
    }

    /// What starts a countdown that somebody typed. Without a name, one until some time is
    /// called after that.
    pub fn count_down(&self, wanted: Wanted) -> timers::Command {
        let Wanted { mut name, end } = wanted;
        if let (true, End::At(time)) = (name.is_empty(), end) {
            name = self.clock_at(time);
        }
        let length = end.length(self.time);
        timers::Command::Add { name, length }
    }

    /// Sets the time. `offset` is how far clocks here are ahead of UTC, in seconds.
    pub fn set_time(&mut self, unix: u64, offset: i32) {
        self.unix = unix;
        let here = unix as i64 + i64::from(offset) * 1000;
        let here = Timestamp::from_millisecond(here).unwrap_or_default();
        self.time = Offset::UTC.to_datetime(here);
    }
}

/// Artwork, prepared for drawing.
#[derive(Debug, PartialEq)]
pub struct Cover {
    pub picture: Picture,
    /// Its colours without its shapes, to put behind things.
    pub ambient: Picture,
    /// The colours that stand out, the strongest first. There may be none.
    pub accents: Vec<Color>,
}

impl Cover {
    /// Reads an image file. `longest` is the most pixels a side has to have.
    pub fn new(bytes: &[u8], longest: usize) -> Option<Self> {
        Picture::decode(bytes, longest).map(Self::from)
    }

    /// The colour that stands out most.
    pub fn accent(&self) -> Option<Color> {
        self.accents.first().copied()
    }
}

impl From<Picture> for Cover {
    fn from(picture: Picture) -> Self {
        Self {
            ambient: picture.ambient(),
            accents: picture.accents(2),
            picture,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::when;
    use oriel_draw::Size;

    #[test]
    fn local_time_follows_the_offset() {
        let screen = Screen {
            size: Size { w: 100.0, h: 100.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.set_time(1_700_000_000_000, -5 * 3600);
        assert_eq!(state.time.to_string(), "2023-11-14T17:13:20");
        state.settings.general.clock = Clock::TwentyFour;
        assert_eq!(state.clock(), "17:13");
        assert_eq!(state.clock_in(7 * 3_600_000), "0:13");
        assert_eq!(state.unix, 1_700_000_000_000);
    }

    #[test]
    fn dates_and_numbers_are_as_in_the_system_unless_somebody_wants_them_otherwise() {
        let screen = Screen {
            size: Size { w: 100.0, h: 100.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let written = |state: &State| state.region().day(8, "December");
        assert_eq!(written(&state), "8 December");
        state.system_region.month_first = true;
        assert_eq!(written(&state), "December 8");
        state.settings.general.dates = Dates::DayFirst;
        assert_eq!(written(&state), "8 December");
        state.system_region = Region::new(true, ",", ".");
        assert_eq!(state.region().number("1234.5"), "1.234,5");
        // The options look like what they do.
        for (option, (_, label)) in Numbers::ALL.iter().zip(Numbers::OPTIONS).skip(1) {
            state.settings.general.numbers = *option;
            let number = state.region().number("1234.5");
            assert_eq!(number.replace('\u{202f}', " "), *label);
        }
    }

    #[test]
    fn countdowns_say_when_they_end() {
        let screen = Screen {
            size: Size { w: 100.0, h: 100.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        // A Tuesday, at 14:32:08.
        state.set_time(1_796_740_328_000, 0);
        let promise = |text: &str| {
            let wanted = when::read(text, state.here()).unwrap();
            state.promise(wanted.end).join(", ")
        };
        assert_eq!(promise("14:30"), "14 min 30 s, until 14:46");
        assert_eq!(promise("at 15:00"), "28 min, until 15:00");
        assert_eq!(promise("at 1:00"), "10 h 28 min, until 1:00");
        assert_eq!(promise("1 day"), "24 h, until Wed 14:32");
        assert_eq!(promise("at 14:00"), "23 h 28 min, until Wed 14:00");
        assert_eq!(promise("2 weeks"), "14 d, until 22 Dec");
        let start = |text: &str| state.count_down(when::read(text, state.here()).unwrap());
        let (name, length) = ("15:00".into(), 28 * 60_000 - 8000);
        let expected = timers::Command::Add { name, length };
        assert_eq!(start("until 15:00"), expected);
        let (name, length) = (String::new(), 60_000);
        assert_eq!(start("1 min"), timers::Command::Add { name, length });
    }

    #[test]
    fn applications_are_sorted_and_only_new_ones_are_news() {
        let screen = Screen {
            size: Size { w: 100.0, h: 100.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let app = |name: &str| App {
            name: name.into(),
            path: format!("/{name}.app"),
        };
        state.set_apps(vec![app("Zebra"), app("ant"), app("Zebra"), app("Bee")]);
        let names: Vec<_> = state.apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["ant", "Bee", "Zebra"]);
        state.icons.insert("/Bee.app".into(), None);
        let before = state.apps.clone();
        state.set_apps(vec![app("Bee"), app("ant"), app("Zebra")]);
        assert!(Arc::ptr_eq(&before, &state.apps));
        state.set_apps(vec![app("ant")]);
        assert!(state.icons.is_empty());
    }

    #[test]
    fn a_broken_file_is_no_cover() {
        assert!(Cover::new(b"not a picture", 64).is_none());
    }
}
