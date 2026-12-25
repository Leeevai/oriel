//! Where the sound comes out, and how loud it is.
//!
//! PulseAudio says that, and PipeWire speaks its language too. What is needed of that is
//! little enough to do without their libraries. A thread waits for what they say.

mod pulse;

use crate::{Message, Proxy};
use oriel_core::sound::Sound;
use pulse::{Client, Sink};
use std::{
    io,
    net::Shutdown,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

/// How often it tries again once the connection is lost, such as while the server starts
/// again. The time in between doubles.
const TRIES: u32 = 5;

/// Listens to the speakers until it is dropped.
pub(crate) struct Speakers {
    line: Arc<Mutex<Line>>,
}

#[derive(Default)]
struct Line {
    stream: Option<UnixStream>,
    /// Whether nobody wants to know any more.
    over: bool,
}

impl Speakers {
    pub fn start(proxy: Proxy) -> Self {
        let line = Arc::<Mutex<Line>>::default();
        let kept = line.clone();
        let work = move || {
            let (mut told, mut left) = (None, 0);
            while let Err(error) = listen(&kept, &proxy, &mut told, &mut left) {
                if left == 0 {
                    eprintln!("oriel: cannot hear of the volume: {error}");
                    return;
                }
                thread::sleep(Duration::from_secs(1 << (TRIES - left)));
                left -= 1;
            }
        };
        let thread = thread::Builder::new().name("volume".into());
        thread.spawn(work).ok();
        Self { line }
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        line.over = true;
        if let Some(stream) = &line.stream {
            // This wakes the thread.
            stream.shutdown(Shutdown::Both).ok();
        }
    }
}

/// Tells what the speakers do, until nobody wants to know any more or the connection is
/// lost. Once the server has answered, it is worth trying again, as often as `left` says.
fn listen(
    line: &Mutex<Line>,
    proxy: &Proxy,
    told: &mut Option<Sound>,
    left: &mut u32,
) -> io::Result<()> {
    let stream = connect()?;
    {
        let mut line = line.lock().unwrap_or_else(PoisonError::into_inner);
        if line.over {
            return Ok(());
        }
        line.stream = Some(stream.try_clone()?);
    }
    let result = Client::new(stream).and_then(|mut client| {
        loop {
            let sound = client.sink()?.map(sound);
            *left = TRIES;
            if let Some(sound) = sound.filter(|sound| told.as_ref() != Some(sound)) {
                *told = Some(sound.clone());
                proxy.send(Message::Sound(sound));
            }
            client.wait()?;
        }
    });
    let over = line.lock().unwrap_or_else(PoisonError::into_inner).over;
    if over { Ok(()) } else { result }
}

/// Reaches the server where its own programs would.
fn connect() -> io::Result<UnixStream> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for path in places(|name| std::env::var(name).ok()) {
        match UnixStream::connect(path) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Where the server may be. One on another computer is not asked.
fn places(variable: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    if let Some(servers) = variable("PULSE_SERVER").filter(|servers| !servers.is_empty()) {
        // Each may have the name of a computer in front.
        let servers = servers.split_whitespace();
        let servers = servers.map(|server| server.rsplit('}').next().unwrap_or(server));
        let paths = servers.map(|server| server.strip_prefix("unix:").unwrap_or(server));
        return paths
            .filter(|path| path.starts_with('/'))
            .map(PathBuf::from)
            .collect();
    }
    let own = variable("PULSE_RUNTIME_PATH").map(|folder| PathBuf::from(folder).join("native"));
    let usual =
        variable("XDG_RUNTIME_DIR").map(|folder| PathBuf::from(folder).join("pulse/native"));
    own.into_iter().chain(usual).collect()
}

/// What people need to know of a device.
fn sound(sink: Sink) -> Sound {
    // The speakers and headphones of a computer are often one device with two ports, and its
    // name says little. Others are better known by their own name.
    let is_built_in = |port: &&String| {
        let port = port.to_lowercase();
        !sink.name.starts_with("bluez") && (port.contains("speaker") || port.contains("headphone"))
    };
    let port = sink.port.as_ref().filter(is_built_in);
    Sound {
        device: port.unwrap_or(&sink.description).clone(),
        volume: Some(sink.volume),
        muted: sink.muted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_where_the_variables_say() {
        let with = |all: &[(&str, &str)]| {
            places(|name| {
                let found = all.iter().find(|(known, _)| *known == name);
                found.map(|(_, value)| (*value).to_owned())
            })
        };
        let usual = ("XDG_RUNTIME_DIR", "/run/user/1000");
        assert!(with(&[]).is_empty());
        assert_eq!(
            with(&[usual]),
            [PathBuf::from("/run/user/1000/pulse/native")]
        );
        for server in [
            "unix:/mnt/wslg/PulseServer",
            "{1a2b}unix:/mnt/wslg/PulseServer",
        ] {
            let found = with(&[usual, ("PULSE_SERVER", server)]);
            assert_eq!(found, [PathBuf::from("/mnt/wslg/PulseServer")]);
        }
        let far = with(&[usual, ("PULSE_SERVER", "tcp:music.local")]);
        assert!(far.is_empty(), "that one is somewhere else");
    }

    #[test]
    fn devices_have_the_names_that_people_know() {
        let sink = |name: &str, port: Option<&str>| Sink {
            name: name.into(),
            description: "Its own name".into(),
            port: port.map(str::to_owned),
            volume: 0.5,
            muted: false,
        };
        let name = |name, port| sound(sink(name, port)).device;
        let inside = "alsa_output.pci-0000_00_1f.3.analog-stereo";
        assert_eq!(name(inside, Some("Speakers")), "Speakers");
        assert_eq!(name(inside, Some("Headphones")), "Headphones");
        assert_eq!(name(inside, Some("Line Out")), "Its own name");
        assert_eq!(name("bluez_output.AC", Some("Headphone")), "Its own name");
        assert_eq!(name("null", None), "Its own name");
    }
}
