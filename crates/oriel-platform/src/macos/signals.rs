//! Signals that ask the program to end, such as from `kill` or Ctrl+C.

use super::end;
use dispatch2::{
    _dispatch_source_type_signal, DispatchObject, DispatchQueue, DispatchRetained, DispatchSource,
};
use libc::{SIGHUP, SIGINT, SIGTERM, c_int, c_void, sighandler_t};
use std::ptr;

/// What waits for them.
pub(crate) struct Signals {
    _sources: [DispatchRetained<DispatchSource>; 3],
}

impl Signals {
    pub fn start() -> Self {
        let _sources = [SIGTERM, SIGINT, SIGHUP].map(|signal| {
            // Without this, the program would be gone before the source is told.
            // Programs that are started from here do not inherit it.
            let nothing = nothing as extern "C" fn(c_int);
            unsafe { libc::signal(signal, nothing as sighandler_t) };
            let kind = ptr::addr_of!(_dispatch_source_type_signal).cast_mut();
            let main = Some(DispatchQueue::main());
            let source = unsafe { DispatchSource::new(kind, signal as usize, 0, main) };
            source.set_event_handler_f(told);
            source.activate();
            source
        });
        Self { _sources }
    }
}

extern "C" fn nothing(_signal: c_int) {}

extern "C" fn told(_context: *mut c_void) {
    end();
}
