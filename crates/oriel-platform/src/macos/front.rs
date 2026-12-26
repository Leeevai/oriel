//! Letting others stay the active application.
//!
//! Opening Oriel once more makes it the active one, which it does not have to be: its
//! window gets keys without that. The application from before would not get them back once
//! the panel closes, so it becomes the active one again right away. Only sending files
//! needs more than that, for as long as it goes on.

use super::{screens, share, with};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
};
use objc2_foundation::{NSBundle, NSNotification};
use objc2_quartz_core::CACurrentMediaTime;
use oriel_ui::Keyboard;

/// How long an application may need to be the active one again, in seconds.
const SETTLED: f64 = 0.5;

#[derive(Default)]
pub(super) struct Front {
    /// The application that was active last, besides this one.
    before: Option<Retained<NSRunningApplication>>,
    /// Whether another one is about to be active, which takes the keyboard from the panel.
    asked: bool,
    /// Until when it may still take the keyboard, although it is said to be active.
    settles: f64,
}

impl Front {
    /// Who was in front. One that only came for a moment may have nothing to type into.
    fn before(&self) -> Option<Retained<NSRunningApplication>> {
        let seen = self
            .before
            .clone()
            .filter(|app| !app.isTerminated() && screens::has_window(app.processIdentifier()));
        seen.or_else(|| NSWorkspace::sharedWorkspace().menuBarOwningApplication())
    }

    fn give_back(&mut self) {
        let options = NSApplicationActivationOptions::empty();
        self.asked = self
            .before()
            .is_some_and(|app| app.activateWithOptions(options));
    }
}

/// Another application is the active one now, or this one.
pub(super) fn changed(notification: &NSNotification) {
    let app = notification
        .userInfo()
        .and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }))
        .and_then(|app| app.downcast::<NSRunningApplication>().ok());
    let Some(app) = app else { return };
    with(move |runtime| {
        let host = &mut runtime.host;
        if app.processIdentifier() == std::process::id() as i32 {
            if !share::goes_on() {
                host.front.give_back();
            }
            return;
        }
        // Somebody opened a second one, which only tells this one to open and ends.
        let own = NSBundle::mainBundle().bundleIdentifier();
        if own.is_some() && app.bundleIdentifier() == own {
            host.front.asked = true;
            return;
        }
        host.front.before = Some(app);
        if std::mem::take(&mut host.front.asked) {
            // The panel may only be about to open.
            host.front.settles = CACurrentMediaTime() + SETTLED;
            if host.keyboard != Keyboard::Nothing {
                host.window.take_keys(host.keyboard);
            }
        }
    });
}

/// The panel does not have the keyboard any more, whoever took it.
pub(super) fn lost_keys() {
    // They would be lost again before the other one has them.
    DispatchQueue::main().exec_async(|| {
        with(|runtime| {
            let host = &mut runtime.host;
            if CACurrentMediaTime() < host.front.settles && host.keyboard != Keyboard::Nothing {
                host.front.settles = 0.0;
                host.window.take_keys(host.keyboard);
            }
        });
    });
}

/// What this one had to be active for is over.
pub(super) fn done() {
    if NSRunningApplication::currentApplication().isActive() {
        with(|runtime| runtime.host.front.give_back());
    }
}
