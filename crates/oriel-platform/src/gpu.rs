//! How busy the graphics processors are.

#[cfg(windows)]
use crate::windows::gpu as system;
use oriel_core::stats::GpuSample;

/// Reads every graphics processor that says how busy it is.
pub(crate) fn read() -> Vec<GpuSample> {
    system::read()
}

#[cfg(target_os = "macos")]
mod system {
    use super::GpuSample;
    use crate::macos::registry::{self, Part};

    pub(super) fn read() -> Vec<GpuSample> {
        let all = registry::parts(c"IOAccelerator");
        all.iter().filter_map(sample).collect()
    }

    fn sample(gpu: &Part) -> Option<GpuSample> {
        let numbers = gpu.numbers("PerformanceStatistics")?;
        let memory = numbers.get("In use system memory");
        Some(GpuSample {
            name: gpu.text("model").unwrap_or_default(),
            utilization: numbers.get("Device Utilization %")? as f32,
            memory_used: memory.map(|bytes| bytes as u64),
        })
    }
}

/// Some drivers have a file that says it. Those of NVIDIA do not.
#[cfg(target_os = "linux")]
mod system {
    use super::GpuSample;
    use std::{fs, path::Path};

    pub(super) fn read() -> Vec<GpuSample> {
        read_from(Path::new("/sys/class/drm"))
    }

    fn read_from(folder: &Path) -> Vec<GpuSample> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut cards: Vec<_> = entries
            .flatten()
            .filter(|entry| {
                // The others, such as `card0-HDMI-A-1`, are connectors.
                let name = entry.file_name();
                let number = name.to_str().and_then(|name| name.strip_prefix("card"));
                number.is_some_and(|number| number.parse::<u32>().is_ok())
            })
            .map(|entry| entry.path())
            .collect();
        cards.sort();
        cards.iter().filter_map(|card| sample(card)).collect()
    }

    fn sample(card: &Path) -> Option<GpuSample> {
        let read = |name: &str| fs::read_to_string(card.join("device").join(name)).ok();
        let number = |name: &str| read(name)?.trim().parse::<u64>().ok();
        let vendor = match read("vendor").unwrap_or_default().trim() {
            "0x1002" => "AMD",
            "0x8086" => "Intel",
            "0x10de" => "NVIDIA",
            _ => "",
        };
        Some(GpuSample {
            name: vendor.into(),
            utilization: number("gpu_busy_percent")? as f32,
            memory_used: number("mem_info_vram_used"),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn cards_that_say_it_are_read() {
            let folder = std::env::temp_dir().join(format!("oriel-gpu-{}", std::process::id()));
            for (card, busy) in [
                ("card1", Some("37\n")),
                ("card0", None),
                ("card1-DP-1", None),
            ] {
                let device = folder.join(card).join("device");
                fs::create_dir_all(&device).unwrap();
                fs::write(device.join("vendor"), "0x1002\n").unwrap();
                if let Some(busy) = busy {
                    fs::write(device.join("gpu_busy_percent"), busy).unwrap();
                }
            }
            let found = read_from(&folder);
            fs::remove_dir_all(&folder).ok();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].name, "AMD");
            assert_eq!(found[0].utilization, 37.0);
            assert_eq!(found[0].memory_used, None);
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod system {
    use super::GpuSample;

    pub(super) fn read() -> Vec<GpuSample> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_makes_sense() {
        for gpu in read() {
            assert!((0.0..=100.0).contains(&gpu.utilization), "{gpu:?}");
        }
    }
}
