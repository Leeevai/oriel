//! Oriel: a panel below the notch, or where one would be.

// Otherwise, Windows would open a console for it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod clips;
mod command;
mod disk;
mod feeds;
mod files;
mod notes;
mod peeks;
mod translator;
mod updates;
mod web;
mod work;

use command::Command;
use oriel_platform::{Folders, Line};
use std::{
    env,
    io::{ErrorKind, Write},
    process::ExitCode,
};

#[cfg(unix)]
#[global_allocator]
static ALLOCATOR: oriel_platform::Allocator = oriel_platform::Allocator;

fn main() -> ExitCode {
    let words = env::args_os().skip(1);
    let words: Vec<String> = words
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    // Whoever adds a word wants to read something.
    if !words.is_empty() {
        oriel_platform::use_terminal();
    }
    match run(&words) {
        Ok(text) => {
            if !text.is_empty() {
                // Nobody has to read it to the end.
                writeln!(std::io::stdout(), "{text}").ok();
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("oriel: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Does what the program was started for, and returns what there is to say.
fn run(words: &[String]) -> Result<String, String> {
    let command = Command::read(words)?;
    match command {
        Command::Help => return Ok(command::HELP.into()),
        Command::Version => return Ok(concat!("Oriel ", env!("CARGO_PKG_VERSION")).into()),
        _ => {}
    }
    let folders = Folders::find();
    let here = env::current_dir().unwrap_or_default();
    // The one that runs already knows best.
    if let Ok(said) = oriel_platform::ask(&folders, &Command::from_here(words, &here)) {
        return match command {
            Command::Start { trace: true } => Err("it runs already, `oriel quit` ends it".into()),
            _ => said,
        };
    }
    match command {
        Command::Start { trace } => start(folders, trace),
        command => command.alone(&folders),
    }
}

/// Starts the program once more where it really is, if a link led here. macOS only knows
/// its bundle then, without which nobody can be asked for their calendar or the camera.
#[cfg(target_os = "macos")]
fn leave_link() {
    use std::{os::unix::process::CommandExt, process};
    let Ok(program) = oriel_platform::program() else {
        return;
    };
    if env::current_exe().is_ok_and(|here| here != program) {
        // This only comes back when it did not work.
        let words = env::args_os().skip(1);
        let error = process::Command::new(&program).args(words).exec();
        eprintln!("oriel: cannot start {}: {error}", program.display());
    }
}

/// Runs until somebody ends it.
fn start(folders: Folders, trace: bool) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    leave_link();
    let line = match Line::open(&folders) {
        Ok(line) => Some(line),
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            return Err("it runs already, but does not answer".into());
        }
        Err(error) => {
            eprintln!("oriel: commands cannot reach this one: {error}");
            None
        }
    };
    let mut app = app::App::new(folders);
    (app.trace, app.line) = (trace, line);
    oriel_platform::run(app).map(|()| String::new())
}
