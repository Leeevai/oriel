//! The screens, as the system describes them.

use crate::Display;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::NSRect;
use oriel_draw::{Rect, Size};
use oriel_ui::Screen;

/// Every screen, the one with the menu bar first.
pub(crate) fn displays(mtm: MainThreadMarker) -> Vec<Display> {
    let screens = NSScreen::screens(mtm);
    screens
        .iter()
        .enumerate()
        .map(|(index, screen)| {
            let frame = screen.frame();
            let insets = screen.safeAreaInsets();
            let notch = (insets.top > 0.0).then(|| {
                let left = screen.auxiliaryTopLeftArea();
                let right = screen.auxiliaryTopRightArea();
                let start = left.origin.x + left.size.width - frame.origin.x;
                let end = right.origin.x - frame.origin.x;
                Rect::new(start as f32, 0.0, (end - start) as f32, insets.top as f32)
            });
            Display {
                name: screen.localizedName().to_string(),
                screen: Screen {
                    size: Size {
                        w: frame.size.width as f32,
                        h: frame.size.height as f32,
                    },
                    scale: screen.backingScaleFactor() as f32,
                    notch,
                },
                main: index == 0,
            }
        })
        .collect()
}

/// The frame of a screen, in the system's own coordinates.
pub(crate) fn frame(mtm: MainThreadMarker, index: usize) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    (index < screens.len()).then(|| screens.objectAtIndex(index).frame())
}

/// Whether another application has a window over the whole of a screen,
/// which is what full screen looks like from outside.
pub(crate) fn fullscreen_on(mtm: MainThreadMarker, index: usize) -> bool {
    let (Some(main), Some(screen)) = (frame(mtm, 0), frame(mtm, index)) else {
        return false;
    };
    // Core Graphics counts from the top of the main screen, AppKit from its bottom.
    let top = main.size.height - screen.origin.y - screen.size.height;
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(windows) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return false;
    };
    // Each window is described by a dictionary of strings to numbers and dictionaries.
    let windows: &CFArray<CFDictionary<CFType, CFType>> = unsafe { windows.cast_unchecked() };
    let me = i64::from(std::process::id());
    (0..windows.len())
        .filter_map(|at| windows.get(at))
        .any(|window| {
            let number = |key: &CFString| {
                window
                    .get(key)
                    .and_then(|value| value.downcast::<CFNumber>().ok())
            };
            let layer = number(unsafe { kCGWindowLayer }).and_then(|n| n.as_i64());
            let owner = number(unsafe { kCGWindowOwnerPID }).and_then(|n| n.as_i64());
            let alpha = number(unsafe { kCGWindowAlpha }).and_then(|n| n.as_f64());
            if layer != Some(0) || owner == Some(me) || alpha.is_some_and(|alpha| alpha < 0.5) {
                return false;
            }
            let bounds = window
                .get(unsafe { kCGWindowBounds })
                .and_then(|value| value.downcast::<CFDictionary>().ok());
            let mut rect = CGRect::ZERO;
            if !unsafe { CGRectMakeWithDictionaryRepresentation(bounds.as_deref(), &mut rect) } {
                return false;
            }
            let close = |a: f64, b: f64| (a - b).abs() < 1.0;
            close(rect.origin.x, screen.origin.x)
                && close(rect.origin.y, top)
                && close(rect.size.width, screen.size.width)
                && close(rect.size.height, screen.size.height)
        })
}
