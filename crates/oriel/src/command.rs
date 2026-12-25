//! What can be asked for on a command line, such as `oriel toggle`.

use crate::files::{self, Kept};
use oriel_core::{
    media::MediaCommand,
    settings::{self, Entry, Kind, Page, Settings},
    themes::{THEMES, Theme},
};
use oriel_platform::{Folders, Request};
use oriel_ui::View;
use serde_json::Value;
use std::path::Path;

/// What `oriel help` says.
pub const HELP: &str = "\
A panel below the notch, or where one would be.

Usage: oriel [COMMAND]

Without a command, Oriel starts. If it runs already, its panel opens.

  toggle              Open the panel, or close it
  show [PAGE]         Open the panel, on a page such as clipboard or settings
  hide                Take Oriel off the screen, or bring it back
  quit                End Oriel

  play, pause         Go on with what plays, or stop it
  play-pause          The one that makes sense
  next, previous      Go to another track

  add FILE...         Put files on the shelf
  timer TEXT          Start a countdown, such as `oriel timer tea 4 min`
  translate [TEXT]    Translate a text, or what was copied last

  get [KEY]           Say what a setting is, or what all of them are
  set KEY VALUE       Change a setting
  reset KEY           Give a setting its default
  theme NAME          Put on a theme
  path [NAME]         Say where the settings, data, cache or notes are

  help, version       Say this, or which version it is

With --trace, Oriel says on the error output what it hears and does.";

/// Something to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Start {
        trace: bool,
    },
    Help,
    Version,
    /// Something that shortcuts and the menu can do too.
    Ask(Request),
    /// Puts files on the shelf.
    Add(Vec<String>),
    /// Starts a countdown. Only the Oriel that runs knows how to read the text here.
    Timer(String),
    Translate(String),
    /// Says what settings are.
    Get(Vec<&'static Entry>),
    Set(&'static str, Value),
    Theme(&'static Theme),
    Path(Place),
}

/// What Oriel has a folder or a file for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Settings,
    Data,
    Cache,
    Notes,
}

impl Command {
    /// Reads the words behind the name of the program.
    pub fn read(words: &[String]) -> Result<Self, String> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let Some((&name, rest)) = words.split_first() else {
            return Ok(Self::Start { trace: false });
        };
        let command = match (name, rest) {
            ("--trace", []) => Self::Start { trace: true },
            ("help" | "--help" | "-h", _) => Self::Help,
            ("version" | "--version" | "-V", []) => Self::Version,
            ("toggle", []) => Self::Ask(Request::Toggle),
            ("show", []) => Self::Ask(Request::Open),
            ("show", [page]) => Self::Ask(Request::Show(view(page)?)),
            ("hide", []) => Self::Ask(Request::Hide),
            ("quit", []) => Self::Ask(Request::Quit),
            ("play", []) => Self::Ask(Request::Media(MediaCommand::Play)),
            ("pause", []) => Self::Ask(Request::Media(MediaCommand::Pause)),
            ("play-pause", []) => Self::Ask(Request::Media(MediaCommand::Toggle)),
            ("next", []) => Self::Ask(Request::Media(MediaCommand::Next)),
            ("previous", []) => Self::Ask(Request::Media(MediaCommand::Previous)),
            ("add", [_, ..]) => Self::Add(rest.iter().map(|&path| path.into()).collect()),
            ("timer", [_, ..]) => Self::Timer(rest.join(" ")),
            ("translate", _) => Self::Translate(rest.join(" ")),
            ("get", []) => Self::Get(settings::entries().collect()),
            ("get", [key]) => Self::Get(vec![entry(key)?]),
            ("set", [key, _, ..]) => {
                let (entry, text) = (entry(key)?, rest[1..].join(" "));
                let value = entry.parse(&text);
                let value = value.ok_or_else(|| format!("{key} is {}", possible(entry)))?;
                Self::Set(entry.key, value)
            }
            ("reset", [key]) => {
                let entry = entry(key)?;
                Self::Set(entry.key, entry.default())
            }
            ("theme", [name]) => Self::Theme(theme(name)?),
            ("path", []) => Self::Path(Place::Settings),
            ("path", [name]) => Self::Path(match *name {
                "settings" => Place::Settings,
                "data" => Place::Data,
                "cache" => Place::Cache,
                "notes" => Place::Notes,
                _ => return Err("say settings, data, cache or notes".into()),
            }),
            // Older versions of macOS start applications with a number.
            (name, _) if name.starts_with("-psn") => Self::Start { trace: false },
            (name, _) => return Err(format!("cannot do `{name}` like that, see `oriel help`")),
        };
        Ok(command)
    }

    /// Does it without an Oriel that runs, as far as that is possible.
    pub fn alone(self, folders: &Folders) -> Result<String, String> {
        let file = folders.settings_file();
        let text = Kept::new(file.clone()).read();
        let read = text.map_or_else(
            || Ok(Settings::default()),
            |text| Settings::from_json(&text),
        );
        if let Self::Path(place) = self {
            return Ok(place.path(folders, &read.unwrap_or_default()));
        }
        let mut settings =
            read.map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        let changes = match self {
            Self::Get(entries) => return Ok(describe(&entries, &settings)),
            // The system keeps the list of what opens at login, not the file.
            Self::Set(key, value) if key != "general.launch_at_login" => vec![(key, value)],
            Self::Theme(theme) => theme.changes(&settings),
            _ => return Err("it does not run yet, `oriel` starts it".into()),
        };
        for (key, value) in changes {
            settings.set(key, &value);
        }
        let written = files::write(&file, &settings.to_json());
        written.map_err(|error| format!("could not write {}: {error}", file.display()))?;
        Ok(String::new())
    }

    /// The same words for an Oriel that was started in another folder.
    pub fn from_here(words: &[String], folder: &Path) -> Vec<String> {
        let mut words = words.to_vec();
        if words.first().is_some_and(|name| name == "add") {
            for path in &mut words[1..] {
                *path = folder.join(&path).to_string_lossy().into_owned();
            }
        }
        words
    }
}

impl Place {
    /// Where that is.
    pub fn path(self, folders: &Folders, settings: &Settings) -> String {
        let path = match self {
            Self::Settings => folders.settings_file(),
            Self::Data => folders.data.clone(),
            Self::Cache => folders.cache.clone(),
            Self::Notes => folders.notes(&settings.notes.folder),
        };
        path.to_string_lossy().into_owned()
    }
}

/// What these settings are, one in each line.
pub fn describe(entries: &[&'static Entry], settings: &Settings) -> String {
    let values = settings.values();
    let value = |entry: &Entry| values.get(entry.key).map(written).unwrap_or_default();
    match entries {
        [entry] => value(entry),
        entries => {
            let lines = entries.iter().map(|entry| {
                let line = format!("{} {}", entry.key, value(entry));
                line.trim_end().to_owned()
            });
            lines.collect::<Vec<_>>().join("\n")
        }
    }
}

/// A value the way that `oriel set` reads it.
fn written(value: &Value) -> String {
    match value {
        Value::Bool(on) => if *on { "on" } else { "off" }.into(),
        Value::String(text) => text.clone(),
        // Without a point where there is nothing behind it, and with no more digits than
        // somebody wrote.
        Value::Number(number) => match number.as_u64() {
            Some(whole) => whole.to_string(),
            None => (number.as_f64().unwrap_or_default() as f32).to_string(),
        },
        Value::Array(values) => values.iter().map(written).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn entry(key: &str) -> Result<&'static Entry, String> {
    settings::entry(key).ok_or_else(|| format!("there is no setting {key}, see `oriel get`"))
}

/// What a setting can be.
fn possible(entry: &Entry) -> String {
    match entry.kind {
        Kind::Toggle => "on or off".into(),
        Kind::Number { min, max, .. } => {
            let whole = if entry.is_whole() { "whole " } else { "" };
            format!("a {whole}number from {min} to {max}")
        }
        Kind::Choice(options) => format!("one of {}", names(options)),
        Kind::Order(options) => format!("some of {}, with commas between them", names(options)),
        Kind::Color => "a colour such as #7c9cff".into(),
        Kind::Shortcut => "a shortcut such as Ctrl+Shift+F5".into(),
        _ => "a text".into(),
    }
}

/// What options are stored as.
fn names(options: &[(&str, &str)]) -> String {
    let names: Vec<_> = options.iter().map(|(name, _)| *name).collect();
    names.join(", ")
}

fn view(name: &str) -> Result<View, String> {
    match name {
        "settings" => return Ok(View::Settings),
        "welcome" => return Ok(View::Welcome),
        _ => {}
    }
    let place = Page::OPTIONS.iter().position(|(page, _)| *page == name);
    let page = place.map(|place| View::Page(Page::ALL[place]));
    page.ok_or_else(|| {
        let pages = names(Page::OPTIONS);
        format!("there is no page {name}, but {pages} and settings")
    })
}

fn theme(name: &str) -> Result<&'static Theme, String> {
    let is_it = |theme: &&Theme| theme.name.eq_ignore_ascii_case(name);
    THEMES.iter().find(is_it).ok_or_else(|| {
        let names: Vec<_> = THEMES.iter().map(|theme| theme.name).collect();
        format!("there is no theme {name}, but {}", names.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    fn read(text: &str) -> Result<Command, String> {
        Command::read(&words(text))
    }

    #[test]
    fn everything_that_the_help_names_can_be_read() {
        let lines = HELP.lines().filter(|line| line.starts_with("  "));
        for line in lines {
            let usage = line.trim().split("   ").next().unwrap();
            for name in usage.split(", ") {
                let line = name
                    .replace("[PAGE]", "clipboard")
                    .replace("FILE...", "one two")
                    .replace("[TEXT]", "some words")
                    .replace("TEXT", "4 min")
                    .replace("[KEY]", "stats.interval")
                    .replace("KEY VALUE", "stats.interval 3")
                    .replace("KEY", "stats.interval")
                    .replace("theme NAME", "theme ocean")
                    .replace("[NAME]", "data");
                assert!(read(&line).is_ok(), "{line}: {:?}", read(&line));
            }
        }
    }

    #[test]
    fn commands_become_what_they_ask_for() {
        assert_eq!(read(""), Ok(Command::Start { trace: false }));
        assert_eq!(read("--trace"), Ok(Command::Start { trace: true }));
        assert_eq!(read("-psn_0_12345"), Ok(Command::Start { trace: false }));
        assert_eq!(read("toggle"), Ok(Command::Ask(Request::Toggle)));
        assert_eq!(read("show"), Ok(Command::Ask(Request::Open)));
        let page = |page| Ok(Command::Ask(Request::Show(page)));
        assert_eq!(read("show timers"), page(View::Page(Page::Timers)));
        assert_eq!(read("show settings"), page(View::Settings));
        let next = Request::Media(MediaCommand::Next);
        assert_eq!(read("next"), Ok(Command::Ask(next)));
        let tea = Command::Timer("green tea 4 min".into());
        assert_eq!(read("timer green tea 4 min"), Ok(tea));
        assert_eq!(read("translate"), Ok(Command::Translate(String::new())));
        let set = |key, value| Ok(Command::Set(key, value));
        assert_eq!(
            read("set clipboard.keep forever"),
            set("clipboard.keep", json!("forever"))
        );
        assert_eq!(
            read("set clipboard.keep Until deleted"),
            set("clipboard.keep", json!("forever")),
            "names for people are fine too"
        );
        assert_eq!(
            read("reset clipboard.keep"),
            set("clipboard.keep", json!("boot"))
        );
    }

    #[test]
    fn what_makes_no_sense_is_explained() {
        let said = |text: &str| read(text).unwrap_err();
        assert!(said("dance").contains("`dance`"));
        assert!(said("toggle twice").contains("oriel help"));
        assert!(said("show nothing").contains("home, shelf, clipboard"));
        assert!(said("theme gray").contains("Midnight, Artwork"));
        assert!(said("get no.such").contains("no.such"));
        assert!(said("set clipboard.keep long").contains("session, boot, forever"));
        assert!(said("set clipboard.enabled maybe").contains("on or off"));
        for wrong in ["fast", "0", "31", "5000 s", "inf"] {
            let said = said(&format!("set stats.interval {wrong}"));
            assert_eq!(said, "stats.interval is a number from 0.5 to 30");
        }
        assert!(said("set timers.rounds 2.5").contains("a whole number from 1 to 8"));
        assert!(said("set appearance.accent x").contains("a colour such as"));
        assert!(said("path home").contains("notes"));
    }

    #[test]
    fn settings_are_written_the_way_they_are_read() {
        let mut settings = Settings::default();
        settings.appearance.accent = "#123456".into();
        settings.launcher.pinned = vec!["One".into(), "Two".into()];
        settings.mirror.zoom = 1.3;
        let entries: Vec<_> = settings::entries().collect();
        let text = describe(&entries, &settings);
        assert_eq!(text.lines().count(), entries.len());
        assert!(text.contains("mirror.zoom 1.3\n"), "{text}");
        let mut copy = Settings::default();
        for line in text.lines() {
            // Without a value, a text or a list is empty.
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            let entry = entry(key).unwrap();
            let value = entry.parse(value).unwrap_or_else(|| panic!("{line}"));
            assert!(copy.set(key, &value), "{line}");
        }
        assert_eq!(copy, settings);
    }

    #[test]
    fn settings_can_be_changed_while_nothing_runs() {
        let root = std::env::temp_dir().join(format!("oriel-command-{}", std::process::id()));
        let folders = Folders::under(&root);
        let run = |text: &str| read(text).unwrap().alone(&folders);
        assert_eq!(run("get stats.enabled"), Ok("on".into()));
        assert_eq!(run("set stats.enabled off"), Ok(String::new()));
        assert_eq!(run("get stats.enabled"), Ok("off".into()));
        assert_eq!(run("theme snow"), Ok(String::new()));
        let mut snow = Settings::default().appearance;
        theme("snow").unwrap().apply(&mut snow);
        assert_eq!(
            run("get appearance.background_color"),
            Ok(snow.background_color)
        );
        assert_eq!(run("reset stats.enabled"), Ok(String::new()));
        assert_eq!(run("get stats.enabled"), Ok("on".into()));
        assert_eq!(
            run("path"),
            Ok(folders.settings_file().display().to_string())
        );
        assert!(run("next").unwrap_err().contains("does not run"));
        assert!(run("set general.launch_at_login on").is_err());
        // Nothing overwrites a file that somebody has to repair.
        std::fs::write(folders.settings_file(), "{").unwrap();
        let error = run("set stats.enabled off").unwrap_err();
        assert!(error.contains("settings.json"), "{error}");
        assert!(run("path").is_ok());
        let left = std::fs::read_to_string(folders.settings_file());
        assert_eq!(left.unwrap(), "{");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_are_named_in_full_for_the_other_one() {
        let here = Path::new("/home/one");
        let there = Command::from_here(&words("add a.txt /b.txt ../c"), here);
        let place = |path: &str| here.join(path).to_string_lossy().into_owned();
        assert_eq!(
            there,
            ["add".into(), place("a.txt"), place("/b.txt"), place("../c")]
        );
        let other = words("timer tea 4 min");
        assert_eq!(Command::from_here(&other, here), other);
    }
}
