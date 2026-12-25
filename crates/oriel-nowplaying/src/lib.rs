//! Reads what plays on macOS, from inside a program the system trusts.
//!
//! Current macOS only tells its own programs what plays. This library is loaded
//! into `perl`, which counts as one, by Oriel. It reports on its output, one
//! line of JSON per change, and takes commands on its input.
//!
//! The framework answers on the main queue, which the system drains on whatever
//! thread it likes. So nothing here lives in a thread.

#![cfg(target_os = "macos")]

use dispatch2::DispatchQueue;
use std::{
    ffi::{CStr, c_char, c_void},
    io::{self, Write},
    sync::OnceLock,
};

const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
const RTLD_NOW: i32 = 2;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type Queue = *const DispatchQueue;

/// The functions of the framework that are used.
struct MediaRemote {
    register: unsafe extern "C" fn(Queue),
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
        })
    }
}

static FUNCTIONS: OnceLock<MediaRemote> = OnceLock::new();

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
    emit(&serde_json::json!({ "ready": true }));
    dispatch2::dispatch_main();
}

fn emit(report: &serde_json::Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{report}");
    let _ = out.flush();
}
