//! A link to the program is as good as the program itself.
//!
//! This starts the program, which needs a screen. Only the Macs that run the tests have
//! one.
#![cfg(target_os = "macos")]

use std::{
    fs,
    os::unix::fs::symlink,
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

#[test]
fn a_link_leads_to_everything_that_comes_with_the_program() {
    let home = std::env::temp_dir().join(format!("oriel-link-{}", std::process::id()));
    let settings = home.join("Library/Application Support/Oriel/settings.json");
    let bundle = home.join("Oriel.app/Contents");
    for folder in [
        settings.parent().unwrap(),
        &bundle.join("MacOS"),
        &bundle.join("Frameworks"),
    ] {
        fs::create_dir_all(folder).unwrap();
    }
    // Not for the first time.
    fs::write(&settings, "{}").unwrap();
    let real = bundle.join("MacOS/oriel");
    fs::copy(env!("CARGO_BIN_EXE_oriel"), &real).unwrap();
    // It is enough that it is there.
    fs::write(bundle.join("Frameworks/liboriel_nowplaying.dylib"), "").unwrap();
    symlink("Oriel.app/Contents/MacOS/oriel", home.join("oriel")).unwrap();

    let oriel = |word: &str| {
        let mut command = Command::new(home.join("oriel"));
        // The whole path of a socket has to be short.
        command.current_dir(&home).env("HOME", ".").arg(word);
        command
    };
    let program = oriel("--trace").stderr(Stdio::piped()).spawn().unwrap();
    let id = program.id().to_string();
    let answered = (0..80).any(|_| {
        sleep(Duration::from_millis(250));
        oriel("get").output().unwrap().status.success()
    });
    let runs = Command::new("ps").args(["-o", "comm=", "-p", &id]).output();
    if answered {
        oriel("quit").output().unwrap();
    } else {
        Command::new("kill").args(["-9", &id]).output().unwrap();
    }
    let said = program.wait_with_output().unwrap().stderr;
    let said = String::from_utf8_lossy(&said);
    let real = real.canonicalize().unwrap();
    fs::remove_dir_all(&home).ok();

    assert!(answered, "{said}");
    assert!(!said.contains("is missing"), "{said}");
    let runs = String::from_utf8(runs.unwrap().stdout).unwrap();
    assert_eq!(
        runs.trim(),
        real.to_string_lossy(),
        "the system sees the bundle"
    );
}
