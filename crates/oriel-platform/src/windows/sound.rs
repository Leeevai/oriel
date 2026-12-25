//! Where the sound comes out, and how loud it is.
//!
//! A thread of its own listens to the device, and sleeps while nothing changes.

use super::com::{Com, taken};
use crate::{Message, Proxy};
use oriel_core::sound::Sound;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::Audio::{
            AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
            Endpoints::{
                IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                IAudioEndpointVolumeCallback_Impl,
            },
            IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
            MMDeviceEnumerator, eConsole, eRender,
        },
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, STGM_READ},
    },
    core::{PCWSTR, Result, implement},
};

/// What the thread hears of.
enum Said {
    /// Something is different about the device, or there is another one.
    Changed,
    /// Nobody wants to know any more.
    Stop,
}

/// Listens to the speakers until it is dropped.
pub(crate) struct Speakers {
    say: Sender<Said>,
}

impl Speakers {
    pub fn start(proxy: Proxy) -> Self {
        let (say, heard) = channel();
        let ear = Ear { say: say.clone() };
        let work = move || {
            let _com = Com::start(COINIT_MULTITHREADED);
            if let Err(error) = listen(ear, &heard, &proxy) {
                eprintln!("oriel: cannot hear of the volume: {}", error.message());
            }
        };
        let thread = thread::Builder::new().name("volume".into());
        thread.spawn(work).ok();
        Self { say }
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.say.send(Said::Stop).ok();
    }
}

fn listen(ear: Ear, heard: &Receiver<Said>, proxy: &Proxy) -> Result<()> {
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
    let volumes = IAudioEndpointVolumeCallback::from(ear.clone());
    let others = IMMNotificationClient::from(ear);
    unsafe { devices.RegisterEndpointNotificationCallback(&others) }?;
    let (mut speaker, mut told) = (None::<Speaker>, None);
    loop {
        // Without a device, this fails.
        let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) };
        let id = device.as_ref().ok().and_then(id);
        if speaker.as_ref().map(|speaker| &speaker.id) != id.as_ref() {
            // The old one is let go of first.
            drop(speaker.take());
            let new = device.ok().zip(id);
            speaker = new.and_then(|(device, id)| Speaker::new(&device, id, &volumes).ok());
        }
        let sound = speaker.as_ref().and_then(|speaker| speaker.sound().ok());
        if let Some(sound) = sound.filter(|sound| told.as_ref() != Some(sound)) {
            told = Some(sound.clone());
            proxy.send(Message::Sound(sound));
        }
        // Several things change at once, and one look is enough for all of them.
        let said = [heard.recv().unwrap_or(Said::Stop)].into_iter();
        if said
            .chain(heard.try_iter())
            .any(|said| matches!(said, Said::Stop))
        {
            break;
        }
    }
    drop(speaker);
    unsafe { devices.UnregisterEndpointNotificationCallback(&others) }
}

fn id(device: &IMMDevice) -> Option<String> {
    unsafe { device.GetId() }.ok().map(taken)
}

/// The device that the sound goes to.
struct Speaker {
    id: String,
    name: String,
    volume: IAudioEndpointVolume,
    volumes: IAudioEndpointVolumeCallback,
}

impl Speaker {
    fn new(device: &IMMDevice, id: String, volumes: &IAudioEndpointVolumeCallback) -> Result<Self> {
        unsafe {
            let about = device.OpenPropertyStore(STGM_READ)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            volume.RegisterControlChangeNotify(volumes)?;
            Ok(Self {
                id,
                name: about.GetValue(&PKEY_Device_FriendlyName)?.to_string(),
                volume,
                volumes: volumes.clone(),
            })
        }
    }

    fn sound(&self) -> Result<Sound> {
        Ok(Sound {
            device: self.name.clone(),
            volume: Some(unsafe { self.volume.GetMasterVolumeLevelScalar() }?),
            muted: unsafe { self.volume.GetMute() }?.as_bool(),
        })
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        unsafe { self.volume.UnregisterControlChangeNotify(&self.volumes) }.ok();
    }
}

/// What the system tells, on threads of its own. Those must not wait for anything.
#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
#[derive(Clone)]
struct Ear {
    say: Sender<Said>,
}

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.say.send(Said::Changed).ok();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if (flow, role) == (eRender, eConsole) {
            self.say.send(Said::Changed).ok();
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
