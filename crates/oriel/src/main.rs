//! Oriel: a panel below the notch, or where one would be.

mod app;
mod clips;
mod feeds;
mod files;
mod notes;
mod translator;
mod web;

use std::process::ExitCode;

fn main() -> ExitCode {
    let folders = oriel_platform::Folders::find();
    let mut app = app::App::new(folders);
    // `--trace` says on the error output what the program hears and does.
    app.trace = std::env::args().skip(1).any(|arg| arg == "--trace");
    match oriel_platform::run(app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("oriel: {error}");
            ExitCode::FAILURE
        }
    }
}
