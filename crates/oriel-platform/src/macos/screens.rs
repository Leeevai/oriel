//! The screens, as the system describes them.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::NSRect;

/// The frame of a screen, in the system's own coordinates.
pub(crate) fn frame(mtm: MainThreadMarker, index: usize) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    (index < screens.len()).then(|| screens.objectAtIndex(index).frame())
}
