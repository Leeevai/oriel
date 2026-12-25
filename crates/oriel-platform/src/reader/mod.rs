//! Screen readers, on systems where the adapters of AccessKit talk to them.
//!
//! Nothing of this is there until one of them asks what is in the window. That request is
//! answered at once, from what the program writes down for it. After a while without
//! requests, everything is given up again.

mod tree;

use crate::{Message, runtime::with};
use accesskit::{ActionRequest, ActivationHandler, TreeUpdate};
#[cfg(target_os = "macos")]
use accesskit_macos::Adapter;
#[cfg(windows)]
use accesskit_windows::Adapter;
use oriel_draw::Point;
use oriel_ui::spoken::Spoken;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use tree::Page;

/// How long somebody listens after a request, if no screen reader is known to run. Other
/// programs look into windows as well, such as those that move them.
const LISTENS: Duration = Duration::from_secs(120);

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    /// What was read out last.
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    /// When somebody asked last.
    static ASKED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Whether an adapter is being made, during which the system may ask again.
    static BEGINS: Cell<bool> = const { Cell::new(false) };
}

/// Hands over what there is when AccessKit asks for the first time.
pub(crate) struct First;

impl ActivationHandler for First {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        PAGE.with_borrow(|page| page.as_ref().map(Page::tree))
    }
}

/// Whether somebody listens, or listened a moment ago.
pub(crate) fn was_asked() -> bool {
    ASKED.get().is_some_and(|asked| asked.elapsed() < LISTENS)
}

/// Whether there is an adapter.
pub(crate) fn is_awake() -> bool {
    ADAPTER.with_borrow(Option::is_some)
}

/// Gives everything up, since nobody listens any more.
pub(crate) fn sleep() {
    ASKED.set(None);
    PAGE.set(None);
    // It must not be borrowed while it goes.
    drop(ADAPTER.take());
}

/// Has a screen reader find this in the window, whose top left is there on the display.
pub(crate) fn read_out(spoken: Spoken, from: Point, scale: f32) {
    let page = Page {
        spoken,
        from,
        scale,
    };
    if PAGE.with_borrow(|last| last.as_ref() == Some(&page)) {
        return;
    }
    PAGE.set(Some(page));
    tell(|adapter| {
        adapter.update_if_active(|| {
            let tree = First.request_initial_tree();
            tree.expect("it was put there just now")
        })
    });
}

/// Says whether the window has the keyboard.
pub(crate) fn has_keys(on: bool) {
    tell(|adapter| {
        #[cfg(target_os = "macos")]
        {
            adapter.update_view_focus_state(on)
        }
        #[cfg(windows)]
        {
            adapter.update_window_focus_state(on)
        }
    });
}

#[cfg(target_os = "macos")]
type News = accesskit_macos::QueuedEvents;
#[cfg(windows)]
type News = accesskit_windows::QueuedEvents;

/// Changes something, and says so once nothing is borrowed any more: whoever hears that
/// may ask right away.
fn tell(change: impl FnOnce(&mut Adapter) -> Option<News>) {
    let news = ADAPTER.with(|adapter| {
        let mut adapter = adapter.try_borrow_mut().ok()?;
        change(adapter.as_mut()?)
    });
    if let Some(news) = news {
        news.raise();
    }
}

/// Answers a request with `answer`, and with an adapter from `make` if it is the first.
pub(crate) fn asked<R>(
    make: impl FnOnce() -> Adapter,
    answer: impl FnOnce(&mut Adapter, &mut First) -> R,
) -> Option<R> {
    ASKED.set(Some(Instant::now()));
    if !is_awake() {
        if BEGINS.replace(true) {
            return None;
        }
        // The program says what there is while it is told this.
        with(|runtime| runtime.message(Message::Listening));
        ADAPTER.set(Some(make()));
        BEGINS.set(false);
    }
    ADAPTER.with(|adapter| {
        let mut adapter = adapter.try_borrow_mut().ok()?;
        Some(answer(adapter.as_mut()?, &mut First))
    })
}

/// Does what a screen reader wants.
pub(crate) fn act(request: ActionRequest) {
    let event = PAGE.with_borrow(|page| page.as_ref()?.wish(request));
    if let Some(event) = event {
        with(|runtime| runtime.event(event));
    }
}
