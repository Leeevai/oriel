//! What plays, read by a helper that the system lets see it.
//!
//! The helper is `oriel-nowplaying`, a library that runs inside `perl`, which
//! the system trusts with now-playing data. It writes one line of JSON for every
//! change, followed by the bytes of the artwork when there is new artwork, and
//! reads commands from its input.

use crate::{Message, Proxy, covers, paths};
use oriel_core::media::{MediaCommand, MediaState};
use oriel_ui::Cover;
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
            .spawn(move || read_reports(BufReader::new(output), &proxy, trace))?;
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
    let program = paths::program()?;
    let folder = program.parent().ok_or(io::ErrorKind::NotFound)?;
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
fn read_reports(mut output: impl BufRead, proxy: &Proxy, trace: bool) {
    let mut line = String::new();
    // The artwork that came last, and what the player calls it.
    let mut artwork: Option<(String, Option<Arc<Cover>>)> = None;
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
        let state = MediaState {
            available: report["playing"].is_boolean(),
            playing: report["playing"].as_bool().unwrap_or(false),
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            app_id: text("bundle"),
            app_name: String::new(),
            duration: number("duration").filter(|length| *length > 0.0),
            elapsed: number("elapsed"),
            timestamp: number("timestamp").map(|seconds| (seconds * 1000.0) as u64),
            rate: number("rate").unwrap_or(1.0),
        };
        if length > 0 {
            let mut bytes = vec![0; length];
            if output.read_exact(&mut bytes).is_err() {
                break;
            }
            // The words do not wait for the picture.
            proxy.send(Message::Media {
                state: state.clone(),
                cover: None,
            });
            artwork = Some((id.clone(), covers::read(&bytes, trace)));
        } else if id.is_empty() {
            artwork = None;
        }
        let cover = artwork.as_ref().filter(|(known, _)| *known == id);
        let cover = cover.and_then(|(_, cover)| cover.clone());
        proxy.send(Message::Media { state, cover });
    }
    proxy.send(Message::Media {
        state: MediaState::unavailable(),
        cover: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::Pixmap;
    use std::sync::mpsc::channel;

    /// What is said about some reports: their titles, with the covers. A report has a
    /// title, a name for its artwork, and the colour of that if it comes along.
    fn heard(reports: &[(&str, &str, Option<u32>)]) -> Vec<(String, Option<Arc<Cover>>)> {
        let mut output = Vec::new();
        for &(title, id, color) in reports {
            let file = color.map(|color| Pixmap::from_pixels(2, 2, vec![color; 4]).to_png());
            let file = file.unwrap_or_default();
            let report = serde_json::json!({
                "playing": true, "title": title, "artworkId": id, "artwork": file.len(),
            });
            writeln!(output, "{report}").unwrap();
            output.extend(file);
        }
        let (post, inbox) = channel();
        let proxy = Proxy::new(move |message| {
            post.send(message).ok();
        });
        read_reports(&output[..], &proxy, false);
        drop(proxy);
        let said = inbox.iter().map(|message| match message {
            Message::Media { state, cover } => (state.title, cover),
            other => panic!("{other:?}"),
        });
        said.collect()
    }

    /// The colour of a cover.
    fn color(cover: &Option<Arc<Cover>>) -> Option<u32> {
        let cover = cover.as_ref()?;
        Some(cover.picture.pixels().row(0)[0])
    }

    #[test]
    fn songs_have_the_artwork_that_came_for_them() {
        const RED: u32 = 0xFFFF_0000;
        const BLUE: u32 = 0xFF00_00FF;
        let said = heard(&[
            ("One", "a", Some(RED)),
            // It is paused.
            ("One", "a", None),
            // The next one of the album.
            ("Two", "a", None),
            // There is a better picture with the same name.
            ("Two", "a", Some(BLUE)),
            ("Three", "", None),
            ("Four", "b", None),
        ]);
        let said: Vec<_> = said
            .iter()
            .map(|(title, cover)| (&**title, color(cover)))
            .collect();
        let expected = [
            ("One", None),
            ("One", Some(RED)),
            ("One", Some(RED)),
            ("Two", Some(RED)),
            ("Two", None),
            ("Two", Some(BLUE)),
            ("Three", None),
            ("Four", None),
            // The helper is gone.
            ("", None),
        ];
        assert_eq!(said, expected);
    }
}
