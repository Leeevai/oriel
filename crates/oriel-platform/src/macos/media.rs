//! What plays, read by a helper that the system lets see it.
//!
//! The helper is `oriel-nowplaying`, a library that runs inside `perl`, which
//! the system trusts with now-playing data. It writes one line of JSON for every
//! change, followed by the bytes of the artwork when there is new artwork, and
//! reads commands from its input.

use crate::{Message, Proxy};
use oriel_core::media::{MediaCommand, MediaState};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::Arc,
    thread,
};

/// Loads the library into perl and calls its entry point. The technique comes
/// from mediaremote-adapter, which first showed that a library inside perl is
/// allowed to read now-playing data.
const LOADER: &str = "\
require DynaLoader;
my $lib = DynaLoader::dl_load_file($ARGV[0], 0x01) or die DynaLoader::dl_error();
my $sym = DynaLoader::dl_find_symbol($lib, 'oriel_nowplaying_main') or die DynaLoader::dl_error();
DynaLoader::dl_install_xsub('main::go', $sym, 'oriel')->();
";

const LIBRARY: &str = "liboriel_nowplaying.dylib";

pub(crate) struct Helper {
    child: Child,
    input: ChildStdin,
}

impl Helper {
    /// Starts the helper. Its reports come as [`Message::Media`].
    pub fn start(proxy: Proxy, trace: bool) -> io::Result<Self> {
        let library = find_library()?;
        let mut child = Command::new("/usr/bin/perl")
            .arg("-e")
            .arg(LOADER)
            .arg(library)
            .envs(trace.then_some(("ORIEL_TRACE", "1")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        thread::Builder::new()
            .name("now playing".into())
            .spawn(move || read_reports(BufReader::new(output), &proxy))?;
        Ok(Self { child, input })
    }

    pub fn send(&mut self, command: MediaCommand) {
        let line = match command {
            MediaCommand::Play => "play".to_string(),
            MediaCommand::Pause => "pause".to_string(),
            MediaCommand::Toggle => "toggle".to_string(),
            MediaCommand::Next => "next".to_string(),
            MediaCommand::Previous => "previous".to_string(),
            MediaCommand::Seek { position } => format!("seek {position}"),
        };
        let _ = writeln!(self.input, "{line}");
        let _ = self.input.flush();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = writeln!(self.input, "quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The library sits next to the program, or in the resources of its bundle.
fn find_library() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let folder = exe.parent().ok_or(io::ErrorKind::NotFound)?;
    let candidates = [
        folder.join(LIBRARY),
        folder.join("../Resources").join(LIBRARY),
        folder.join("../Frameworks").join(LIBRARY),
    ];
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{LIBRARY} is missing")))
}

/// Reads reports until the helper goes away.
fn read_reports(mut output: impl BufRead, proxy: &Proxy) {
    let mut line = String::new();
    let mut artwork: Option<(String, Arc<[u8]>)> = None;
    loop {
        line.clear();
        let Ok(1..) = output.read_line(&mut line) else {
            break;
        };
        let Ok(report) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if report.get("ready").is_some() {
            continue;
        }
        let text = |key: &str| report[key].as_str().unwrap_or_default().to_string();
        let number = |key: &str| report[key].as_f64();
        let length = report["artwork"].as_u64().unwrap_or(0) as usize;
        let id = text("artworkId");
        if length > 0 {
            let mut bytes = vec![0; length];
            if output.read_exact(&mut bytes).is_err() {
                break;
            }
            artwork = Some((id.clone(), Arc::from(bytes)));
        } else if id.is_empty() {
            artwork = None;
        }
        let state = MediaState {
            available: report["playing"].is_boolean(),
            playing: report["playing"].as_bool().unwrap_or(false),
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            app_id: text("bundle"),
            app_name: String::new(),
            duration: number("duration"),
            elapsed: number("elapsed"),
            timestamp: number("timestamp").map(|seconds| (seconds * 1000.0) as u64),
            rate: number("rate").unwrap_or(1.0),
        };
        let same = artwork
            .as_ref()
            .is_some_and(|(known, _)| *known == id && !id.is_empty());
        let bytes = same
            .then(|| artwork.as_ref().map(|(_, bytes)| bytes.clone()))
            .flatten();
        proxy.send(Message::Media {
            state,
            artwork: bytes,
        });
    }
    proxy.send(Message::Media {
        state: MediaState::unavailable(),
        artwork: None,
    });
}
