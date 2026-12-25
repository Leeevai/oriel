//! Files that say what an application is: `.desktop` files.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// One of these files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Entry {
    pub path: PathBuf,
    /// The name of the file without its extension, with folders before it.
    pub id: String,
    pub name: String,
    pub icon: String,
    /// What starts the application, with places for files.
    pub exec: String,
    pub terminal: bool,
    /// Whether it is meant to be found in a list of applications here.
    pub listed: bool,
    /// What the windows of the application are called.
    pub class: String,
}

/// The folders that can have applications, icons and more in them. What is in an
/// earlier one counts more.
pub(crate) fn data_folders() -> Vec<PathBuf> {
    let var = |name: &str| env::var_os(name).filter(|value| !value.is_empty());
    let home = env::home_dir().unwrap_or_default();
    let own = var("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    let shared = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut folders = vec![own.clone()];
    folders.extend(env::split_paths(&shared));
    // Not every session says that these are there.
    folders.push(own.join("flatpak/exports/share"));
    folders.push("/var/lib/flatpak/exports/share".into());
    folders.push("/var/lib/snapd/desktop".into());
    let mut known = Vec::new();
    folders.retain(|folder| {
        let new = folder.is_absolute() && !known.contains(folder);
        known.push(folder.clone());
        new
    });
    folders
}

/// All applications in some folders. Those that another one replaces are left out.
pub(crate) fn all(folders: &[PathBuf]) -> Vec<Entry> {
    let (languages, desktops) = (languages(), desktops());
    let mut found: Vec<Entry> = Vec::new();
    for folder in folders {
        let root = folder.join("applications");
        let mut paths = Vec::new();
        look_in(&root, 3, &mut paths);
        paths.sort();
        for path in paths {
            let Some(id) = id(&root, &path) else {
                continue;
            };
            if found.iter().any(|entry| entry.id == id) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let mut entry = parse(&text, &languages, &desktops);
            (entry.path, entry.id) = (path, id);
            found.push(entry);
        }
    }
    found
}

/// Reads one of these files.
pub(crate) fn read(path: &Path) -> Option<Entry> {
    let text = fs::read_to_string(path).ok()?;
    let mut entry = parse(&text, &languages(), &desktops());
    entry.path = path.to_owned();
    entry.id = path.file_stem()?.to_str()?.to_owned();
    Some(entry)
}

/// Finds the application that a player, a window or a file names.
pub(crate) fn find(folders: &[PathBuf], id: &str) -> Option<Entry> {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    if id.is_empty() {
        return None;
    }
    let file = |folder: &PathBuf| folder.join("applications").join(format!("{id}.desktop"));
    let direct = folders.iter().find_map(|folder| read(&file(folder)));
    direct.or_else(|| {
        let wanted = id.to_lowercase();
        let entries = all(folders);
        let same = |name: &str| name.to_lowercase() == wanted;
        let last = |name: &str| same(name.rsplit('.').next().unwrap_or(name));
        let by = |test: &dyn Fn(&Entry) -> bool| entries.iter().find(|entry| test(entry));
        by(&|entry| same(&entry.id))
            .or_else(|| by(&|entry| same(&entry.class)))
            .or_else(|| by(&|entry| last(&entry.id)))
            .or_else(|| by(&|entry| same(&entry.name)))
            .cloned()
    })
}

fn look_in(folder: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|end| end == "desktop") {
            found.push(path);
        } else if depth > 1 && path.is_dir() {
            look_in(&path, depth - 1, found);
        }
    }
}

/// The name that others know an entry by.
fn id(root: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(root).ok()?.with_extension("");
    Some(inside.to_str()?.replace('/', "-"))
}

/// The languages of the person, the best first, as these files write them.
fn languages() -> Vec<String> {
    let set = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let locale = set("LC_ALL")
        .or_else(|| set("LC_MESSAGES"))
        .or_else(|| set("LANG"));
    let wanted = match (set("LANGUAGE"), locale) {
        (Some(list), _) => list,
        (None, Some(locale)) => locale,
        (None, None) => return Vec::new(),
    };
    let mut languages = Vec::new();
    for locale in wanted.split(':') {
        let locale = locale.split(['.', '@']).next().unwrap_or(locale);
        languages.push(locale.to_owned());
        if let Some((language, _)) = locale.split_once('_') {
            languages.push(language.to_owned());
        }
    }
    languages
}

/// What the session calls itself, such as GNOME.
fn desktops() -> Vec<String> {
    let names = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    names.split(':').map(str::to_owned).collect()
}

fn parse(text: &str, languages: &[String], desktops: &[String]) -> Entry {
    let mut entry = Entry {
        listed: true,
        ..Entry::default()
    };
    let mut kind = "";
    // How good the language of the name is. Lower is better.
    let mut rank = usize::MAX;
    let mut inside = false;
    let lists = |value: &str| {
        let mut names = value.split(';').filter(|name| !name.is_empty());
        names.any(|name| desktops.iter().any(|desktop| desktop == name))
    };
    for line in text.lines().map(str::trim) {
        if let Some(title) = line.strip_prefix('[') {
            // Other groups are about actions.
            inside = title == "Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let yes = value == "true";
        match key {
            "Type" => kind = value,
            "Icon" => entry.icon = value.into(),
            "Exec" => entry.exec = unescape(value),
            "Terminal" => entry.terminal = yes,
            "StartupWMClass" => entry.class = value.into(),
            "NoDisplay" | "Hidden" if yes => entry.listed = false,
            "OnlyShowIn" if !lists(value) => entry.listed = false,
            "NotShowIn" if lists(value) => entry.listed = false,
            _ => {}
        }
        let language = match key.strip_prefix("Name") {
            Some("") => Some(languages.len()),
            Some(rest) => rest
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|name| languages.iter().position(|language| language == name)),
            None => None,
        };
        if let Some(better) = language.filter(|language| *language < rank) {
            rank = better;
            entry.name = unescape(value);
        }
    }
    entry.listed &= kind == "Application" && !entry.name.is_empty() && !entry.exec.is_empty();
    entry
}

/// A value in which some characters are written with a backslash.
fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('\\') => text.push('\\'),
            Some(other) => text.extend(['\\', other]),
            None => text.push('\\'),
        }
    }
    text
}

impl Entry {
    /// The program and what it gets, for opening some files.
    pub fn command(&self, files: &[String]) -> Vec<String> {
        let mut words = Vec::new();
        for word in split(&self.exec) {
            match word.as_str() {
                "%f" | "%u" => words.extend(files.first().cloned()),
                "%F" | "%U" => words.extend(files.iter().cloned()),
                "%i" if !self.icon.is_empty() => {
                    words.extend(["--icon".to_owned(), self.icon.clone()]);
                }
                "%i" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
                _ => words.push(self.fill(&word, files)),
            }
        }
        words
    }

    /// A word that has one of the places inside of it.
    fn fill(&self, word: &str, files: &[String]) -> String {
        let mut filled = String::new();
        let mut chars = word.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                filled.push(c);
                continue;
            }
            match chars.next() {
                Some('%') => filled.push('%'),
                Some('c') => filled += &self.name,
                Some('k') => filled += &self.path.to_string_lossy(),
                Some('f' | 'F' | 'u' | 'U') => filled += files.first().map_or("", String::as_str),
                _ => {}
            }
        }
        filled
    }
}

/// The words of a command, of which some are in quotes.
fn split(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().extend(chars.next()),
            ' ' | '\t' | '\n' if !quoted => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: &str = "\
[Desktop Entry]
Type=Application
Name=Player
Name[de]=Abspieler
Name[pt_BR]=Tocador
Icon=org.example.Player
Exec=player --open %U
StartupWMClass=player-window
NotShowIn=XFCE;

[Desktop Action next]
Name=Next song
Exec=player --next
";

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|&word| word.to_owned()).collect()
    }

    #[test]
    fn an_entry_is_in_the_language_of_the_person() {
        let name = |languages: &[&str]| parse(PLAYER, &strings(languages), &[]).name;
        assert_eq!(name(&["de_AT", "de"]), "Abspieler");
        assert_eq!(name(&["pt_BR", "pt"]), "Tocador");
        assert_eq!(name(&["pt_PT", "pt"]), "Player");
        assert_eq!(name(&["fr", "de"]), "Abspieler");
        assert_eq!(name(&[]), "Player");
    }

    #[test]
    fn entries_that_are_for_others_are_not_listed() {
        let listed = |more: &str, desktop: &str| {
            let text = PLAYER.replace("NotShowIn=XFCE;", more);
            parse(&text, &[], &strings(&[desktop])).listed
        };
        assert!(listed("", "GNOME"));
        assert!(!listed("NoDisplay=true", "GNOME"));
        assert!(!listed("Hidden=true", "GNOME"));
        assert!(!listed("OnlyShowIn=KDE;", "GNOME"));
        assert!(listed("OnlyShowIn=GNOME;KDE;", "GNOME"));
        assert!(!listed("NotShowIn=XFCE;", "XFCE"));
        assert!(!parse("[Desktop Entry]\nType=Link\nName=A", &[], &[]).listed);
    }

    #[test]
    fn a_command_gets_the_files() {
        let command = |exec: &str, files: &[&str]| {
            let entry = Entry {
                exec: exec.into(),
                name: "An App".into(),
                icon: "app".into(),
                ..Entry::default()
            };
            entry.command(&strings(files))
        };
        assert_eq!(command("app %U", &["/a b", "/c"]), ["app", "/a b", "/c"]);
        assert_eq!(command("app %f", &[]), ["app"]);
        assert_eq!(command("app --file=%f", &["/a"]), ["app", "--file=/a"]);
        assert_eq!(
            command("app %i -t %c", &[]),
            ["app", "--icon", "app", "-t", "An App"]
        );
        assert_eq!(
            command("\"/opt/My App/app\" 100%%", &[]),
            ["/opt/My App/app", "100%"]
        );
        assert_eq!(
            command(r#"sh -c "echo \"a\" \$b""#, &[]),
            ["sh", "-c", "echo \"a\" $b"]
        );
        assert_eq!(command("app \"\"", &[]), ["app", ""]);
    }

    #[test]
    fn applications_are_found_by_what_others_call_them() {
        let root = env::temp_dir().join(format!("oriel-entries-{}", std::process::id()));
        let (own, shared) = (root.join("own"), root.join("shared"));
        for folder in [&own, &shared] {
            fs::create_dir_all(folder.join("applications/kde")).unwrap();
        }
        let write = |folder: &Path, name: &str, text: &str| {
            fs::write(folder.join("applications").join(name), text).unwrap();
        };
        write(&shared, "org.example.Player.desktop", PLAYER);
        write(
            &shared,
            "kde/tool.desktop",
            "[Desktop Entry]\nType=Application\nName=Tool\nExec=t",
        );
        write(&shared, "notes.txt", "nothing");
        let mine = PLAYER.replace("Name=Player", "Name=Mine");
        write(&own, "org.example.Player.desktop", &mine);
        let folders = [own, shared];
        let all = all(&folders);
        let known: Vec<_> = all.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(known, ["org.example.Player", "kde-tool"]);
        let name = |id: &str| find(&folders, id).map(|entry| entry.id);
        assert_eq!(all[0].class, "player-window");
        for id in [
            "org.example.Player",
            "org.example.player.desktop",
            "Player-Window",
            "player",
        ] {
            assert_eq!(name(id).as_deref(), Some("org.example.Player"), "{id}");
        }
        assert_eq!(name("nothing"), None);
        assert_eq!(name(""), None);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn values_can_have_escapes() {
        assert_eq!(unescape(r"a\sb\\c\q"), r"a b\c\q");
        assert_eq!(unescape("end\\"), "end\\");
    }
}
