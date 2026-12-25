//! What was changed last is kept, however the program is ended.
//!
//! This starts the program itself, which needs a screen. Only the Macs that run
//! the tests have one.
#![cfg(target_os = "macos")]

use std::{
    fs,
    path::Path,
    process::{Child, Command},
    thread::sleep,
    time::Duration,
};

/// Oriel in a home of its own.
fn oriel(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_oriel"));
    // The whole path of a socket has to be short.
    command.current_dir(home).env("HOME", ".");
    command
}

/// Changes a setting, ends the program with `end`, and returns what was kept.
fn kept_after(name: &str, end: impl FnOnce(&Path, &Child)) -> String {
    let home = std::env::temp_dir().join(format!("oriel-{name}-{}", std::process::id()));
    let settings = home.join("Library/Application Support/Oriel/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    // Not for the first time.
    fs::write(&settings, "{}").unwrap();
    let mut program = oriel(&home).spawn().unwrap();
    let answers = || oriel(&home).arg("get").output().unwrap().status.success();
    let answered = (0..80).any(|_| {
        sleep(Duration::from_millis(250));
        answers()
    });
    let set = oriel(&home).args(["set", "panel.width", "612"]).output();
    end(&home, &program);
    if !answered {
        program.kill().ok();
    }
    program.wait().unwrap();
    let kept = fs::read_to_string(&settings).unwrap();
    fs::remove_dir_all(&home).ok();
    assert!(answered && set.unwrap().status.success());
    kept
}

#[test]
fn quitting_keeps_the_last_change() {
    let kept = kept_after("quit", |home, _| {
        oriel(home).arg("quit").output().unwrap();
    });
    assert!(kept.contains("612"), "{kept}");
}

#[test]
fn a_signal_keeps_the_last_change() {
    let kept = kept_after("signal", |_, program| {
        let id = program.id().to_string();
        Command::new("kill").arg(id).output().unwrap();
    });
    assert!(kept.contains("612"), "{kept}");
}
