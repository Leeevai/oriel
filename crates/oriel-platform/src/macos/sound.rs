//! Where the sound comes out, and how loud it is, from Core Audio.
//!
//! The first question to it can take a moment, so all of this happens on a queue of its
//! own. In between, nothing runs.

use crate::{Message, Proxy};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2_core_audio::{
    AudioObjectAddPropertyListener, AudioObjectGetPropertyData, AudioObjectHasProperty,
    AudioObjectID, AudioObjectPropertyAddress, AudioObjectRemovePropertyListener,
    kAudioDevicePropertyMute, kAudioDevicePropertyVolumeScalar,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput,
    kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFRetained, CFString};
use oriel_core::sound::Sound;
use std::{
    ffi::c_void,
    ptr::{NonNull, null, null_mut},
    sync::{
        LazyLock, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

/// Which of the values of an object is meant.
type Address = AudioObjectPropertyAddress;

const fn output(selector: u32, element: u32) -> Address {
    Address {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeOutput,
        mElement: element,
    }
}

const fn global(selector: u32) -> Address {
    Address {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;
const DEFAULT: Address = global(kAudioHardwarePropertyDefaultOutputDevice);
const NAME: Address = global(kAudioObjectPropertyName);
const MUTE: Address = output(kAudioDevicePropertyMute, kAudioObjectPropertyElementMain);
/// What the slider of the system shows comes first. Then there is the volume of all
/// channels, and that of the first one.
const VOLUMES: [Address; 3] = [
    output(
        u32::from_be_bytes(*b"vmvc"),
        kAudioObjectPropertyElementMain,
    ),
    output(
        kAudioDevicePropertyVolumeScalar,
        kAudioObjectPropertyElementMain,
    ),
    output(kAudioDevicePropertyVolumeScalar, 1),
];

static QUEUE: LazyLock<DispatchRetained<DispatchQueue>> =
    LazyLock::new(|| DispatchQueue::new("sound", None));
/// Who listens. Only the queue uses it.
static EARS: Mutex<Option<Ears>> = Mutex::new(None);
/// Whether a look at the speakers is on its way. Several things change at once.
static DUE: AtomicBool = AtomicBool::new(false);

/// Listens to the speakers until it is dropped.
pub(crate) struct Speakers;

impl Speakers {
    pub fn start(proxy: Proxy) -> Self {
        QUEUE.exec_async(move || {
            let ears = Ears {
                proxy,
                device: None,
                told: None,
            };
            listen(SYSTEM, &DEFAULT, true);
            with(|kept| kept.insert(ears).look());
        });
        Self
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        QUEUE.exec_async(|| {
            listen(SYSTEM, &DEFAULT, false);
            with(|ears| {
                if let Some(mut ears) = ears.take() {
                    ears.follow(None);
                }
            });
        });
    }
}

fn with(act: impl FnOnce(&mut Option<Ears>)) {
    act(&mut EARS.lock().unwrap_or_else(PoisonError::into_inner));
}

struct Ears {
    proxy: Proxy,
    /// The device that the sound goes to.
    device: Option<AudioObjectID>,
    told: Option<Sound>,
}

impl Ears {
    /// Looks at everything, and tells what is new.
    fn look(&mut self) {
        let device = read::<AudioObjectID>(SYSTEM, &DEFAULT).filter(|device| *device != 0);
        if device != self.device {
            self.follow(device);
        }
        let sound = device.map(sound);
        if let Some(sound) = sound.filter(|sound| self.told.as_ref() != Some(sound)) {
            self.told = Some(sound.clone());
            self.proxy.send(Message::Sound(sound));
        }
    }

    /// Listens to another device, or to none.
    fn follow(&mut self, device: Option<AudioObjectID>) {
        for (device, on) in [(self.device, false), (device, true)] {
            for address in device.iter().flat_map(|device| parts(*device)) {
                listen(device.unwrap_or_default(), &address, on);
            }
        }
        self.device = device;
    }
}

/// What can change about a device.
fn parts(device: AudioObjectID) -> impl Iterator<Item = Address> {
    let volume = VOLUMES.into_iter().find(|address| has(device, address));
    volume.into_iter().chain([MUTE])
}

fn sound(device: AudioObjectID) -> Sound {
    let volume = VOLUMES.iter().find(|address| has(device, address));
    let name =
        read::<*const CFString>(device, &NAME).and_then(|name| NonNull::new(name.cast_mut()));
    Sound {
        // It is ours to release.
        device: name.map_or_else(String::new, |name| {
            unsafe { CFRetained::from_raw(name) }.to_string()
        }),
        volume: volume.and_then(|address| read(device, address)),
        muted: has(device, &MUTE) && read::<u32>(device, &MUTE).is_some_and(|muted| muted != 0),
    }
}

fn has(object: AudioObjectID, address: &Address) -> bool {
    unsafe { AudioObjectHasProperty(object, address.into()) }
}

/// Values that Core Audio hands out: numbers, and pointers to text.
trait Plain: Copy {
    const EMPTY: Self;
}

impl Plain for u32 {
    const EMPTY: Self = 0;
}

impl Plain for f32 {
    const EMPTY: Self = 0.0;
}

impl Plain for *const CFString {
    const EMPTY: Self = null();
}

fn read<T: Plain>(object: AudioObjectID, address: &Address) -> Option<T> {
    let (mut value, mut size) = (T::EMPTY, size_of::<T>() as u32);
    let (room, into) = (NonNull::from(&mut size), NonNull::from(&mut value).cast());
    let status =
        unsafe { AudioObjectGetPropertyData(object, address.into(), 0, null(), room, into) };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

/// Begins to listen to one of the values of an object, or stops.
fn listen(object: AudioObjectID, address: &Address, on: bool) {
    // A device that is gone has nobody who listens any more.
    unsafe {
        if on {
            AudioObjectAddPropertyListener(object, address.into(), Some(changed), null_mut());
        } else {
            AudioObjectRemovePropertyListener(object, address.into(), Some(changed), null_mut());
        }
    }
}

/// Something has changed. This comes on a thread of Core Audio, which should not wait.
unsafe extern "C-unwind" fn changed(
    _: AudioObjectID,
    _: u32,
    _: NonNull<Address>,
    _: *mut c_void,
) -> i32 {
    if !DUE.swap(true, Ordering::Relaxed) {
        QUEUE.exec_async(|| {
            DUE.store(false, Ordering::Relaxed);
            with(|ears| {
                if let Some(ears) = ears {
                    ears.look();
                }
            });
        });
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::channel, time::Duration};

    #[test]
    fn it_says_how_the_speakers_are_if_there_are_any() {
        let (post, inbox) = channel();
        let speakers = Speakers::start(Proxy::new(move |message| {
            post.send(message).ok();
        }));
        let told = inbox.recv_timeout(Duration::from_secs(10));
        QUEUE.exec_sync(|| {
            let device = read::<AudioObjectID>(SYSTEM, &DEFAULT).unwrap_or_default();
            // Some machines without a screen have no speakers either.
            assert_eq!(told.is_ok(), device != 0);
            if let Ok(Message::Sound(sound)) = told {
                assert!(!sound.device.is_empty());
                assert!(
                    sound
                        .volume
                        .is_none_or(|volume| (0.0..=1.0).contains(&volume))
                );
            }
        });
        drop(speakers);
        QUEUE.exec_sync(|| with(|ears| assert!(ears.is_none())));
    }
}
