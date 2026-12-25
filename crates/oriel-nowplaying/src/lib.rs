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
use dispatch2::DispatchQueue;
use objc2_core_foundation::{
    CFData, CFDate, CFDictionary, CFNumber, CFRetained, CFString, CFType,
    kCFAbsoluteTimeIntervalSince1970,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    io::{self, BufRead, Write},
    ptr::NonNull,
    sync::{Mutex, OnceLock},
};

const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
const RTLD_NOW: i32 = 2;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type Queue = *const DispatchQueue;
type Info = CFDictionary<CFString, CFType>;
type InfoBlock = block2::Block<dyn Fn(*const Info)>;
type FlagBlock = block2::Block<dyn Fn(u8)>;
type ClientBlock = block2::Block<dyn Fn(*mut c_void)>;

/// The functions of the framework that are used.
struct MediaRemote {
    register: unsafe extern "C" fn(Queue),
    get_info: unsafe extern "C" fn(Queue, *const InfoBlock),
    is_playing: unsafe extern "C" fn(Queue, *const FlagBlock),
    get_client: Option<unsafe extern "C" fn(Queue, *const ClientBlock)>,
    client_bundle: Option<unsafe extern "C" fn(*mut c_void) -> *const CFString>,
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
/// The artwork that was sent last, so that it is not sent again.
static SENT_ARTWORK: Mutex<Option<String>> = Mutex::new(None);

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
            "loaded; client {}, commands {}, seeking {}; listening for {:?}",
            functions.get_client.is_some() && functions.client_bundle.is_some(),
            functions.send_command.is_some(),
            functions.set_elapsed.is_some(),
            functions.changes
        )
    });
    let center = NSNotificationCenter::defaultCenter();
    for name in &functions.changes {
        let block = RcBlock::new(|notification: NonNull<NSNotification>| {
            trace(|| format!("heard {}", unsafe { notification.as_ref() }.name()));
            refresh();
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
    let found = FUNCTIONS
        .get()
        .and_then(|functions| Some((functions.get_client?, functions.client_bundle?)));
    let Some((get_client, client_bundle)) = found else {
        then(String::new());
        return;
    };
    let then = RefCell::new(Some(then));
    let block = RcBlock::new(move |client: *mut c_void| {
        let bundle = (!client.is_null())
            .then(|| unsafe { client_bundle(client).as_ref() })
            .flatten()
            .map(|name| name.to_string())
            .unwrap_or_default();
        if let Some(then) = then.borrow_mut().take() {
            then(bundle);
        }
    });
    unsafe { get_client(DispatchQueue::main() as Queue, &*block) };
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
    artwork: Option<Vec<u8>>,
    artwork_id: String,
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
    let artwork =
        value("ArtworkData").and_then(|v| v.downcast::<CFData>().ok().map(|d| d.to_vec()));
    let mut artwork_id = text("ArtworkIdentifier");
    if artwork_id.is_empty()
        && let Some(bytes) = &artwork
    {
        let hash = bytes
            .iter()
            .take(4096)
            .fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(*b)));
        artwork_id = format!("{}:{hash}", bytes.len());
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
    }
}

impl Report {
    /// Writes the report, with the artwork after it when it is new.
    fn send(&self) {
        let bytes = {
            let mut sent = SENT_ARTWORK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let is_new =
                self.artwork.is_some() && sent.as_deref() != Some(self.artwork_id.as_str());
            if is_new {
                *sent = Some(self.artwork_id.clone());
            }
            if self.artwork_id.is_empty() {
                *sent = None;
            }
            is_new.then_some(self.artwork.as_deref()).flatten()
        };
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
