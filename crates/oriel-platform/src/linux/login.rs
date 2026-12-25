//! Starting with the session, through a file in the autostart folder.

use super::ID;
use std::{env, fs, io, path::PathBuf};

fn file() -> Option<PathBuf> {
    let settings = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let settings = settings.or_else(|| Some(env::home_dir()?.join(".config")))?;
    Some(settings.join(format!("autostart/{ID}.desktop")))
}

/// Whether the program starts with the session.
pub(crate) fn is_on() -> bool {
    file().is_some_and(|file| file.is_file())
}

/// Puts the file there, or takes it away.
pub(crate) fn set(on: bool) -> Result<(), String> {
    let file = file().ok_or("there is no home folder")?;
    let done = if on {
        let program = env::current_exe().map_err(|error| error.to_string())?;
        write(&file, &program.to_string_lossy())
    } else {
        fs::remove_file(&file).or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(error),
        })
    };
    done.map_err(|error| error.to_string())
}

fn write(file: &PathBuf, program: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', '\\', c]),
            '%' => quoted += "%%",
            c => quoted.push(c),
        }
    }
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Oriel\nIcon={ID}\nExec=\"{quoted}\"\n\
         NoDisplay=true\nX-GNOME-Autostart-enabled=true\n"
    );
    fs::write(file, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::entries;

    #[test]
    fn the_file_starts_this_program() {
        let file = env::temp_dir().join(format!("oriel-login-{}.desktop", std::process::id()));
        for program in ["/opt/Ori el/oriel", "/a$b/50%"] {
            write(&file, program).unwrap();
            let entry = entries::read(&file).unwrap();
            assert_eq!(entry.name, "Oriel");
            assert_eq!(entry.command(&[]), [program]);
        }
        fs::remove_file(&file).ok();
    }
}
