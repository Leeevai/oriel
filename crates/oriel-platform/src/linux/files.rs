//! Opening, showing, deleting and sending files.

use super::{entries, formats};
use crate::zone;
use std::{
    env, fs, io,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Starts a program that goes on by itself, with the shell in between so that
/// nobody has to wait for its end.
pub(crate) fn start(words: &[String], token: Option<&str>) -> io::Result<()> {
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", "\"$@\" &", "sh"])
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    if let Some(home) = env::home_dir() {
        shell.current_dir(home);
    }
    if let Some(token) = token {
        // It says that the person wants the new window in front.
        shell.env("XDG_ACTIVATION_TOKEN", token);
        shell.env("DESKTOP_STARTUP_ID", token);
    }
    shell.status().map(drop)
}

fn has(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| folder.join(program).is_file())
}

/// Opens a file or a link with the application for it, or starts an application.
pub(crate) fn open(what: &str, token: Option<&str>) {
    let entry = what
        .ends_with(".desktop")
        .then(|| entries::read(Path::new(what)))
        .flatten();
    let words = match entry {
        Some(entry) => {
            let mut words = entry.command(&[]);
            if entry.terminal {
                words.splice(0..0, terminal());
            }
            words
        }
        None => vec!["xdg-open".into(), what.into()],
    };
    if let Err(error) = start(&words, token) {
        eprintln!("oriel: cannot open {what}: {error}");
    }
}

/// Plays the sound for a timer that is over, which most desktops have.
pub(crate) fn ring() {
    const SOUND: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";
    const KNOWN: [&[&str]; 4] = [
        &["canberra-gtk-play", "-i", "complete"],
        &["pw-play", SOUND],
        &["paplay", SOUND],
        &["ffplay", "-nodisp", "-autoexit", SOUND],
    ];
    if let Some(words) = KNOWN.iter().find(|words| has(words[0])) {
        let words: Vec<_> = words.iter().map(|&word| word.to_owned()).collect();
        start(&words, None).ok();
    }
}

/// What opens a terminal for a program that needs one.
fn terminal() -> Vec<String> {
    const KNOWN: [(&str, &str); 9] = [
        ("xdg-terminal-exec", ""),
        ("ptyxis", "--"),
        ("kgx", "--"),
        ("gnome-terminal", "--"),
        ("konsole", "-e"),
        ("foot", ""),
        ("kitty", ""),
        ("alacritty", "-e"),
        ("xterm", "-e"),
    ];
    let found = KNOWN.iter().find(|(program, _)| has(program));
    let (program, option) = found.unwrap_or(&("xterm", "-e"));
    let words = [*program, *option].into_iter();
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Offers files to other devices, with the first program for that which is there.
pub(crate) fn share(paths: &[String]) -> Result<(), String> {
    const KNOWN: [(&str, &[&str]); 7] = [
        ("localsend_app", &[]),
        ("localsend", &[]),
        ("org.localsend.localsend_app", &[]),
        ("packet", &[]),
        ("kdeconnect-handler", &[]),
        ("bluetooth-sendto", &[]),
        ("bluedevil-sendfile", &["-u"]),
    ];
    let folder = Path::new("/var/lib/flatpak/exports/bin");
    let (program, options) = KNOWN
        .iter()
        .find(|(program, _)| has(program) || folder.join(program).is_file())
        .ok_or("Needs LocalSend or KDE Connect")?;
    let mut words = vec![if has(program) {
        (*program).to_owned()
    } else {
        folder.join(program).to_string_lossy().into_owned()
    }];
    for path in paths {
        words.extend(options.iter().map(|&option| option.to_owned()));
        words.push(path.clone());
    }
    start(&words, None).map_err(|error| error.to_string())
}

/// Moves a file to the trash, from where file managers can bring it back.
pub(crate) fn trash(path: &str) -> Result<(), String> {
    let data = entries::data_folders();
    let home = data.first().ok_or("there is no home folder")?.join("Trash");
    let user = rustix::process::getuid().as_raw();
    move_to_trash(Path::new(path), &home, user).map_err(|error| error.to_string())
}

fn move_to_trash(path: &Path, home: &Path, user: u32) -> io::Result<()> {
    let device = fs::symlink_metadata(path)?.dev();
    fs::create_dir_all(home.parent().unwrap_or(home))?;
    let (trash, base) = if fs::metadata(home.parent().unwrap_or(home))?.dev() == device {
        (home.to_owned(), None)
    } else {
        // Every other disk has a trash of its own, so that nothing is copied.
        let top = path
            .ancestors()
            .skip(1)
            .take_while(|folder| fs::metadata(folder).is_ok_and(|about| about.dev() == device))
            .last()
            .ok_or(io::ErrorKind::NotFound)?;
        (top.join(format!(".Trash-{user}")), Some(top))
    };
    let (files, notes) = (trash.join("files"), trash.join("info"));
    for folder in [&files, &notes] {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(folder)?;
    }
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let from = base
        .and_then(|top| path.strip_prefix(top).ok())
        .unwrap_or(path);
    let link = formats::uri(&from.to_string_lossy());
    let note = format!(
        "[Trash Info]\nPath={}\nDeletionDate={:.0}\n",
        link.trim_start_matches("file://"),
        zone::now(),
    );
    let mut number = 1;
    loop {
        // Something with the same name may be there already.
        let mut name = PathBuf::from(name);
        if number > 1 {
            let end = name
                .extension()
                .map(|end| format!(".{}", end.to_string_lossy()));
            let stem = name.file_stem().unwrap_or_default().to_string_lossy();
            name = format!("{stem}.{number}{}", end.unwrap_or_default()).into();
        }
        number += 1;
        let mut about = notes.join(&name).into_os_string();
        about.push(".trashinfo");
        // Whoever makes this file has the name.
        match fs::File::create_new(&about) {
            Ok(file) => {
                let moved = io::Write::write_all(&mut &file, note.as_bytes())
                    .and_then(|()| fs::rename(path, files.join(&name)));
                if moved.is_err() {
                    fs::remove_file(&about).ok();
                }
                return moved;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trash_remembers_where_files_were() {
        let root = env::temp_dir().join(format!("oriel-trash-{}", std::process::id()));
        let (work, home) = (root.join("work folder"), root.join("data/Trash"));
        fs::create_dir_all(&work).unwrap();
        for text in ["one", "two", "three"] {
            let path = work.join("a.txt");
            fs::write(&path, text).unwrap();
            move_to_trash(&path, &home, 1000).unwrap();
            assert!(!path.exists());
        }
        let read = |path: &str| fs::read_to_string(home.join(path)).unwrap();
        assert_eq!(read("files/a.txt"), "one");
        assert_eq!(read("files/a.2.txt"), "two");
        assert_eq!(read("files/a.3.txt"), "three");
        let note = read("info/a.2.txt.trashinfo");
        let from = formats::uri(work.join("a.txt").to_str().unwrap());
        let from = from.trim_start_matches("file://");
        let (begin, day) = note.split_once("DeletionDate=").unwrap();
        assert_eq!(begin, format!("[Trash Info]\nPath={from}\n"));
        // By the clock here, and without parts of a second.
        assert_eq!(day.len(), "2026-12-25T18:30:00\n".len(), "{day}");
        let day: jiff::civil::DateTime = day.trim_end().parse().unwrap();
        assert!((0..60).contains(&zone::now().duration_since(day).as_secs()));
        assert!(from.contains("work%20folder"));
        assert!(move_to_trash(&work.join("a.txt"), &home, 1000).is_err());
        assert_eq!(fs::read_dir(home.join("info")).unwrap().count(), 3);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn programs_that_are_started_go_on_alone() {
        let file = env::temp_dir().join(format!("oriel-started-{}", std::process::id()));
        let words = ["touch".to_owned(), file.to_string_lossy().into_owned()];
        start(&words, None).unwrap();
        let there = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            file.exists()
        });
        assert!(there);
        fs::remove_file(&file).ok();
        assert!(has("sh") && !has("no such program"));
    }
}
