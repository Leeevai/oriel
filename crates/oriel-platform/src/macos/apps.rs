//! The applications that are installed.

use objc2_foundation::{NSFileManager, NSString};
use oriel_core::launcher::App;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Where applications are. More of them can be in folders inside of these.
const FOLDERS: [&str; 2] = ["/Applications", "/System/Applications"];
/// Applications elsewhere that people look for.
const OTHERS: [&str; 3] = [
    "/System/Library/CoreServices/Finder.app",
    "/System/Library/CoreServices/Applications/Keychain Access.app",
    "/System/Library/CoreServices/Applications/Screen Sharing.app",
];
/// How many folders inside of each other are looked through.
const DEPTH: u32 = 3;

/// Finds all applications, with their names in the language of the person. This
/// takes a moment, so it is not for the main thread.
pub(crate) fn installed() -> Vec<App> {
    let mut paths = Vec::new();
    let own = env::home_dir().map(|home| home.join("Applications"));
    for folder in FOLDERS.iter().map(PathBuf::from).chain(own) {
        look_in(&folder, DEPTH, &mut paths);
    }
    let others = OTHERS.iter().map(PathBuf::from);
    paths.extend(others.filter(|path| path.exists()));
    let manager = NSFileManager::defaultManager();
    let app = |path: PathBuf| {
        let path = path.into_os_string().into_string().ok()?;
        let name = manager.displayNameAtPath(&NSString::from_str(&path));
        let name = name.to_string();
        // Some people have the Finder show all extensions.
        let name = name.strip_suffix(".app").unwrap_or(&name).to_owned();
        Some(App { name, path })
    };
    paths.into_iter().filter_map(app).collect()
}

fn look_in(folder: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.extension().is_some_and(|extension| extension == "app") {
            found.push(path);
        } else if depth > 1 && path.is_dir() {
            look_in(&path, depth - 1, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applications_of_the_system_are_found() {
        let apps = installed();
        let calculator = apps
            .iter()
            .find(|app| app.path == "/System/Applications/Calculator.app");
        assert!(calculator.is_some_and(|app| !app.name.is_empty()));
        assert!(apps.iter().all(|app| !app.name.ends_with(".app")));
        // Those in folders are found too.
        let terminal = "/System/Applications/Utilities/Terminal.app";
        assert!(apps.iter().any(|app| app.path == terminal));
    }

    #[test]
    fn folders_that_are_not_there_have_nothing() {
        let mut found = Vec::new();
        look_in(Path::new("/nonexistent"), DEPTH, &mut found);
        assert!(found.is_empty());
    }
}
