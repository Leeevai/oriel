//! Where the sound comes out, and how loud it is.

/// Seconds in which a device that the sound has just moved to finds its volume.
const SETTLE: f64 = 1.0;

/// What the speakers do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    /// What people call the device.
    pub device: String,
    /// How loud it is, where 1 is all that it has, if that can be changed. Some systems go
    /// further.
    pub volume: Option<f32>,
    /// Whether nothing can be heard for now.
    pub muted: bool,
}

impl Sound {
    /// How loud it is, as people read it.
    pub fn percent(&self) -> Option<u32> {
        let volume = self.volume.filter(|volume| volume.is_finite())?;
        Some((volume.max(0.0) * 100.0).round() as u32)
    }

    /// Whether it is something on the ears.
    pub fn is_worn(&self) -> bool {
        let name = self.device.to_lowercase();
        name.split(|letter: char| !letter.is_alphanumeric())
            .any(|word| {
                ["head", "ear", "airpods", "buds"]
                    .iter()
                    .any(|start| word.starts_with(start))
            })
    }
}

/// What is worth telling of the speakers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// It is louder or quieter, or it was muted.
    Volume,
    /// The sound comes from somewhere else.
    Device,
}

/// Notices what changes.
#[derive(Debug, Default)]
pub struct Listener {
    last: Option<Sound>,
    /// When the sound moved.
    moved: Option<f64>,
}

impl Listener {
    /// Takes in how it is now. The first time, nobody has changed anything.
    pub fn hear(&mut self, sound: &Sound, now: f64) -> Option<Change> {
        let last = self.last.replace(sound.clone())?;
        if last.device != sound.device {
            self.moved = Some(now);
            return Some(Change::Device);
        }
        let settles = self.moved.is_some_and(|moved| now < moved + SETTLE);
        let changed = (last.percent(), last.muted) != (sound.percent(), sound.muted);
        (changed && !settles).then_some(Change::Volume)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(device: &str, volume: f32, muted: bool) -> Sound {
        Sound {
            device: device.into(),
            volume: Some(volume),
            muted,
        }
    }

    #[test]
    fn only_what_people_can_see_is_a_change() {
        let mut listener = Listener::default();
        let mut hear = |volume, muted| listener.hear(&sound("Speakers", volume, muted), 5.0);
        assert_eq!(hear(0.5, false), None, "it was like that before");
        assert_eq!(hear(0.501, false), None);
        assert_eq!(hear(0.5625, false), Some(Change::Volume));
        assert_eq!(hear(0.5625, true), Some(Change::Volume));
        assert_eq!(hear(0.5625, true), None);
        assert_eq!(hear(0.6, false), Some(Change::Volume));
    }

    #[test]
    fn another_device_brings_its_own_volume() {
        let mut listener = Listener::default();
        let mut hear = |device, volume, now| listener.hear(&sound(device, volume, false), now);
        assert_eq!(hear("Speakers", 0.5, 1.0), None);
        assert_eq!(hear("AirPods", 0.5, 2.0), Some(Change::Device));
        assert_eq!(hear("AirPods", 0.3, 2.4), None, "nobody asked for that");
        assert_eq!(hear("AirPods", 0.4, 3.5), Some(Change::Volume));
        assert_eq!(hear("Speakers", 0.5, 4.0), Some(Change::Device));
    }

    #[test]
    fn some_devices_have_no_volume() {
        let mut listener = Listener::default();
        let fixed = |volume, muted| Sound {
            volume,
            ..sound("Television", 0.0, muted)
        };
        assert_eq!(fixed(None, false).percent(), None);
        assert_eq!(fixed(Some(f32::NAN), false).percent(), None);
        assert_eq!(fixed(Some(1.53), false).percent(), Some(153));
        assert_eq!(listener.hear(&fixed(None, false), 0.0), None);
        assert_eq!(listener.hear(&fixed(None, true), 1.0), Some(Change::Volume));
    }

    #[test]
    fn what_people_wear_is_known_by_its_name() {
        for name in [
            "External Headphones",
            "Alex\u{2019}s AirPods Pro",
            "Galaxy Buds2",
            "Headset",
        ] {
            assert!(sound(name, 0.5, false).is_worn(), "{name}");
        }
        for name in [
            "MacBook Pro Speakers",
            "Speakers (Realtek(R) Audio)",
            "LG HDR 4K",
            "Rear Speakers",
            "",
        ] {
            assert!(!sound(name, 0.5, false).is_worn(), "{name}");
        }
    }
}
