//! How busy the graphics processors are.

#[cfg(windows)]
use crate::windows::gpu as system;
use oriel_core::stats::GpuSample;

/// Reads every graphics processor that says how busy it is.
pub(crate) fn read() -> Vec<GpuSample> {
    system::read()
}

/// The registry of the system has an entry for each of them.
#[cfg(target_os = "macos")]
mod system {
    use super::GpuSample;
    use objc2_core_foundation::{
        CFDictionary, CFNumber, CFRetained, CFString, CFType, ConcreteType,
    };
    use objc2_io_kit::{
        IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
        IOServiceGetMatchingServices, IOServiceMatching, io_object_t, kIOMainPortDefault,
    };

    pub(super) fn read() -> Vec<GpuSample> {
        let mut found = Vec::new();
        let mut all = 0;
        let kind = unsafe { IOServiceMatching(c"IOAccelerator".as_ptr()) };
        let kind = kind.map(|kind| unsafe { CFRetained::cast_unchecked::<CFDictionary>(kind) });
        if unsafe { IOServiceGetMatchingServices(kIOMainPortDefault, kind, &raw mut all) } != 0 {
            return found;
        }
        loop {
            let entry = IOIteratorNext(all);
            if entry == 0 {
                break;
            }
            found.extend(sample(entry));
            IOObjectRelease(entry);
        }
        IOObjectRelease(all);
        found
    }

    fn sample(entry: io_object_t) -> Option<GpuSample> {
        let numbers: CFRetained<CFDictionary> = property(entry, "PerformanceStatistics")?;
        // The names of all properties are strings.
        let numbers = unsafe { numbers.cast_unchecked::<CFString, CFType>() };
        let number = |name: &'static str| {
            let value = numbers.get(&CFString::from_static_str(name))?;
            value.downcast_ref::<CFNumber>()?.as_f64()
        };
        let name = property::<CFString>(entry, "model");
        Some(GpuSample {
            name: name.map_or_else(String::new, |name| name.to_string()),
            utilization: Some(number("Device Utilization %")? as f32),
            memory_used: number("In use system memory").map(|bytes| bytes as u64),
            memory_total: None,
        })
    }

    fn property<T: ConcreteType>(entry: io_object_t, name: &'static str) -> Option<CFRetained<T>> {
        let name = CFString::from_static_str(name);
        let value = unsafe { IORegistryEntryCreateCFProperty(entry, Some(&name), None, 0) };
        value?.downcast().ok()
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
            utilization: Some(number("gpu_busy_percent")? as f32),
            memory_used: number("mem_info_vram_used"),
            memory_total: number("mem_info_vram_total"),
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
            assert_eq!(found[0].utilization, Some(37.0));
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
            let busy = gpu.utilization.expect("others are left out");
            assert!((0.0..=100.0).contains(&busy), "{gpu:?}");
        }
    }
}
