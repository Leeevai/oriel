//! The icon in the menu bar, and its menu.

use super::with;
use crate::{Message, menu};
use objc2::{
    AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::{
    NSImage, NSMenu, NSMenuItem, NSSquareStatusItemLength, NSStatusBar, NSStatusItem,
};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSObjectProtocol, NSSize, NSString};
use oriel_draw::{Color, Pixmap};

pub(crate) struct Tray {
    item: Retained<NSStatusItem>,
    /// What the menu items call. The menu only has a weak hold on it.
    _target: Retained<Target>,
}

impl Tray {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        if let Some(button) = item.button(mtm) {
            button.setImage(icon().as_deref());
            button.setToolTip(Some(&NSString::from_str("Oriel")));
        }
        let target = Target::new(mtm);
        let shown = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Oriel"));
        for (place, name) in menu::ITEMS.iter().enumerate() {
            let Some(name) = name else {
                shown.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            };
            let entry = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(name),
                    Some(sel!(act:)),
                    &NSString::from_str(""),
                )
            };
            entry.setTag(place as isize);
            let any: &AnyObject = &target;
            unsafe { entry.setTarget(Some(any)) };
            shown.addItem(&entry);
        }
        item.setMenu(Some(&shown));
        Self {
            item,
            _target: target,
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// A small notch, which the menu bar colours as it likes.
fn icon() -> Option<Retained<NSImage>> {
    let image = image(&menu::icon(2.0, Color::BLACK))?;
    let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, NSSize::new(18.0, 18.0));
    image.setTemplate(true);
    Some(image)
}

/// Copies pixels into an image.
fn image(pixels: &Pixmap) -> Option<CFRetained<CGImage>> {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 {
        return None;
    }
    let words = pixels.pixels();
    // Every pixel is four bytes: blue, green, red, alpha, in memory order.
    let bytes = unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), words.len() * 4) };
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = CGBitmapInfo(
        CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0,
    );
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(&space),
            info,
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

define_class!(
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielMenuTarget"]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(act:))]
        fn act(&self, sender: &NSMenuItem) {
            if let Some(request) = menu::request(sender.tag() as usize) {
                with(move |runtime| runtime.message(Message::Asked(request)));
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_has_the_size_of_the_pixels() {
        let made = image(&Pixmap::new(7, 3)).unwrap();
        assert_eq!(CGImage::width(Some(&made)), 7);
        assert_eq!(CGImage::height(Some(&made)), 3);
        assert!(image(&Pixmap::new(0, 0)).is_none());
    }
}
