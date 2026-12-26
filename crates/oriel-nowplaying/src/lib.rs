//! Reads what plays on macOS, from inside a program the system trusts.
//!
//! Current macOS only tells its own programs what plays. This library is loaded
//! into `perl`, which counts as one, by Oriel. It reports on its output, one
//! line of JSON per change, and takes commands on its input.
//!
//! The framework answers on the main queue, which the system drains on whatever
//! thread it likes. So nothing here lives in a thread.

#![cfg(target_os = "macos")]

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2_core_foundation::{
    CFData, CFDate, CFDictionary, CFNumber, CFRetained, CFString, CFType,
    kCFAbsoluteTimeIntervalSince1970,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, Write},
    ptr::NonNull,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
const RTLD_NOW: i32 = 2;
/// How long to wait for more changes, since they come several at a time.
const SETTLE: Duration = Duration::from_millis(30);

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type Queue = *const DispatchQueue;
type Info = CFDictionary<CFString, CFType>;
type InfoBlock = block2::Block<dyn Fn(*const Info)>;
type FlagBlock = block2::Block<dyn Fn(u8)>;
type ClientBlock = block2::Block<dyn Fn(*mut c_void)>;
/// Says something about a player.
type ClientText = unsafe extern "C" fn(*mut c_void) -> *const CFString;

/// The functions of the framework that are used.
struct MediaRemote {
    register: unsafe extern "C" fn(Queue),
    get_info: unsafe extern "C" fn(Queue, *const InfoBlock),
    is_playing: unsafe extern "C" fn(Queue, *const FlagBlock),
    get_client: Option<unsafe extern "C" fn(Queue, *const ClientBlock)>,
    client_bundle: Option<ClientText>,
    /// The application that a player belongs to, if it is only a part of one.
    client_parent: Option<ClientText>,
    send_command: Option<unsafe extern "C" fn(u32, *const c_void) -> u8>,
    set_elapsed: Option<unsafe extern "C" fn(f64)>,
    /// The names of the notifications about changes.
    changes: Vec<String>,
}

impl MediaRemote {
    fn load() -> Result<Self, String> {
        let handle = unsafe { dlopen(FRAMEWORK.as_ptr(), RTLD_NOW) };
        if handle.is_null() {
            return Err("MediaRemote could not be loaded".into());
        }
        let symbol = |name: &CStr| unsafe { dlsym(handle, name.as_ptr()) };
        let required = |name: &CStr| {
            let pointer = symbol(name);
            (!pointer.is_null())
                .then_some(pointer)
                .ok_or_else(|| format!("{} is missing", name.to_string_lossy()))
        };
        Ok(Self {
            register: unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Queue)>(required(
                    c"MRMediaRemoteRegisterForNowPlayingNotifications",
                )?)
            },
            get_info: unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Queue, *const InfoBlock)>(
                    required(c"MRMediaRemoteGetNowPlayingInfo")?,
                )
            },
            is_playing: unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Queue, *const FlagBlock)>(
                    required(c"MRMediaRemoteGetNowPlayingApplicationIsPlaying")?,
                )
            },
            get_client: optional(symbol(c"MRMediaRemoteGetNowPlayingClient")),
            client_bundle: optional(symbol(c"MRNowPlayingClientGetBundleIdentifier")),
            client_parent: optional(symbol(c"MRNowPlayingClientGetParentAppBundleIdentifier")),
            send_command: optional(symbol(c"MRMediaRemoteSendCommand")),
            set_elapsed: optional(symbol(c"MRMediaRemoteSetElapsedTime")),
            changes: [
                c"kMRMediaRemoteNowPlayingInfoDidChangeNotification",
                c"kMRMediaRemoteNowPlayingApplicationIsPlayingDidChangeNotification",
                c"kMRMediaRemoteNowPlayingApplicationDidChangeNotification",
            ]
            .into_iter()
            .map(|name| notification_name(symbol(name), name))
            .collect(),
        })
    }
}

/// A function that may not be there.
fn optional<F: Copy>(pointer: *mut c_void) -> Option<F> {
    assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
    (!pointer.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, F>(&pointer) })
}

/// The name of a notification: what the framework's own string says, or the
/// name of the symbol if that cannot be read.
fn notification_name(pointer: *mut c_void, symbol: &CStr) -> String {
    let string = unsafe { pointer.cast::<*const NSString>().as_ref() }
        .and_then(|inner| unsafe { inner.as_ref() })
        .map(|name| name.to_string());
    string.unwrap_or_else(|| symbol.to_string_lossy().into_owned())
}

/// Says on the error output what happens, when `ORIEL_TRACE` is set.
fn trace(what: impl FnOnce() -> String) {
    if std::env::var_os("ORIEL_TRACE").is_some() {
        eprintln!("oriel-nowplaying: {}", what());
    }
}

static FUNCTIONS: OnceLock<MediaRemote> = OnceLock::new();
/// What the artwork that was sent last is called, and the mark of its bytes, so that it
/// is not sent again.
static SENT_ARTWORK: Mutex<Option<(String, u64)>> = Mutex::new(None);
/// Whether something has changed that nobody asked about yet.
static CHANGED: AtomicBool = AtomicBool::new(false);

/// The entry point. Perl calls it with its interpreter and the subroutine, which
/// play no part here.
#[unsafe(no_mangle)]
pub extern "C" fn oriel_nowplaying_main(_interpreter: *mut c_void, _subroutine: *mut c_void) {
    let loaded = match MediaRemote::load() {
        Ok(functions) => functions,
        Err(error) => {
            eprintln!("oriel-nowplaying: {error}");
            std::process::exit(2);
        }
    };
    let functions = FUNCTIONS.get_or_init(|| loaded);
    let queue = DispatchQueue::main() as Queue;
    unsafe { (functions.register)(queue) };
    trace(|| {
        format!(
            "loaded; client {}, parent {}, commands {}, seeking {}; listening for {:?}",
            functions.get_client.is_some() && functions.client_bundle.is_some(),
            functions.client_parent.is_some(),
            functions.send_command.is_some(),
            functions.set_elapsed.is_some(),
            functions.changes
        )
    });
    let center = NSNotificationCenter::defaultCenter();
    for name in &functions.changes {
        let block = RcBlock::new(|notification: NonNull<NSNotification>| {
            trace(|| format!("heard {}", unsafe { notification.as_ref() }.name()));
            changed();
        });
        // The observer lives as long as the process.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&NSString::from_str(name)),
                None,
                None,
                &block,
            )
        };
        std::mem::forget(observer);
    }
    emit(&serde_json::json!({ "ready": true }));
    std::thread::spawn(read_commands);
    refresh();
    dispatch2::dispatch_main();
}

/// Something has changed. Asks once for everything that changes together.
fn changed() {
    if CHANGED.swap(true, Ordering::Relaxed) {
        return;
    }
    let ask = || {
        CHANGED.store(false, Ordering::Relaxed);
        refresh();
    };
    let soon = DispatchTime::try_from(SETTLE).unwrap_or(DispatchTime::NOW);
    if DispatchQueue::main().after(soon, ask).is_err() {
        ask();
    }
}

/// Asks what plays and reports it.
fn refresh() {
    let Some(functions) = FUNCTIONS.get() else {
        return;
    };
    let (get_info, is_playing) = (functions.get_info, functions.is_playing);
    let queue = DispatchQueue::main() as Queue;
    let on_info = RcBlock::new(move |info: *const Info| {
        let report = unsafe { info.as_ref() }.map(describe).unwrap_or_default();
        let on_flag = RcBlock::new(move |playing: u8| {
            let mut report = report.clone();
            report.playing = playing != 0;
            with_client(move |bundle| {
                report.bundle = bundle;
                report.send();
            });
        });
        unsafe { is_playing(queue, &*on_flag) };
    });
    unsafe { get_info(queue, &*on_info) };
}

/// Asks which application plays, then goes on.
fn with_client(then: impl FnOnce(String) + 'static) {
    let functions = FUNCTIONS.get();
    let found =
        functions.and_then(|functions| Some((functions.get_client?, functions.client_bundle?)));
    let Some((get_client, client_bundle)) = found else {
        then(String::new());
        return;
    };
    let client_parent = functions.and_then(|functions| functions.client_parent);
    let then = RefCell::new(Some(then));
    let block = RcBlock::new(move |client: *mut c_void| {
        let text = |about: ClientText| {
            let text = (!client.is_null()).then(|| unsafe { about(client).as_ref() });
            text.flatten().map(|text| text.to_string())
        };
        let (own, parent) = (text(client_bundle), client_parent.and_then(text));
        if let Some(then) = then.borrow_mut().take() {
            then(player(own, parent));
        }
    });
    unsafe { get_client(DispatchQueue::main() as Queue, &*block) };
}

/// The application that people know a player as. What plays in Safari comes from a part of it,
/// `com.apple.WebKit.GPU`, and only its parent is Safari.
fn player(own: Option<String>, parent: Option<String>) -> String {
    let parent = parent.filter(|parent| !parent.is_empty());
    parent.or(own).unwrap_or_default()
}

/// What plays, as far as the framework says.
#[derive(Clone, Debug, Default)]
struct Report {
    playing: bool,
    title: String,
    artist: String,
    album: String,
    duration: Option<f64>,
    elapsed: Option<f64>,
    /// Seconds since 1970 at which `elapsed` was measured.
    timestamp: Option<f64>,
    rate: Option<f64>,
    bundle: String,
    artwork: Option<CFRetained<CFData>>,
    artwork_id: String,
    /// What tells the bytes of the artwork from others.
    artwork_mark: u64,
}

fn describe(info: &Info) -> Report {
    let key = |name: &str| CFString::from_str(&format!("kMRMediaRemoteNowPlayingInfo{name}"));
    let value = |name: &str| info.get(&key(name));
    let text = |name: &str| {
        value(name)
            .and_then(|v| v.downcast::<CFString>().ok())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let number = |name: &str| value(name).and_then(|v| v.downcast::<CFNumber>().ok()?.as_f64());
    let date = |name: &str| {
        let date: CFRetained<CFDate> = value(name)?.downcast().ok()?;
        Some(date.absolute_time() + unsafe { kCFAbsoluteTimeIntervalSince1970 })
    };
    let artwork = value("ArtworkData").and_then(|v| v.downcast::<CFData>().ok());
    let mut hasher = DefaultHasher::new();
    artwork.as_deref().map(bytes).hash(&mut hasher);
    let artwork_mark = hasher.finish();
    let mut artwork_id = text("ArtworkIdentifier");
    if artwork_id.is_empty() && artwork.is_some() {
        artwork_id = artwork_mark.to_string();
    }
    Report {
        playing: false,
        title: text("Title"),
        artist: text("Artist"),
        album: text("Album"),
        duration: number("Duration"),
        elapsed: number("ElapsedTime"),
        timestamp: date("Timestamp"),
        rate: number("PlaybackRate"),
        bundle: String::new(),
        artwork,
        artwork_id,
        artwork_mark,
    }
}

/// What is in the data that the framework gave.
fn bytes(data: &CFData) -> &[u8] {
    // It is a copy for this program, which nobody changes.
    unsafe { data.as_bytes_unchecked() }
}

impl Report {
    /// The artwork, unless it is what was sent last. Safari has another picture under the
    /// same name after a moment.
    fn new_artwork(&self) -> Option<&[u8]> {
        let mut sent = SENT_ARTWORK.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(artwork) = &self.artwork else {
            if self.artwork_id.is_empty() {
                *sent = None;
            }
            return None;
        };
        let this = Some((self.artwork_id.clone(), self.artwork_mark));
        if *sent == this {
            return None;
        }
        *sent = this;
        Some(bytes(artwork))
    }

    /// Writes the report, with the artwork after it when it is new.
    fn send(&self) {
        let bytes = self.new_artwork();
        let report = serde_json::json!({
            "playing": self.playing,
            "title": self.title,
            "artist": self.artist,
            "album": self.album,
            "duration": self.duration,
            "elapsed": self.elapsed,
            "timestamp": self.timestamp,
            "rate": self.rate,
            "bundle": self.bundle,
            "artworkId": self.artwork_id,
            "artwork": bytes.map_or(0, <[u8]>::len),
        });
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{report}");
        if let Some(bytes) = bytes {
            let _ = out.write_all(bytes);
        }
        let _ = out.flush();
    }
}

fn emit(report: &serde_json::Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{report}");
    let _ = out.flush();
}

/// Reads commands until the input ends, which means that the program is gone.
fn read_commands() {
    let input = io::stdin().lock();
    for line in input.lines() {
        let Ok(line) = line else {
            break;
        };
        DispatchQueue::main().exec_async(move || command(line.trim()));
    }
    std::process::exit(0);
}

fn command(line: &str) {
    let Some(functions) = FUNCTIONS.get() else {
        return;
    };
    let send = |code: u32| {
        if let Some(send_command) = functions.send_command {
            let accepted = unsafe { send_command(code, std::ptr::null()) };
            trace(|| {
                format!(
                    "command {code} {}",
                    if accepted != 0 { "accepted" } else { "refused" }
                )
            });
        }
    };
    match line {
        "play" => send(0),
        "pause" => send(1),
        "toggle" => send(2),
        "next" => send(4),
        "previous" => send(5),
        "refresh" => refresh(),
        "quit" => std::process::exit(0),
        _ => {
            if let Some(seconds) = line
                .strip_prefix("seek ")
                .and_then(|s| s.parse::<f64>().ok())
                && let Some(set_elapsed) = functions.set_elapsed
            {
                unsafe { set_elapsed(seconds) };
                trace(|| format!("sought {seconds}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report about a song with this artwork, which may have a name.
    fn report(id: &str, artwork: Option<&[u8]>) -> Report {
        let keys = ["Title", "ArtworkIdentifier", "ArtworkData"]
            .map(|name| CFString::from_str(&format!("kMRMediaRemoteNowPlayingInfo{name}")));
        let (title, id) = (CFString::from_str("Song"), CFString::from_str(id));
        let artwork = artwork.map(CFData::from_bytes);
        let keys: Vec<&CFString> = keys.iter().map(|key| &**key).collect();
        let mut values: Vec<&CFType> = vec![&title, &id];
        values.extend(artwork.as_deref().map(|data| -> &CFType { data }));
        describe(&CFDictionary::from_slices(&keys[..values.len()], &values))
    }

    #[test]
    fn a_player_is_the_application_that_people_know() {
        let some = |id: &str| Some(id.to_owned());
        let gpu = || some("com.apple.WebKit.GPU");
        assert_eq!(player(gpu(), some("com.apple.Safari")), "com.apple.Safari");
        assert_eq!(
            player(some("com.spotify.client"), None),
            "com.spotify.client"
        );
        assert_eq!(player(gpu(), some("")), "com.apple.WebKit.GPU");
        assert_eq!(player(None, None), "");
    }

    #[test]
    fn artwork_is_sent_when_it_is_new() {
        let sent = |id: &str, artwork: Option<&'static [u8]>| {
            let report = report(id, artwork);
            assert_eq!(report.title, "Song");
            let bytes = report.new_artwork();
            assert!(bytes.is_none() || bytes == artwork);
            bytes.is_some()
        };
        let (one, two) = (Some(b"one".as_slice()), Some(b"two".as_slice()));
        assert!(sent("a", one));
        assert!(!sent("a", one), "it is there already");
        assert!(!sent("a", None));
        assert!(sent("a", two), "another picture under the same name");
        assert!(sent("b", two), "another name");
        // Without a name, the bytes tell.
        assert!(sent("", two));
        assert!(!sent("", two));
        assert!(!sent("", None));
        assert!(sent("", two), "it was forgotten meanwhile");
    }
}
