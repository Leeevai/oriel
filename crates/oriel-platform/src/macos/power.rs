//! Following the computer: sleep, the screen and the lock.

use super::{screens, with};
use crate::{Message, SystemEvent};
use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName,
    NSObjectProtocol, NSString,
};
use std::ptr::NonNull;

/// What a notification center gave for a block, to take it back with.
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// What the system is asked to tell. Dropping it stops that.
pub(crate) struct Observers {
    tokens: Vec<(Retained<NSNotificationCenter>, Token)>,
}

impl Observers {
    pub fn start() -> Self {
        let mut observers = Self { tokens: Vec::new() };
        let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
        let rests = unsafe {
            [
                NSWorkspaceWillSleepNotification,
                NSWorkspaceScreensDidSleepNotification,
            ]
        };
        for name in rests {
            observers.listen(&workspace, name, || tell(SystemEvent::Resting));
        }
        let wakes = unsafe {
            [
                NSWorkspaceDidWakeNotification,
                NSWorkspaceScreensDidWakeNotification,
            ]
        };
        for name in wakes {
            observers.listen(&workspace, name, || tell(SystemEvent::Active));
        }
        let spaces = unsafe {
            [
                NSWorkspaceActiveSpaceDidChangeNotification,
                NSWorkspaceDidActivateApplicationNotification,
            ]
        };
        for name in spaces {
            observers.listen(&workspace, name, check_full_screen);
        }
        // The lock is only told of by the whole system.
        let system: Retained<NSNotificationCenter> =
            Retained::into_super(NSDistributedNotificationCenter::defaultCenter());
        let locked = NSString::from_str("com.apple.screenIsLocked");
        observers.listen(&system, &locked, || tell(SystemEvent::Resting));
        let unlocked = NSString::from_str("com.apple.screenIsUnlocked");
        observers.listen(&system, &unlocked, || tell(SystemEvent::Active));
        observers
    }

    fn listen(
        &mut self,
        center: &Retained<NSNotificationCenter>,
        name: &NSNotificationName,
        act: impl Fn() + 'static,
    ) {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| act());
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        self.tokens.push((center.clone(), token));
    }
}

impl Drop for Observers {
    fn drop(&mut self) {
        for (center, token) in self.tokens.drain(..) {
            let observer: &AnyObject = token.as_ref();
            unsafe { center.removeObserver(observer) };
        }
    }
}

fn tell(event: SystemEvent) {
    with(move |runtime| {
        runtime
            .handler
            .message(&mut runtime.host, Message::System(event));
    });
}

/// Looks whether an application has the whole screen the panel is on.
fn check_full_screen() {
    with(|runtime| {
        let display = runtime.host.placed.map_or(0, |(display, _)| display);
        let full = screens::fullscreen_on(runtime.host.mtm, display);
        runtime.handler.message(
            &mut runtime.host,
            Message::System(SystemEvent::FullScreen(full)),
        );
    });
}
