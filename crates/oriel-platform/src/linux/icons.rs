//! Icons by name, as the icon themes of the desktop have them.

use oriel_draw::{Picture, Pixmap};
use resvg::{
    tiny_skia::{Pixmap as Drawn, Transform},
    usvg::{Options, Resolvers, Tree},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// What a picture that can have any size counts as being too large, in pixels.
const DRAWING: u32 = 8;
/// What a picture that is too small counts as being too large.
const SMALL: u32 = 10_000;

/// The icons that can be found.
pub(crate) struct Icons {
    themes: Vec<Theme>,
    /// Folders with icons that belong to no theme.
    others: Vec<PathBuf>,
}

/// One theme: the folders in it, with the size that the pictures there have.
struct Theme {
    folders: Vec<(PathBuf, u32)>,
}

impl Icons {
    /// Looks for the theme that was chosen, those it builds upon, and the one
    /// where applications put their own icons.
    pub fn load(data: &[PathBuf]) -> Self {
        Self::with_theme(data, chosen_theme())
    }

    fn with_theme(data: &[PathBuf], chosen: Option<String>) -> Self {
        let own = env::home_dir().map(|home| home.join(".icons"));
        let roots: Vec<_> = own
            .into_iter()
            .chain(data.iter().map(|folder| folder.join("icons")))
            .collect();
        let mut names: Vec<String> = chosen.into_iter().collect();
        let mut themes = Vec::new();
        let mut at = 0;
        while let Some(name) = names.get(at).cloned() {
            at += 1;
            let (theme, parents) = Theme::load(&roots, &name);
            themes.push(theme);
            for parent in parents {
                if parent != "hicolor" && !names.contains(&parent) {
                    names.push(parent);
                }
            }
        }
        themes.push(Theme::load(&roots, "hicolor").0);
        let others = data.iter().map(|folder| folder.join("pixmaps"));
        Self {
            themes,
            others: others.chain(roots).collect(),
        }
    }

    /// The best file for an icon that is shown `side` pixels wide.
    pub fn find(&self, name: &str, side: u32) -> Option<PathBuf> {
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|path| path.is_file());
        }
        // Some write the name of a file.
        let plain = ["png", "svg", "xpm"]
            .iter()
            .find_map(|end| name.strip_suffix(end)?.strip_suffix('.'));
        let name = plain.unwrap_or(name);
        if name.is_empty() || name.contains('/') {
            return None;
        }
        let in_theme = self.themes.iter().find_map(|theme| theme.find(name, side));
        in_theme.or_else(|| {
            let ends = ["png", "svg"];
            let files = |folder: &PathBuf| ends.map(|end| folder.join(format!("{name}.{end}")));
            self.others
                .iter()
                .flat_map(files)
                .find(|path| path.is_file())
        })
    }
}

impl Theme {
    /// Reads what a theme says about itself, and the themes it builds upon.
    fn load(roots: &[PathBuf], name: &str) -> (Self, Vec<String>) {
        let places: Vec<_> = roots.iter().map(|root| root.join(name)).collect();
        let index = places
            .iter()
            .find_map(|place| fs::read_to_string(place.join("index.theme")).ok());
        let mut folders = Vec::new();
        let mut parents = Vec::new();
        let (mut folder, mut size, mut scale) = (String::new(), 0, 1);
        let mut add = |folder: &str, side: u32| {
            if side > 0 {
                folders.extend(places.iter().map(|place| (place.join(folder), side)));
            }
        };
        for line in index.unwrap_or_default().lines().map(str::trim) {
            if let Some(title) = line.strip_prefix('[') {
                add(&folder, size * scale);
                folder = title.trim_end_matches(']').to_owned();
                (size, scale) = (0, 1);
            } else if let Some((key, value)) = line.split_once('=') {
                let value = value.trim();
                match key.trim() {
                    "Size" => size = value.parse().unwrap_or(0),
                    "Scale" => scale = value.parse().unwrap_or(1),
                    "Inherits" => {
                        parents = value.split(',').map(|name| name.trim().into()).collect()
                    }
                    _ => {}
                }
            }
        }
        add(&folder, size * scale);
        folders.retain(|(folder, _)| folder.is_dir());
        (Self { folders }, parents)
    }

    fn find(&self, name: &str, side: u32) -> Option<PathBuf> {
        let mut best: Option<(u32, PathBuf)> = None;
        for (folder, size) in &self.folders {
            let picture = size
                .checked_sub(side)
                .unwrap_or(SMALL + side - size.min(&side));
            for (end, cost) in [("png", picture), ("svg", DRAWING)] {
                if best.as_ref().is_some_and(|(least, _)| *least <= cost) {
                    continue;
                }
                let path = folder.join(format!("{name}.{end}"));
                if path.is_file() {
                    best = Some((cost, path));
                }
            }
        }
        best.map(|(_, path)| path)
    }
}

/// The theme that the person chose for the desktop.
fn chosen_theme() -> Option<String> {
    let settings = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let settings = settings.or_else(|| Some(env::home_dir()?.join(".config")))?;
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let read = |file: &str, group: &str, key: &str| {
        let text = fs::read_to_string(settings.join(file)).ok()?;
        value(&text, group, key)
    };
    let from_kde = || read("kdeglobals", "Icons", "Theme");
    let from_gtk = || {
        ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
            .iter()
            .find_map(|file| read(file, "Settings", "gtk-icon-theme-name"))
    };
    let from_gnome = || {
        let schema = ["get", "org.gnome.desktop.interface", "icon-theme"];
        let answer = Command::new("gsettings").args(schema).output().ok()?;
        let name = String::from_utf8(answer.stdout).ok()?;
        let name = name.trim().trim_matches('\'');
        (!name.is_empty()).then(|| name.to_owned())
    };
    if desktop.contains("KDE") {
        from_kde().or_else(from_gtk)
    } else {
        from_gnome().or_else(from_gtk)
    }
}

/// A value in a file that has groups of them.
fn value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    text.lines().map(str::trim).find_map(|line| {
        if let Some(title) = line.strip_prefix('[') {
            inside = title.trim_end_matches(']') == group;
            return None;
        }
        let (name, value) = line.split_once('=').filter(|_| inside)?;
        let value = value.trim().trim_matches('"');
        (name.trim() == key && !value.is_empty()).then(|| value.to_owned())
    })
}

/// Reads a picture from a file, at most `side` pixels wide and high.
pub(crate) fn read(path: &Path, side: usize) -> Option<Picture> {
    let bytes = fs::read(path).ok()?;
    if path.extension().is_some_and(|end| end == "svg") {
        draw(&bytes, side)
    } else {
        Picture::decode(&bytes, side)
    }
}

/// Draws a picture that can have any size.
fn draw(bytes: &[u8], side: usize) -> Option<Picture> {
    let tree = Tree::from_data(bytes, &Options::default(), &Resolvers::default()).ok()?;
    let size = tree.size();
    let scale = side as f32 / size.width().max(size.height());
    let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
    let mut drawn = Drawn::new(pixels(size.width()), pixels(size.height()))?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut drawn.as_mut(),
    );
    let (width, height) = (drawn.width() as usize, drawn.height() as usize);
    let (words, _) = drawn.data().as_chunks();
    let word = |&[red, green, blue, alpha]: &[u8; 4]| u32::from_be_bytes([alpha, red, green, blue]);
    let words = words.iter().map(word).collect();
    Some(Picture::new(Pixmap::from_pixels(width, height, words)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons(name: &str, theme: &str, files: &[&str]) -> (Icons, PathBuf) {
        let root = env::temp_dir().join(format!("oriel-icons-{name}-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "icons/hicolor/index.theme",
            "[Icon Theme]\nName=Hicolor\n[48x48/apps]\nSize=48\n[48x48@2/apps]\nSize=48\nScale=2\n\
             [256x256/apps]\nSize=256\n[scalable/apps]\nSize=128\nType=Scalable\n",
        );
        write(
            "icons/Nice/index.theme",
            "[Icon Theme]\nName=Nice\nInherits=Base, hicolor\n[apps/32]\nSize=32\n",
        );
        write(
            "icons/Base/index.theme",
            "[Icon Theme]\nName=Base\n[apps]\nSize=64\n",
        );
        for file in files {
            write(file, "");
        }
        let icons = Icons::with_theme(std::slice::from_ref(&root), Some(theme.into()));
        (icons, root)
    }

    #[test]
    fn the_size_that_fits_best_is_taken() {
        let files = [
            "icons/hicolor/48x48/apps/a.png",
            "icons/hicolor/48x48@2/apps/a.png",
            "icons/hicolor/256x256/apps/a.png",
            "icons/hicolor/256x256/apps/b.png",
            "icons/hicolor/scalable/apps/b.svg",
            "icons/hicolor/48x48/apps/c.png",
            "pixmaps/d.png",
        ];
        let (icons, root) = icons("sizes", "none", &files);
        let find = |name: &str, side: u32| {
            let path = icons.find(name, side)?;
            Some(path.strip_prefix(&root).unwrap().to_str()?.to_owned())
        };
        assert_eq!(find("a", 48).as_deref(), Some(files[0]));
        assert_eq!(find("a", 64).as_deref(), Some(files[1]));
        assert_eq!(find("a", 200).as_deref(), Some(files[2]));
        assert_eq!(find("b", 64).as_deref(), Some(files[4]), "drawn is better");
        assert_eq!(find("c", 64).as_deref(), Some(files[5]), "it has no other");
        assert_eq!(find("c.png", 64).as_deref(), Some(files[5]));
        assert_eq!(find("d", 64).as_deref(), Some(files[6]));
        assert_eq!(find("e", 64), None);
        assert_eq!(find("../a", 64), None);
        let whole = root.join(files[6]);
        assert_eq!(icons.find(whole.to_str().unwrap(), 9), Some(whole));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_chosen_theme_comes_first_and_then_those_it_builds_upon() {
        let files = [
            "icons/Nice/apps/32/a.png",
            "icons/Base/apps/b.svg",
            "icons/hicolor/48x48/apps/a.png",
            "icons/hicolor/48x48/apps/b.png",
            "icons/hicolor/48x48/apps/c.png",
        ];
        let (icons, root) = icons("themes", "Nice", &files);
        let find = |name: &str| icons.find(name, 48);
        assert_eq!(find("a"), Some(root.join(files[0])));
        assert_eq!(find("b"), Some(root.join(files[1])));
        assert_eq!(find("c"), Some(root.join(files[4])));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn settings_have_groups() {
        let text = "[General]\nTheme=no\n[Icons]\nTheme=\"Papirus Dark\"\n";
        assert_eq!(
            value(text, "Icons", "Theme").as_deref(),
            Some("Papirus Dark")
        );
        assert_eq!(value(text, "Icons", "Other"), None);
        assert_eq!(value(text, "Fonts", "Theme"), None);
    }

    #[test]
    fn drawings_get_the_size_that_is_asked_for() {
        let drawing = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect width="20" height="10" fill="#ff8000"/></svg>"##;
        let picture = draw(drawing, 40).unwrap();
        let pixels = picture.pixels();
        assert_eq!((pixels.width(), pixels.height()), (40, 20));
        assert_eq!(pixels.row(10)[20], 0xFFFF_8000);
        assert!(draw(b"not a drawing", 40).is_none());
    }
}
