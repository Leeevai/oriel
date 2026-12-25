//! Following the computer: sleep, the screen, the lock and the charger.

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
use objc2_core_foundation::{CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName,
    NSObjectProtocol, NSString, NSTimer,
};
use objc2_io_kit::IOPSCreateLimitedPowerNotification;
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
};

/// When windows are looked at again after the system told of a change, in seconds. One
/// that leaves full screen still has all of the screen for a moment.
const LATER: [f64; 2] = [0.8, 2.5];

/// What a notification center gave for a block, to take it back with.
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// What the system is asked to tell. Dropping it stops that.
pub(crate) struct Observers {
    tokens: Vec<(Retained<NSNotificationCenter>, Token)>,
    charger: Option<CFRetained<CFRunLoopSource>>,
}

impl Observers {
    pub fn start() -> Self {
        let mut observers = Self {
            tokens: Vec::new(),
            charger: unsafe {
                IOPSCreateLimitedPowerNotification(Some(charger_changed), null_mut())
            },
        };
        if let Some(run_loop) = CFRunLoop::main() {
            let modes = unsafe { kCFRunLoopCommonModes };
            run_loop.add_source(observers.charger.as_deref(), modes);
        }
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
            observers.listen(&workspace, name, follow_full_screen);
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
        if let Some(charger) = &self.charger {
            charger.invalidate();
        }
    }
}

/// The charger came or went.
unsafe extern "C-unwind" fn charger_changed(_context: *mut c_void) {
    tell(SystemEvent::Power);
}

fn tell(event: SystemEvent) {
    with(move |runtime| runtime.message(Message::System(event)));
}

/// Looks whether an application has the whole screen the panel is on, now and when the
/// windows have come to rest.
fn follow_full_screen() {
    check_full_screen();
    for wait in LATER {
        let block = RcBlock::new(|_: NonNull<NSTimer>| check_full_screen());
        let timer =
            unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(wait, false, &block) };
        timer.setTolerance(wait * 0.1);
    }
}

fn check_full_screen() {
    with(|runtime| {
        let display = runtime.host.placed.map_or(0, |(display, _)| display);
        let full = screens::fullscreen_on(runtime.host.mtm, display);
        if std::mem::replace(&mut runtime.host.full, full) != full {
            runtime.message(Message::System(SystemEvent::FullScreen(full)));
        }
    });
}
