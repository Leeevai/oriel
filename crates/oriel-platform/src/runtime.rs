//! The program and the window system together, on systems that call back.
//!
//! The system may call while it is still being called, such as when a window
//! moves. What such a call asks for waits until the first one is done.

use crate::{Event, Handler, Message};
use std::cell::RefCell;

#[cfg(target_os = "macos")]
use crate::macos::MacHost as SystemHost;
#[cfg(windows)]
use crate::windows::WinHost as SystemHost;

/// Both of them, on the main thread.
pub(crate) struct Runtime {
    pub host: SystemHost,
    pub handler: Box<dyn Handler>,
}

/// Something to do with the runtime.
type Job = Box<dyn FnOnce(&mut Runtime)>;

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    /// What is to be done once the runtime is free.
    static LATER: RefCell<Vec<Job>> = const { RefCell::new(Vec::new()) };
}

/// Puts both together, and tells the program that it can start.
pub(crate) fn start(host: SystemHost, handler: Box<dyn Handler>) {
    RUNTIME.with(|cell| *cell.borrow_mut() = Some(Runtime { host, handler }));
    with(|runtime| runtime.handler.start(&mut runtime.host));
}

/// Runs `job` with the runtime, now or as soon as it is free. Jobs run in order.
pub(crate) fn with(job: impl FnOnce(&mut Runtime) + 'static) {
    LATER.with(|later| later.borrow_mut().push(Box::new(job)));
    drain();
}

fn drain() {
    RUNTIME.with(|cell| {
        // While a job runs, what it asks for waits until it is done.
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return;
        };
        let Some(runtime) = slot.as_mut() else {
            return;
        };
        loop {
            let next = LATER.with(|later| {
                let mut later = later.borrow_mut();
                (!later.is_empty()).then(|| later.remove(0))
            });
            match next {
                Some(job) => job(runtime),
                None => break,
            }
        }
    });
}

impl Runtime {
    pub fn event(&mut self, event: Event) {
        self.handler.event(&mut self.host, event);
    }

    pub fn message(&mut self, message: Message) {
        self.handler.message(&mut self.host, message);
    }

    pub fn wake(&mut self) {
        self.handler.wake(&mut self.host);
    }

    /// Hands over what other threads sent.
    pub fn deliver(&mut self) {
        while let Ok(message) = self.host.inbox.try_recv() {
            self.message(message);
        }
    }
}
