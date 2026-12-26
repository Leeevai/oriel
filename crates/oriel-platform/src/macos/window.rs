//! The one window: a panel above the menu bar, on every space.

use super::{events, present::Buffers, with};
use crate::{Message, reader};
use accesskit::{ActionHandler, ActionRequest};
use accesskit_macos::Adapter;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message as _, define_class,
    msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSCursor, NSDragOperation, NSDraggingContext,
    NSDraggingDestination, NSDraggingInfo, NSDraggingItem, NSDraggingSession, NSDraggingSource,
    NSEvent, NSPanel, NSPasteboardTypeFileURL, NSPasteboardWriting, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSObjectProtocol, NSPoint, NSPointInRect, NSRect, NSRunLoop, NSRunLoopCommonModes,
    NSSize, NSString, NSURL, ns_string,
};
use objc2_quartz_core::{CACurrentMediaTime, CADisplayLink, CALayer, CATransaction};
use oriel_draw::{Pixmap, Point, PxRect, Rect};
use oriel_ui::{Keyboard, Pointer};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
};

/// Above the menu bar, which is 24, and the items in it, which are 25.
pub(super) const LEVEL: isize = 26;
/// The side of a file's icon while it is dragged, in logical units.
const DRAG_ICON: f64 = 64.0;

pub(crate) struct Window {
    panel: Retained<Panel>,
    view: Retained<View>,
    layer: Retained<CALayer>,
    buffers: Buffers,
}

impl Window {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(2.0, 2.0));
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel: Retained<Panel> = unsafe {
            msg_send![
                Panel::alloc(mtm),
                initWithContentRect: rect,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(LEVEL);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setMovable(false);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setAcceptsMouseMovedEvents(true);
        // Clicks do not take the keyboard. Only a text field asks for it.
        panel.setBecomesKeyOnlyIfNeeded(true);
        let view = View::new(mtm, rect);
        view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        let layer = CALayer::new();
        layer.setAnchorPoint(objc2_foundation::NSPoint::new(0.0, 0.0));
        // The panel hangs from the middle of the top edge. It stays there even if
        // the window and the pixels change their size at different moments.
        layer.setContentsGravity(unsafe { objc2_quartz_core::kCAGravityTop });
        layer.setOpaque(false);
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        panel.makeFirstResponder(Some(&view));
        view.watch_pointer();
        panel.orderFrontRegardless();
        Self {
            panel,
            view,
            layer,
            buffers: Buffers::default(),
        }
    }

    /// Puts the window at `area`, in logical units from the top left of a
    /// screen whose frame the system gave.
    pub fn place(&self, screen: NSRect, area: Rect) {
        let origin = NSPoint::new(
            screen.origin.x + f64::from(area.x),
            screen.origin.y + screen.size.height - f64::from(area.y + area.h),
        );
        let size = NSSize::new(f64::from(area.w), f64::from(area.h));
        self.view.blink();
        self.panel
            .setFrame_display(NSRect::new(origin, size), false);
        self.layer
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
    }

    /// Shows pixels, which are `scale` to one logical unit. Those in `changed`
    /// are different from the last time.
    pub fn show(&mut self, pixels: &Pixmap, changed: &[PxRect], scale: f32) {
        let Some(surface) = self.buffers.fill(pixels, changed) else {
            return;
        };
        self.layer.setContentsScale(f64::from(scale));
        unsafe { self.layer.setContents(Some(surface.as_ref())) };
    }

    /// A link to the display the window is on, which calls back for every frame.
    pub fn display_link(&self) -> Retained<CADisplayLink> {
        let link = unsafe {
            self.view
                .displayLinkWithTarget_selector(&self.view, sel!(tick:))
        };
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        link
    }

    /// The most frames that the display the window is on shows in a second.
    pub fn rate(&self) -> f32 {
        let screen = self.panel.screen();
        screen.map_or(60.0, |screen| screen.maximumFramesPerSecond() as f32)
    }

    /// Starts dragging files out of the window, from where the button was pressed.
    pub fn drag(&self, paths: &[String]) {
        let Some(event) = self.view.ivars().press.borrow().clone() else {
            return;
        };
        let at = self
            .view
            .convertPoint_fromView(event.locationInWindow(), None);
        let frame = NSRect::new(
            NSPoint::new(at.x - DRAG_ICON / 2.0, at.y - DRAG_ICON / 2.0),
            NSSize::new(DRAG_ICON, DRAG_ICON),
        );
        let items: Vec<Retained<NSDraggingItem>> = paths
            .iter()
            .map(|path| {
                let path = NSString::from_str(path);
                let url = NSURL::fileURLWithPath(&path);
                let writer: &ProtocolObject<dyn NSPasteboardWriting> =
                    ProtocolObject::from_ref(&*url);
                let item =
                    NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
                let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
                icon.setSize(NSSize::new(DRAG_ICON, DRAG_ICON));
                let icon: &AnyObject = &icon;
                unsafe { item.setDraggingFrame_contents(frame, Some(icon)) };
                item
            })
            .collect();
        if items.is_empty() {
            return;
        }
        *self.view.ivars().dragged.borrow_mut() = paths.to_vec();
        let source: &ProtocolObject<dyn NSDraggingSource> = ProtocolObject::from_ref(&*self.view);
        self.view.beginDraggingSessionWithItems_event_source(
            &NSArray::from_retained_slice(&items),
            &event,
            source,
        );
    }

    /// Looks into the window the way a screen reader does.
    pub fn ask(&self) {
        self.view.children();
    }

    /// Takes the window off the screen, or puts it back.
    pub fn set_hidden(&self, hidden: bool) {
        if hidden {
            self.panel.orderOut(None);
            // If this is the end, nobody does that later.
            CATransaction::flush();
        } else {
            self.panel.orderFrontRegardless();
        }
    }

    /// Takes the keyboard, or gives it back to whoever had it.
    pub fn take_keys(&self, needed: Keyboard) {
        let recording = needed == Keyboard::Recording;
        self.view.ivars().recording.set(recording);
        if needed != Keyboard::Nothing {
            self.panel.makeKeyAndOrderFront(None);
            self.panel.makeFirstResponder(Some(&self.view));
        } else if self.panel.isKeyWindow() {
            // Nothing takes it back on its own. Going away for a moment does.
            self.view.blink();
            self.panel.orderOut(None);
            self.panel.orderFrontRegardless();
        }
    }
}

pub(crate) fn show_pointer(pointer: Pointer) {
    let cursor = match pointer {
        Pointer::Arrow => NSCursor::arrowCursor(),
        Pointer::Hand => NSCursor::pointingHandCursor(),
        Pointer::Text => NSCursor::IBeamCursor(),
    };
    cursor.set();
}

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielPanel"]
    struct Panel;

    impl Panel {
        /// A borderless window says no by itself.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        /// Nobody sees a title, but a screen reader says it. To set one takes 0.2 MB, also
        /// for everybody else.
        #[unsafe(method_id(accessibilityTitle))]
        fn accessibility_title(&self) -> Retained<NSString> {
            ns_string!("Oriel").retain()
        }

        /// The view knows it. A window only asks something of its own that has the keys.
        #[unsafe(method(accessibilityFocusedUIElement))]
        fn accessibility_focus(&self) -> *mut AnyObject {
            let view = self.contentView();
            view.map_or(null_mut(), |view| unsafe {
                msg_send![&*view, accessibilityFocusedUIElement]
            })
        }

        #[unsafe(method(becomeKeyWindow))]
        fn become_key_window(&self) {
            unsafe { msg_send![super(self), becomeKeyWindow] }
            reader::has_keys(true);
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key_window(&self) {
            unsafe { msg_send![super(self), resignKeyWindow] }
            reader::has_keys(false);
            super::front::lost_keys();
        }
    }
);

#[derive(Default)]
struct ViewIvars {
    /// The last press, which a drag has to start from.
    press: RefCell<Option<Retained<NSEvent>>>,
    /// Whether keys are recorded and not typed with.
    recording: Cell<bool>,
    /// Until when the pointer only seems to leave the window.
    blinks: Cell<f64>,
    /// The keys that were held when that was told last.
    held: Cell<oriel_ui::Modifiers>,
    /// The files that are on their way to another program.
    dragged: RefCell<Vec<String>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielView"]
    #[ivars = ViewIvars]
    struct View;

    unsafe impl NSObjectProtocol for View {}

    impl View {
        /// Up is up: the origin is at the top left, like in the rest of the program.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// A click counts even while another application is in front.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            *self.ivars().press.borrow_mut() = Some(event.retain());
            self.pointer(event);
            self.send(events::pressed(event, oriel_ui::Button::Primary));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.send(oriel_ui::Event::Released(oriel_ui::Button::Primary));
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.pointer(event);
            self.send(events::pressed(event, oriel_ui::Button::Secondary));
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, _event: &NSEvent) {
            self.send(oriel_ui::Event::Released(oriel_ui::Button::Secondary));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.pointer(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.pointer(event);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            // Coming back would open the panel again that somebody has just closed.
            let blinks = CACurrentMediaTime() < self.ivars().blinks.get();
            if !(blinks && self.is_pointed_at()) {
                self.send(oriel_ui::Event::Left);
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.send(events::scrolled(event));
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let event = if self.ivars().recording.get() {
                events::recorded(event)
            } else {
                events::key(event)
            };
            if let Some(event) = event {
                self.send(event);
            }
        }

        /// Only comes while the panel has the keyboard.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            self.hold(event);
        }

        /// The shortcut for what the second button offers was pressed, which people can
        /// choose since macOS 15.
        #[unsafe(method(showContextMenuForSelection:))]
        fn show_menu(&self, _sender: Option<&AnyObject>) {
            let (key, held) = (oriel_ui::Key::Menu, oriel_ui::Modifiers::default());
            self.send(oriel_ui::Event::Key { key, held });
        }

        /// A screen reader asks what is in the window.
        #[unsafe(method(accessibilityChildren))]
        fn accessibility_children(&self) -> *mut AnyObject {
            self.children()
        }

        #[unsafe(method(accessibilityFocusedUIElement))]
        fn accessibility_focus(&self) -> *mut AnyObject {
            let focus = self.ask(|adapter, first| adapter.focus(first).cast());
            focus.unwrap_or(null_mut())
        }

        #[unsafe(method(accessibilityHitTest:))]
        fn accessibility_hit_test(&self, at: NSPoint) -> *mut AnyObject {
            let at = accesskit_macos::NSPoint::new(at.x, at.y);
            let hit = self.ask(|adapter, first| adapter.hit_test(at, first).cast());
            hit.unwrap_or(null_mut())
        }

        /// The display is about to show another frame.
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            let ahead = link.targetTimestamp() - CACurrentMediaTime();
            with(move |runtime| {
                runtime.host.clock.step(ahead);
                runtime.wake();
            });
        }
    }

    unsafe impl NSDraggingSource for View {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn drag_operations(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            NSDragOperation::Copy
        }

        /// The button comes up somewhere else, so the window never hears of it.
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn drag_ended(
            &self,
            _session: &NSDraggingSession,
            at: NSPoint,
            operation: NSDragOperation,
        ) {
            self.send(oriel_ui::Event::Released(oriel_ui::Button::Primary));
            // Nor that the pointer has left it.
            if self
                .window()
                .is_some_and(|window| !NSPointInRect(at, window.frame()))
            {
                self.send(oriel_ui::Event::Left);
            }
            let files = self.ivars().dragged.take();
            if operation != NSDragOperation::None && !files.is_empty() {
                with(|runtime| runtime.message(Message::Taken(files)));
            }
        }
    }

    unsafe impl NSDraggingDestination for View {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.files_over(info);
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.files_over(info);
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingExited:))]
        fn dragging_exited(&self, _info: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            self.send(oriel_ui::Event::FilesLeft);
        }

        #[unsafe(method(prepareForDragOperation:))]
        fn prepare_for_drag(&self, _info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            true
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            // What comes from here did not go anywhere.
            self.ivars().dragged.take();
            let pasteboard = info.draggingPasteboard();
            match super::clipboard::files(&pasteboard) {
                Some(paths) => {
                    self.send(oriel_ui::Event::FilesDropped(paths));
                    true
                }
                None => false,
            }
        }
    }
);

/// Does what a screen reader wants once it has got its answer. Before that, what it reads
/// must not change.
struct Later;

impl ActionHandler for Later {
    fn do_action(&mut self, request: ActionRequest) {
        DispatchQueue::main().exec_async(|| reader::act(request));
    }
}

impl View {
    /// Answers a screen reader.
    fn ask<R>(&self, answer: impl FnOnce(&mut Adapter, &mut reader::First) -> R) -> Option<R> {
        let make = || {
            let has_keys = self.window().is_some_and(|window| window.isKeyWindow());
            let view: *const Self = self;
            unsafe { Adapter::new(view.cast_mut().cast(), has_keys, Later) }
        };
        reader::asked(make, answer)
    }

    /// Everything that is in the window.
    fn children(&self) -> *mut AnyObject {
        let children = self.ask(|adapter, first| adapter.view_children(first).cast());
        children.unwrap_or(null_mut())
    }

    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewIvars::default());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    /// Follows the pointer over the whole view, whichever application is in front
    /// and whatever size the view has later.
    fn watch_pointer(&self) {
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                self.mtm().alloc(),
                self.bounds(),
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
    }

    /// Where the pointer is, from the top left of the view.
    fn location(&self, event: &NSEvent) -> Point {
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        Point::new(at.x as f32, at.y as f32)
    }

    /// The window is about to change, which looks as if the pointer went and came.
    fn blink(&self) {
        self.ivars().blinks.set(CACurrentMediaTime() + 0.1);
    }

    /// Whether the pointer is somewhere in the window.
    fn is_pointed_at(&self) -> bool {
        self.window()
            .is_some_and(|window| NSPointInRect(NSEvent::mouseLocation(), window.frame()))
    }

    /// Tells which keys are held, if those are others than before.
    fn hold(&self, event: &NSEvent) {
        let held = events::modifiers(event);
        if self.ivars().held.replace(held) != held {
            self.send(oriel_ui::Event::Held(held));
        }
    }

    /// Tells where the pointer is now.
    fn pointer(&self, event: &NSEvent) {
        self.hold(event);
        let at = self.location(event);
        with(move |runtime| {
            let Some((_, window)) = runtime.host.placed else {
                return;
            };
            let on_screen = Point::new(window.x + at.x, window.y + at.y);
            runtime.event(oriel_ui::Event::Moved(on_screen));
        });
    }

    /// Tells where files are held over the window.
    fn files_over(&self, info: &ProtocolObject<dyn NSDraggingInfo>) {
        let at = self.convertPoint_fromView(info.draggingLocation(), None);
        let at = Point::new(at.x as f32, at.y as f32);
        with(move |runtime| {
            let Some((_, window)) = runtime.host.placed else {
                return;
            };
            let on_screen = Point::new(window.x + at.x, window.y + at.y);
            runtime.event(oriel_ui::Event::FilesOver(on_screen));
        });
    }

    fn send(&self, event: oriel_ui::Event) {
        with(move |runtime| runtime.event(event));
    }
}
