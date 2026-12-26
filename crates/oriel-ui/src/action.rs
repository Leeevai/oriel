//! What the interface asks for.

use oriel_core::{counters, media::MediaCommand, timers, translate};

/// Something to do that the interface cannot do itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Tell the player something.
    Media(MediaCommand),
    /// Bring the player to the front.
    ShowPlayer,
    /// Store a setting: its key and what it should be.
    Set(&'static str, serde_json::Value),
    /// Put text on the clipboard.
    Copy(String),
    /// Bring an [`Event::Pasted`](crate::Event::Pasted) with what is on the clipboard.
    Paste,
    /// Tap the trackpad lightly.
    Tap,
    /// Put a clipboard entry back on the clipboard.
    UseClip(u64),
    /// Do that, but leave out the formatting of its text.
    UsePlainClip(u64),
    /// Keep an entry at the top, or stop doing so.
    PinClip(u64, bool),
    /// Take an entry out of the history.
    ForgetClip(u64),
    /// Take every entry that is not pinned out of the history.
    ClearClips,
    /// Bring back what was taken out of the history last.
    RestoreClips,
    /// Read what the preview of an entry shows, with pictures at most so many pixels wide
    /// and high.
    Peek(u64, usize),
    /// Read the small pictures in these files.
    Thumbs(Vec<String>),
    /// Put files on the shelf.
    Shelve(Vec<String>),
    /// Open a file with whatever opens it.
    Open(String),
    /// Open a web page or start an email.
    OpenLink(String),
    /// Show a file in the file manager.
    Reveal(String),
    /// Put files on the clipboard.
    CopyFiles(Vec<String>),
    /// Take a file off the shelf.
    Unshelve(u64),
    /// Take every file off the shelf.
    ClearShelf,
    /// Start dragging files to another application.
    Drag(Vec<String>),
    /// Share files the way the system does, such as by AirDrop.
    Share(Vec<String>),
    /// Start, pause or change a timer.
    Timer(timers::Command),
    /// Count something, or change what is counted.
    Counter(counters::Command),
    /// Have something translated, or forget what was.
    Translate(Option<translate::Question>),
    /// Turn the camera on, or off.
    Camera(bool),
    /// Hide the closed shape as well, until somebody opens the panel again.
    Hide,
    /// Go to the page that translates, with this text.
    ShowTranslation(String),
    /// Open an application, by its path.
    Launch(String),
    /// Find out what the icon of an application looks like.
    Icon(String),
    /// Let go of all icons but those of these applications, by their paths.
    KeepIcons(Vec<String>),
    /// Ask the person whether the calendar of the system can be read.
    AskCalendar,
    /// Store the text of a note, by the name of its file.
    WriteNote { file: String, text: String },
    /// Move a note to the trash.
    DeleteNote(String),
    /// Open a note with the application for its file.
    OpenNote(String),
    /// Show the file of a note in the file manager.
    RevealNote(String),
    /// Find out whether there is a newer Oriel.
    LookForUpdates,
    /// Close the panel.
    Close,
    /// End the program.
    Quit,
}
