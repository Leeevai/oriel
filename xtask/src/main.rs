//! Chores for working on Oriel. Run them with `cargo xtask NAME`.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "\
cargo xtask NAME

  docs    write docs/settings.md
";

fn main() -> ExitCode {
    let result = match env::args().nth(1).as_deref() {
        Some("docs") => docs(),
        _ => {
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn docs() -> io::Result<()> {
    fs::write(
        root().join("docs/settings.md"),
        oriel_core::settings::reference(),
    )
}
