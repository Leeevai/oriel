//! The one window: a panel above the menu bar, on every space.

use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSView, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;
use oriel_draw::{Pixmap, Rect};

/// Above the menu bar, which is 24, and the items in it, which are 25.
const LEVEL: isize = 26;

pub(crate) struct Window {
    panel: Retained<Panel>,
    layer: Retained<CALayer>,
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
        let view = View::new(mtm, rect);
        let layer = CALayer::new();
        layer.setAnchorPoint(objc2_foundation::NSPoint::new(0.0, 0.0));
        layer.setContentsGravity(unsafe { objc2_quartz_core::kCAGravityTopLeft });
        layer.setOpaque(false);
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        panel.orderFrontRegardless();
        Self { panel, layer }
    }

    /// Puts the window at `area`, in logical units from the top left of a
    /// screen whose frame the system gave.
    pub fn place(&self, screen: NSRect, area: Rect) {
        let origin = NSPoint::new(
            screen.origin.x + f64::from(area.x),
            screen.origin.y + screen.size.height - f64::from(area.y + area.h),
        );
        let size = NSSize::new(f64::from(area.w), f64::from(area.h));
        self.panel
            .setFrame_display(NSRect::new(origin, size), false);
        self.layer
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
    }

    /// Shows pixels, which are `scale` to one logical unit.
    pub fn show(&self, pixels: &Pixmap, scale: f32) {
        let Some(image) = super::present::image(pixels) else {
            return;
        };
        self.layer.setContentsScale(f64::from(scale));
        unsafe { self.layer.setContents(Some(image.as_ref())) };
    }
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
    }
);

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielView"]
    struct View;

    unsafe impl NSObjectProtocol for View {}

    impl View {
        /// Up is up: the origin is at the top left, like in the rest of the program.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl View {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}
