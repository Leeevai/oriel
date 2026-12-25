//! Oriel: a panel below the notch, or where one would be.

mod app;

use std::process::ExitCode;

fn main() -> ExitCode {
    let folders = oriel_platform::Folders::find();
    let app = app::App::new(folders);
    match oriel_platform::run(app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("oriel: {error}");
            ExitCode::FAILURE
        }
    }
}
