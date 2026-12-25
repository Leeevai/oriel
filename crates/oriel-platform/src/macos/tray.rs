//! The icon in the menu bar, and its menu.

use super::with;
use crate::{Message, Request};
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
use oriel_core::settings::Page;
use oriel_draw::{Cache, Canvas, Color, Pixmap, Rect};
use oriel_ui::View;

/// What the menu offers, in order. A dash is a line between items.
const ITEMS: &[&str] = &["Open Oriel", "Clipboard", "Settings", "-", "Quit Oriel"];

/// What an item asks for, by its place in the menu.
fn request(tag: isize) -> Option<Request> {
    Some(match tag {
        0 => Request::Toggle,
        1 => Request::Show(View::Page(Page::Clipboard)),
        2 => Request::Show(View::Settings),
        4 => Request::Quit,
        _ => return None,
    })
}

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
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Oriel"));
        for (index, title) in ITEMS.iter().enumerate() {
            if *title == "-" {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            }
            let entry = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(sel!(act:)),
                    &NSString::from_str(""),
                )
            };
            entry.setTag(index as isize);
            let any: &AnyObject = &target;
            unsafe { entry.setTarget(Some(any)) };
            menu.addItem(&entry);
        }
        item.setMenu(Some(&menu));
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

/// Draws a small notch, which the menu bar colours as it likes.
fn icon() -> Option<Retained<NSImage>> {
    let mut pixels = Pixmap::new(36, 36);
    let mut cache = Cache::new();
    let area = pixels.bounds();
    {
        let mut canvas = Canvas::new(&mut pixels, &mut cache, 2.0, area);
        canvas.rounded(Rect::new(1.0, 4.0, 16.0, 3.0), 1.5, Color::BLACK);
        canvas.rounded(Rect::new(5.0, 6.0, 8.0, 5.0), 2.5, Color::BLACK);
    }
    let image = image(&pixels)?;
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
            if let Some(request) = request(sender.tag()) {
                with(move |runtime| {
                    runtime
                        .handler
                        .message(&mut runtime.host, Message::Asked(request));
                });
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
