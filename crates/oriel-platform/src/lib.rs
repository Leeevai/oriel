//! What a program and the window system say to each other, in words that fit
//! every system.
//!
//! The program is a [`Handler`]. It is told what happens, and answers through a
//! [`Host`], which places the window, shows frames, keeps time and reaches the
//! rest of the system. All of that happens on the main thread. Other threads
//! send a [`Message`] through a [`Proxy`].

#![warn(missing_docs)]

mod battery;
mod camera;
mod clock;
mod covers;
mod drives;
#[cfg(any(target_os = "macos", windows))]
mod gate;
mod gpu;
mod heat;
mod line;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod memory;
mod menu;
mod paths;
mod processes;
#[cfg(any(target_os = "macos", windows))]
mod reader;
mod rest;
#[cfg(any(target_os = "macos", windows))]
mod runtime;
mod sampler;
#[cfg(unix)]
mod socket;
#[cfg(windows)]
mod windows;
mod zone;

pub use camera::{Film, Lens, Sight};
pub use line::{Answer, Line, Said, ask};
#[cfg(unix)]
pub use memory::Allocator;
pub use oriel_ui::{Event, Keyboard, Pointer, Screen, View};
pub use paths::{Folders, program};
pub use zone::offset_at;

use jiff::civil::{Date, Weekday};
use oriel_core::{
    calendar::{self, Access},
    clipboard::ClipContent,
    launcher::App,
    media::{MediaCommand, MediaState},
    region::Region,
    sound::Sound,
    stats::{BatteryInfo, StatsSnapshot},
    translate,
    versions::Lost,
};
use oriel_draw::{Picture, Pixmap, PxRect, Rect};
use oriel_ui::{
    Cover, Peek,
    spoken::{Spoken, Wish},
};
use serde_json::Value;
use std::{ops::Range, path::PathBuf, sync::Arc};

/// A screen, as the system describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// What the system calls it.
    pub name: String,
    /// Its size, scale and notch.
    pub screen: Screen,
    /// Whether the menu bar is on it.
    pub main: bool,
}

/// How the system is set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// Seconds that clocks here are ahead of UTC.
    pub offset: i32,
    /// Whether times are written like 3:05 PM.
    pub twelve_hours: bool,
    /// How dates and numbers are written.
    pub region: Region,
    /// The day on which weeks begin.
    pub first_day: Weekday,
    /// Whether the person asked for less movement.
    pub reduce_motion: bool,
    /// Whether the person asked for text that stands out more.
    pub more_contrast: bool,
    /// Whether a screen reader runs, as far as the system says so.
    pub screen_reader: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            offset: 0,
            twelve_hours: false,
            region: Region::default(),
            first_day: Weekday::Monday,
            reduce_motion: false,
            more_contrast: false,
            screen_reader: false,
        }
    }
}

/// Text that was copied, and what it looks like.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// The text alone.
    pub plain: String,
    /// The same with its formatting, in the types that this system has for that: the
    /// name of each, and its bytes.
    pub styled: Vec<(String, Vec<u8>)>,
}

/// Formatting with more bytes than this is not worth keeping.
const MOST_STYLES: usize = 512 << 10;

impl Text {
    /// Adds the bytes of a type with formatting, unless there are too many.
    fn add_styles(&mut self, kind: &str, bytes: Vec<u8>) {
        if (1..=MOST_STYLES).contains(&bytes.len()) {
            self.styled.push((kind.into(), bytes));
        }
    }
}

impl From<String> for Text {
    fn from(plain: String) -> Self {
        Self {
            plain,
            styled: Vec::new(),
        }
    }
}

impl From<&str> for Text {
    fn from(plain: &str) -> Self {
        plain.to_owned().into()
    }
}

/// Something that can be on the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clip {
    /// Text, with or without formatting.
    Text(Text),
    /// A picture.
    Image {
        /// The picture as a PNG file.
        png: Vec<u8>,
        /// Its width in pixels.
        width: u32,
        /// Its height in pixels.
        height: u32,
    },
    /// Paths of files.
    Files(Vec<String>),
}

/// What the person asks for from outside the window: the menu bar, a shortcut.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Open the panel, or close it.
    Toggle,
    /// Open the panel, as starting Oriel once more does.
    Open,
    /// Open the panel on a view.
    Show(View),
    /// Translate what was copied last.
    Translate,
    /// Hide Oriel until asked again, or show it again.
    Hide,
    /// Tell the player something.
    Media(MediaCommand),
    /// End the program.
    Quit,
}

/// What the computer does by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    /// The computer sleeps, its screens are dark, or it is locked.
    Resting,
    /// It is in use again.
    Active,
    /// Whether an application has the whole screen the panel is on.
    FullScreen(bool),
    /// The charger came or went.
    Power,
    /// Somebody went to a window on this display, while that is followed.
    Went(usize),
}

/// What to measure, and how often.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// Seconds between two measurements.
    pub interval: f64,
    /// Whether to count the processes and find the busiest.
    pub processes: bool,
    /// Whether to read how hot the processor is.
    pub temperature: bool,
    /// Whether to read how busy the graphics processor is.
    pub gpu: bool,
    /// Whether to read how much goes to the drives, and comes from them.
    pub drives: bool,
    /// Whether to find the address of the computer.
    pub address: bool,
}

/// What there is to know about a file before it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Where it is.
    pub path: String,
    /// How long it is, in bytes.
    pub size: u64,
    /// Whether it is a folder.
    pub is_dir: bool,
}

/// Something that happened on another thread, told on the main thread.
#[derive(Debug)]
pub enum Message {
    /// A player said what it plays. Without a cover, nothing is known about that yet.
    Media {
        /// What plays.
        state: MediaState,
        /// Its artwork.
        cover: Option<Arc<Cover>>,
    },
    /// The picture of a file that was asked for, if there is one.
    FilePicture {
        /// The file.
        path: String,
        /// What it looks like.
        picture: Option<Picture>,
    },
    /// The applications that are installed, in any order.
    Apps(Vec<App>),
    /// Whether the calendar of the system can be read.
    CalendarAccess(Access),
    /// Everything that is in the calendar of the system, for the days that were
    /// asked for.
    Calendar(Vec<calendar::Event>),
    /// What a calendar says that a link leads to.
    Feed {
        /// The link.
        link: String,
        /// Everything in it, or why it could not be read.
        events: Result<Vec<calendar::Event>, String>,
        /// When it said so, in milliseconds since 1970, if that was some time ago.
        kept: Option<u64>,
    },
    /// What became of something that was to be translated.
    Translated {
        /// What was asked.
        question: translate::Question,
        /// The answer.
        answer: translate::Answer,
    },
    /// What the camera does, while it is watched.
    Camera(Sight),
    /// The newest version of Oriel, or why nobody knows.
    Newest(Result<String, Lost>),
    /// The languages that can be translated.
    Languages(Vec<&'static str>),
    /// The notes that were found.
    Notes {
        /// Where that was.
        folder: PathBuf,
        /// What they said when they were read.
        notes: Vec<oriel_core::notes::Note>,
    },
    /// Some notes could not be written.
    NotesLost,
    /// Another program had written into a note, and that is a note of its own now.
    NoteKept,
    /// Everything that was typed before is in the file of a note.
    NoteReady {
        /// The file.
        path: String,
        /// Whether to show it in the file manager, and not to open it.
        reveal: bool,
    },
    /// Something the program sends itself.
    Note(String),
    /// Something was copied.
    Clipboard {
        /// What was copied.
        clip: Clip,
        /// The application in front at the time, if known.
        app: Option<String>,
        /// Whether the application marked it as secret.
        concealed: bool,
    },
    /// A copied picture was written to files, or could not be.
    Kept {
        /// What the clipboard history has to say about it.
        content: Option<ClipContent>,
        /// The application in front when it was copied, if known.
        app: Option<String>,
        /// Whether the application marked it as secret.
        concealed: bool,
    },
    /// What the preview of something that was copied shows was read.
    Peeked(Peek),
    /// Files that are to go on the shelf, and were looked at.
    Found(Vec<Found>),
    /// What was chosen in the clipboard history was read, or could not be.
    TakenOut {
        /// Which entry that is.
        id: u64,
        /// What goes on the clipboard.
        clip: Option<Clip>,
    },
    /// Small pictures of what was copied were read, by their files.
    Thumbs(Vec<(String, Option<Picture>)>),
    /// Files that were dragged to another program, or sent to somebody.
    Taken(Vec<String>),
    /// A measurement of the computer.
    Stats(Box<StatsSnapshot>),
    /// The state of the battery, or none without a battery.
    Battery(Option<BatteryInfo>),
    /// Where the sound comes out and how loud it is, while that is watched.
    Sound(Sound),
    /// The person asked for something from outside the window.
    Asked(Request),
    /// Another Oriel was started with these words, and waits for an answer.
    Words {
        /// What stood behind the name of the program.
        words: Vec<String>,
        /// Takes the answer back.
        answer: Answer,
    },
    /// The computer did something by itself.
    System(SystemEvent),
    /// A screen reader asks what is in the window, and waits for [`Host::read_out`].
    Listening,
    /// A screen reader wants to do something with a part of the interface.
    Wished(oriel_ui::Id, Wish),
}

/// Moves a file to the trash, from where people can get it back. That may take a while, so
/// it works on every thread.
pub type Trash = fn(path: &str) -> Result<(), String>;

/// Sends messages to the main thread from anywhere.
#[derive(Clone)]
pub struct Proxy {
    send: Arc<dyn Fn(Message) + Send + Sync>,
}

impl Proxy {
    /// A proxy that hands every message to `send`.
    pub fn new(send: impl Fn(Message) + Send + Sync + 'static) -> Self {
        Self {
            send: Arc::new(send),
        }
    }

    /// Sends a message. It arrives at [`Handler::message`] a moment later.
    pub fn send(&self, message: Message) {
        (self.send)(message);
    }
}

/// The program, as the window system sees it. Everything runs on the main thread.
pub trait Handler: 'static {
    /// The window exists now.
    fn start(&mut self, host: &mut dyn Host);
    /// Something happened to the window.
    fn event(&mut self, host: &mut dyn Host, event: Event);
    /// Another thread sent something.
    fn message(&mut self, host: &mut dyn Host, message: Message);
    /// The time asked for with [`Host::wake_at`] has come, or a frame is due.
    fn wake(&mut self, host: &mut dyn Host);
    /// Screens were added, removed or changed.
    fn displays_changed(&mut self, host: &mut dyn Host);
    /// The program ends.
    fn stop(&mut self, host: &mut dyn Host);
}

/// What the window looks like now, and where it is.
pub struct Frame<'a> {
    /// The display it is on.
    pub display: usize,
    /// Where it is, in logical units from the top left of the display.
    pub area: Rect,
    /// The part of the display where the panel itself is.
    pub body: Rect,
    /// Where something floats beside the panel for a moment. Empty if nothing does.
    /// Clicks on the rest of the window are for whatever is behind it.
    pub beside: Rect,
    /// Everything in the window.
    pub pixels: &'a Pixmap,
    /// Which pixels are different from the last time.
    pub changed: &'a [PxRect],
}

/// The window system, as the program sees it.
pub trait Host {
    /// Seconds since the program started. During [`Handler::wake`], this is the
    /// time at which the frame will be seen.
    fn now(&self) -> f64;
    /// How far that is ahead of the time that really has passed.
    fn ahead(&self) -> f64;
    /// How the system is set up.
    fn preferences(&self) -> Preferences;
    /// The screens, with the main one first.
    fn displays(&self) -> &[Display];
    /// Moves the window to where it belongs and shows its pixels, all of it at
    /// the same moment.
    fn present(&mut self, frame: &Frame);
    /// Takes the window off the screen, until something is presented again. That will
    /// be on this display, so what others do there matters until then.
    fn hide(&mut self, display: usize);
    /// Tells with [`SystemEvent::Went`] when another window is in front, or the same one on
    /// another display, or stops doing so.
    fn follow_front(&mut self, on: bool);
    /// Which display the window in front is on, if the system says so.
    fn front_display(&mut self) -> Option<usize>;
    /// Which display the pointer is on, if the system says so.
    fn pointer_display(&mut self) -> Option<usize>;
    /// Whether anybody reads the window with a screen reader, or did a moment ago.
    fn is_read(&self) -> bool {
        false
    }
    /// Has a screen reader find this in the window, and hear what is new in it.
    fn read_out(&mut self, _spoken: Spoken) {}
    /// Whether [`Handler::wake`] is about to come for the next frame anyway, so
    /// that nothing has to be painted before.
    fn in_step(&self) -> bool;
    /// Asks for [`Handler::wake`] at a time, or never. The last call counts.
    fn wake_at(&mut self, time: Option<f64>);
    /// Gives the pointer a shape while it is over the window.
    fn show_pointer(&mut self, pointer: Pointer);
    /// Takes the keyboard for the window, or gives it back.
    fn take_keys(&mut self, needed: Keyboard);
    /// A way for other threads to reach the main thread.
    fn proxy(&self) -> Proxy;
    /// Starts or stops reading what plays. With `trace`, the reader says what it hears.
    fn watch_media(&mut self, on: bool, trace: bool);
    /// Tells the player something.
    fn media(&mut self, command: MediaCommand);
    /// Looks for the applications that are installed. The answer is a
    /// [`Message::Apps`].
    fn find_apps(&mut self);
    /// The name of an application, from its identifier.
    fn app_name(&self, id: &str) -> String;
    /// Brings an application to the front, by its identifier.
    fn show_app(&mut self, id: &str);
    /// Ends the program.
    fn quit(&mut self);
    /// Measures the computer this often, as [`Message::Stats`], or stops doing so.
    fn watch_stats(&mut self, wanted: Option<Wanted>);
    /// Reports the battery as [`Message::Battery`] when it changes, or stops doing so.
    fn watch_battery(&mut self, on: bool);
    /// Reads the battery right away, and some times more until it has noticed that the
    /// charger came or went.
    fn check_battery(&mut self);
    /// Reports the speakers as [`Message::Sound`], now and when they change, or stops doing
    /// so.
    fn watch_sound(&mut self, on: bool);
    /// Reports what is copied as [`Message::Clipboard`], or stops doing so.
    fn watch_clipboard(&mut self, on: bool);
    /// Reports what was copied last right away. Not every system says when that happens,
    /// so it can take a moment otherwise.
    fn check_clipboard(&mut self) {}
    /// Finds out whether the calendar of the system can be read. The answer is a
    /// [`Message::CalendarAccess`], if the system has a calendar.
    fn check_calendar(&mut self);
    /// Asks the person whether the calendar of the system can be read. The answer
    /// is a [`Message::CalendarAccess`] too.
    fn ask_calendar(&mut self);
    /// Reports what the calendar of the system has on these days as
    /// [`Message::Calendar`], now and after every change, or stops doing so.
    fn watch_calendar(&mut self, days: Option<Range<Date>>);
    /// Turns a camera on and reports what it sees as [`Message::Camera`], changes what
    /// is needed from it, or turns it off.
    fn watch_camera(&mut self, lens: Option<&Lens>);
    /// Names for this start of the computer. The first one is the same until it restarts.
    /// The others are what earlier versions of Oriel used.
    fn boot_names(&self) -> Vec<String>;
    /// Puts something on the clipboard.
    fn copy(&mut self, clip: &Clip);
    /// The text on the clipboard, if there is any.
    fn paste(&mut self) -> Option<String>;
    /// Opens a file with the application for it.
    fn open(&mut self, path: &str);
    /// Opens a link with the application for it.
    fn open_link(&mut self, link: &str);
    /// Shows a file in the file manager.
    fn reveal(&mut self, path: &str);
    /// Who moves files to the trash.
    fn trash(&self) -> Trash;
    /// Asks what a file looks like in a file manager. The answer is a
    /// [`Message::FilePicture`], at most `side` pixels wide and high.
    fn picture_of(&mut self, path: &str, side: usize);
    /// Offers files to other people, the way the system does. If it cannot, it says
    /// in a few words why.
    fn share(&mut self, paths: &[String]) -> Result<(), String>;
    /// Starts dragging files out of the window, while a button is held.
    fn drag(&mut self, paths: &[String]);
    /// Gives a light tap, where the hardware can.
    fn tap(&mut self);
    /// Plays the sound for a timer that is over.
    fn ring(&mut self);
    /// Shows an icon in the menu bar or tray, or takes it away.
    fn show_tray(&mut self, on: bool);
    /// Registers shortcuts that work in every application, in place of the
    /// earlier ones. Each is a request and keys like `Ctrl+Shift+F5`. The
    /// answer is the keys that cannot be had, as far as that is known.
    fn shortcuts(&mut self, wanted: &[(Request, String)]) -> Vec<String>;
    /// Starts the program when the person logs in, or stops doing so.
    fn open_at_login(&mut self, on: bool) -> Result<(), String>;
    /// Whether the program starts when the person logs in.
    fn opens_at_login(&self) -> bool;
    /// Reports a click anywhere outside the window as [`Event::PressedOutside`],
    /// or stops doing so.
    fn watch_clicks(&mut self, on: bool);
    /// Settings that suit this system better than the usual ones, by their keys.
    /// They are for the first start.
    fn suits(&self) -> Vec<(&'static str, Value)> {
        Vec::new()
    }
}

/// Prints to the terminal that the program was started from. Everywhere but on
/// Windows, programs do so anyway. From then on, closing the terminal ends them.
pub fn use_terminal() {
    #[cfg(windows)]
    windows::use_console();
}

/// Runs a program until it quits.
pub fn run(handler: impl Handler) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::run(Box::new(handler))
    }
    #[cfg(target_os = "linux")]
    {
        linux::run(Box::new(handler))
    }
    #[cfg(windows)]
    {
        windows::run(Box::new(handler))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = handler;
        Err("there is no window for this system yet".into())
    }
}
