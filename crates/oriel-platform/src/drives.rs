//! How much the drives of the computer read and write.

#[cfg(windows)]
use crate::windows::drives as system;
use oriel_core::stats::Flow;
use std::time::Instant;

/// Remembers how much it was the last time.
#[derive(Default)]
pub(crate) struct Drives {
    last: Option<(Instant, Flow)>,
}

impl Drives {
    /// Bytes per second since the last time.
    pub fn read(&mut self) -> Option<Flow> {
        let (now, total) = (Instant::now(), system::total()?);
        let (then, before) = self.last.replace((now, total))?;
        let seconds = (now - then).as_secs_f64().max(0.001);
        // A drive that was taken away takes its numbers with it.
        let rate = |now: f64, before: f64| (now - before).max(0.0) / seconds;
        Some(Flow {
            incoming: rate(total.incoming, before.incoming),
            outgoing: rate(total.outgoing, before.outgoing),
        })
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::Flow;
    use crate::macos::registry;

    /// What all drives have read and written since they were found.
    pub(super) fn total() -> Option<Flow> {
        let drives = registry::parts(c"IOBlockStorageDriver");
        let all = drives.iter().filter_map(|drive| {
            let numbers = drive.numbers("Statistics")?;
            Some(Flow {
                incoming: numbers.get("Bytes (Read)")?,
                outgoing: numbers.get("Bytes (Write)")?,
            })
        });
        all.reduce(|all, one| Flow {
            incoming: all.incoming + one.incoming,
            outgoing: all.outgoing + one.outgoing,
        })
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::Flow;
    use std::{fs, path::Path};

    /// What all drives have read and written since they were found.
    pub(super) fn total() -> Option<Flow> {
        total_in(Path::new("/sys/block"))
    }

    fn total_in(folder: &Path) -> Option<Flow> {
        let entries = fs::read_dir(folder).ok()?.flatten();
        let drives = entries.map(|entry| entry.path());
        // The others are made of these, such as a volume that is encrypted.
        let drives = drives.filter(|drive| drive.join("device").exists());
        let all = drives.filter_map(|drive| read(&fs::read_to_string(drive.join("stat")).ok()?));
        all.reduce(|all, one| Flow {
            incoming: all.incoming + one.incoming,
            outgoing: all.outgoing + one.outgoing,
        })
    }

    /// Reads the third and the seventh number, which count pieces of 512 bytes.
    fn read(numbers: &str) -> Option<Flow> {
        let mut pieces = numbers.split_whitespace().skip(2).step_by(4);
        let mut bytes = || Some(pieces.next()?.parse::<f64>().ok()? * 512.0);
        Some(Flow {
            incoming: bytes()?,
            outgoing: bytes()?,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_real_drives_count() {
            let folder = std::env::temp_dir().join(format!("oriel-drives-{}", std::process::id()));
            for (name, real) in [("nvme0n1", true), ("sda", true), ("dm-0", false)] {
                let drive = folder.join(name);
                fs::create_dir_all(if real {
                    drive.join("device")
                } else {
                    drive.clone()
                })
                .unwrap();
                let numbers = "  120 7 2000 90 40 3 1000 80 0 60 170 0 0 0 0 0 0\n";
                fs::write(drive.join("stat"), numbers).unwrap();
            }
            let found = total_in(&folder);
            fs::remove_dir_all(&folder).ok();
            let two = Flow {
                incoming: 2.0 * 2000.0 * 512.0,
                outgoing: 2.0 * 1000.0 * 512.0,
            };
            assert_eq!(found, Some(two));
            assert_eq!(total_in(Path::new("/nowhere")), None);
            assert_eq!(read("1 2 3 4 5"), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs::File, io::Write, process};

    #[test]
    fn what_is_written_is_seen() {
        let mut drives = Drives::default();
        assert_eq!(drives.read(), None, "it has to begin somewhere");
        let Some(before) = system::total() else {
            return;
        };
        // The folder of the program is on a drive. The one for temporary files may not be.
        let folder = env::current_exe().unwrap().with_file_name("");
        let path = folder.join(format!("oriel-drives-{}", process::id()));
        // Some drives do not write what is the same everywhere.
        let bytes: Vec<u8> = (0..4_u32 << 20)
            .map(|byte| (byte.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        file.sync_all().unwrap();
        let after = system::total().unwrap();
        std::fs::remove_file(&path).ok();
        assert!(after.outgoing - before.outgoing >= bytes.len() as f64);
        assert!(drives.read().unwrap().outgoing > 0.0);
    }
}
