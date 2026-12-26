//! Files that are written a while after what they keep has changed.

use crate::disk::Disk;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Makes a folder that only its owner can look into, unless it is there already.
pub fn make_folder(path: &Path) -> io::Result<()> {
    let mut maker = fs::DirBuilder::new();
    maker.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700);
    maker.create(path)
}

/// FNV-1a: quick, and the same from one run to the next.
pub fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Writes a file, and makes its folder if there is none. What was in the file
/// stays whole until the new text is complete.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    // Some people keep their settings elsewhere, with a link in this place.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    let mut fresh = path.clone().into_os_string();
    fresh.push(".new");
    fs::write(&fresh, text)?;
    fs::rename(&fresh, path)
}

/// What a file says, if there is one.
pub fn read(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Something that is kept in a file of its own.
pub struct Kept {
    path: PathBuf,
    /// Who writes it.
    disk: Disk,
    /// When it is to be written, if it changed.
    due: Option<f64>,
}

impl Kept {
    pub fn new(path: PathBuf, disk: &Disk) -> Self {
        Self {
            path,
            disk: disk.clone(),
            due: None,
        }
    }

    /// What the file says, if there is one.
    pub fn read(&self) -> Option<String> {
        read(&self.path)
    }

    /// Copies a file that makes no sense to a place where it stays, so that whoever
    /// wrote it can repair it.
    pub fn set_aside(&self, why: &str) {
        let mut aside = self.path.clone().into_os_string();
        aside.push(".broken");
        let done = match fs::copy(&self.path, &aside) {
            Ok(_) => format!("it is kept as {}", aside.display()),
            Err(error) => format!("it could not be kept: {error}"),
        };
        eprintln!("oriel: cannot read {}: {why}; {done}", self.path.display());
    }

    /// Has it written at a time. More changes until then are written with it.
    pub fn changed(&mut self, due: f64) {
        self.due.get_or_insert(due);
    }

    /// When it has to be written.
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    /// Has it written if it is time to.
    pub fn save(&mut self, now: f64, text: impl FnOnce() -> String) {
        if self.due.take_if(|due| *due <= now).is_some() {
            self.disk.write(&self.path, text(), || {});
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("oriel-files-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::remove_dir_all(&folder).ok();
        folder
    }

    #[test]
    fn changes_are_written_together_after_a_while() {
        let folder = folder("kept");
        let path = folder.join("deep/kept.json");
        let mut kept = Kept::new(path.clone(), &Disk::at_once());
        assert_eq!(kept.read(), None);
        kept.save(9.0, || unreachable!("nothing changed"));
        kept.changed(2.0);
        kept.changed(5.0);
        kept.save(1.0, || unreachable!("it is too early"));
        assert_eq!(kept.due(), Some(2.0), "the first change counts");
        kept.save(2.0, || "one".into());
        assert_eq!(kept.read().as_deref(), Some("one"));
        assert_eq!(kept.due(), None);
        let left = fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(left, 1, "nothing else is left behind");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn a_file_that_makes_no_sense_is_kept() {
        let folder = folder("aside");
        let path = folder.join("settings.json");
        write(&path, "{\"panel\"").unwrap();
        let mut kept = Kept::new(path.clone(), &Disk::at_once());
        kept.set_aside("it ends too early");
        kept.changed(0.0);
        kept.save(0.0, || "{}".into());
        assert_eq!(kept.read().as_deref(), Some("{}"));
        let aside = fs::read_to_string(folder.join("settings.json.broken"));
        assert_eq!(aside.unwrap(), "{\"panel\"");
        fs::write(&path, [0xFF, 0xFE, b'{', 0]).unwrap();
        assert!(kept.read().is_some(), "it is there, whatever it is");
        fs::remove_dir_all(folder).ok();
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_look_into_new_folders() {
        use std::os::unix::fs::PermissionsExt;
        let folder = folder("private");
        write(&folder.join("deep/file"), "secret").unwrap();
        for folder in [folder.join("deep"), folder.clone()] {
            let mode = fs::metadata(&folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{}", folder.display());
        }
        // One that is there already belongs to somebody who knows why.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        write(&folder.join("other"), "text").unwrap();
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        fs::remove_dir_all(folder).ok();
    }

    #[cfg(unix)]
    #[test]
    fn links_to_files_stay_links() {
        let folder = folder("links");
        let (real, link) = (folder.join("real"), folder.join("link"));
        write(&real, "one").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write(&link, "two").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "two");
        fs::remove_dir_all(folder).ok();
    }
}
