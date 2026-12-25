//! Chores for working on Oriel. Run them with `cargo xtask NAME`.

mod demo;
mod film;
mod frames;
mod icon;
mod pacing;
mod sample;
mod shots;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "\
cargo xtask NAME

  docs           write docs/settings.md
  shots [DIR]    draw the pictures of the documentation
  looks [DIR] [NAME]
                 draw the panel in many situations, to look for mistakes,
                 or only in those with a name that starts like this
  limits [DIR] [NAME]
                 draw every page with settings at their limits
  heard [NAME]   write what a screen reader finds in the same situations
  film [DIR] [NAME]
                 draw every movement as a strip of frames, and every way to
                 open, to close and to change pages
  demo [DIR]     draw every frame of a short film for the README
  frames         time every frame of every movement; run it with --release
  icon           draw the icon of the program for every system
  pacing         play every movement in a window, to see how evenly frames come
";

// The one of the program, so that everything takes as long as there.
#[cfg(unix)]
#[global_allocator]
static ALLOCATOR: oriel_platform::Allocator = oriel_platform::Allocator;

fn main() -> ExitCode {
    let result = match env::args().nth(1).as_deref() {
        Some("docs") => docs(),
        Some("shots") => {
            let folder = env::args().nth(2).map(PathBuf::from);
            shots::all(&folder.unwrap_or_else(|| root().join("target/shots")))
        }
        Some(task @ ("looks" | "limits")) => {
            let folder = env::args().nth(2).map(PathBuf::from);
            let folder = folder.unwrap_or_else(|| root().join("target/looks"));
            let name = env::args().nth(3).unwrap_or_default();
            match task {
                "looks" => shots::looks(&folder, &name),
                _ => shots::limits(&folder, &name),
            }
        }
        Some("heard") => {
            shots::heard::all(&env::args().nth(2).unwrap_or_default());
            Ok(())
        }
        Some("film") => {
            let folder = env::args().nth(2).map(PathBuf::from);
            let folder = folder.unwrap_or_else(|| root().join("target/film"));
            film::all(&folder, &env::args().nth(3).unwrap_or_default())
        }
        Some("demo") => {
            let folder = env::args().nth(2).map(PathBuf::from);
            demo::all(&folder.unwrap_or_else(|| root().join("target/demo")))
        }
        Some("frames") => {
            frames::all();
            Ok(())
        }
        Some("icon") => icon::all(&root().join("packaging")),
        Some("pacing") => pacing::run().map_err(io::Error::other),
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
