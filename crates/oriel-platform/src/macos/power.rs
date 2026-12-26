//! Following the computer: sleep, the screen, the lock, the charger and the region.

use super::{front, region_changed, screens, with};
use crate::{Message, SystemEvent, rest::Rest, runtime::Runtime};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes};
use objc2_foundation::{
    NSCurrentLocaleDidChangeNotification, NSDistributedNotificationCenter,
    NSKeyValueObservingOptions, NSNotification, NSNotificationCenter, NSNotificationName,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSString, NSTimer, ns_string,
};
use objc2_io_kit::IOPSCreateLimitedPowerNotification;
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
};

/// When windows are looked at again after the system told of a change, in seconds. One
/// that leaves full screen still has all of the screen for a moment.
const LATER: [f64; 2] = [0.8, 2.5];

define_class!(
    /// Hears when the active application hides the menu bar and the Dock, or shows them
    /// again. Some fill the screen by themselves then, which nothing else tells.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielBars"]
    struct Bars;

    impl Bars {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(
            &self,
            _path: *mut AnyObject,
            _object: *mut AnyObject,
            _change: *mut AnyObject,
            _context: *mut c_void,
        ) {
            follow_full_screen();
        }
    }
);

impl Bars {
    fn start(mtm: MainThreadMarker) -> Retained<Self> {
        let this: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        let app = NSApplication::sharedApplication(mtm);
        let options = NSKeyValueObservingOptions::empty();
        unsafe {
            app.addObserver_forKeyPath_options_context(&this, Self::path(), options, null_mut());
        }
        this
    }

    /// Where the application has what the active one does with them.
    fn path() -> &'static NSString {
        ns_string!("currentSystemPresentationOptions")
    }

    fn stop(&self) {
        let app = NSApplication::sharedApplication(self.mtm());
        unsafe { app.removeObserver_forKeyPath(self, Self::path()) };
    }
}

/// What a notification center gave for a block, to take it back with.
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// What the system is asked to tell. Dropping it stops that.
pub(crate) struct Observers {
    tokens: Vec<(Retained<NSNotificationCenter>, Token)>,
    charger: Option<CFRetained<CFRunLoopSource>>,
    bars: Retained<Bars>,
}

impl Observers {
    pub fn start(mtm: MainThreadMarker) -> Self {
        let mut observers = Self {
            tokens: Vec::new(),
            bars: Bars::start(mtm),
            charger: unsafe {
                IOPSCreateLimitedPowerNotification(Some(charger_changed), null_mut())
            },
        };
        if let Some(run_loop) = CFRunLoop::main() {
            let modes = unsafe { kCFRunLoopCommonModes };
            run_loop.add_source(observers.charger.as_deref(), modes);
        }
        let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
        let named = |name, is, change: fn(&mut Rest, bool)| (name, is, change);
        let changes = unsafe {
            [
                named(NSWorkspaceWillSleepNotification, true, asleep),
                named(NSWorkspaceDidWakeNotification, false, asleep),
                named(NSWorkspaceScreensDidSleepNotification, true, dark),
                named(NSWorkspaceScreensDidWakeNotification, false, dark),
                named(NSWorkspaceSessionDidResignActiveNotification, true, away),
                named(NSWorkspaceSessionDidBecomeActiveNotification, false, away),
            ]
        };
        for (name, is, change) in changes {
            observers.listen(&workspace, name, move |_| {
                rest(move |rest| change(rest, is))
            });
        }
        let space = unsafe { NSWorkspaceActiveSpaceDidChangeNotification };
        observers.listen(&workspace, space, |_| follow_full_screen());
        let active = unsafe { NSWorkspaceDidActivateApplicationNotification };
        observers.listen(&workspace, active, |notification| {
            front::changed(notification);
            follow_full_screen();
        });
        // This has no name in the headers. It is for windows of one application on two
        // screens.
        let another = NSString::from_str("NSWorkspaceActiveDisplayDidChangeNotification");
        observers.listen(&workspace, &another, |_| with(Runtime::look_for_front));
        // The lock is only told of by the whole system.
        let system: Retained<NSNotificationCenter> =
            Retained::into_super(NSDistributedNotificationCenter::defaultCenter());
        for (name, is) in [
            ("com.apple.screenIsLocked", true),
            ("com.apple.screenIsUnlocked", false),
        ] {
            let name = NSString::from_str(name);
            observers.listen(&system, &name, move |_| rest(move |rest| rest.locked = is));
        }
        let own = NSNotificationCenter::defaultCenter();
        let region = unsafe { NSCurrentLocaleDidChangeNotification };
        observers.listen(&own, region, |_| {
            // It may come on any thread.
            DispatchQueue::main().exec_async(region_changed);
        });
        observers
    }

    fn listen(
        &mut self,
        center: &Retained<NSNotificationCenter>,
        name: &NSNotificationName,
        act: impl Fn(&NSNotification) + 'static,
    ) {
        let block =
            RcBlock::new(move |told: NonNull<NSNotification>| act(unsafe { told.as_ref() }));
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
        self.bars.stop();
    }
}

/// The charger came or went.
unsafe extern "C-unwind" fn charger_changed(_context: *mut c_void) {
    tell(SystemEvent::Power);
}

/// The computer goes to sleep or wakes up.
fn asleep(rest: &mut Rest, is: bool) {
    rest.asleep = is;
}

/// The screens go dark or light up.
fn dark(rest: &mut Rest, is: bool) {
    rest.dark = is;
}

/// Somebody else goes on at this computer, or this person comes back.
fn away(rest: &mut Rest, is: bool) {
    rest.away = is;
}

/// Tells the program if that is the first reason to rest, or the last one is gone.
fn rest(change: impl FnOnce(&mut Rest) + 'static) {
    with(move |runtime| {
        if let Some(event) = runtime.host.rest.change(change) {
            runtime.message(Message::System(event));
        }
    });
}

fn tell(event: SystemEvent) {
    with(move |runtime| runtime.message(Message::System(event)));
}

/// Looks whether an application has the whole screen the panel is on, now and when the
/// windows have come to rest.
pub(super) fn follow_full_screen() {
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
        let full = screens::fullscreen_on(runtime.host.mtm, runtime.host.display);
        if std::mem::replace(&mut runtime.host.full, full) != full {
            runtime.message(Message::System(SystemEvent::FullScreen(full)));
        }
        runtime.look_for_front();
    });
}

impl Runtime {
    /// Tells if somebody went to another window, or took theirs to another screen.
    fn look_for_front(&mut self) {
        let host = &mut self.host;
        if !host.follows {
            return;
        }
        let worked = screens::front(&host.places);
        // While windows change, there may be none.
        if let Some((_, display)) = worked.filter(|_| worked != host.worked) {
            host.worked = worked;
            self.message(Message::System(SystemEvent::Went(display)));
        }
    }
}
