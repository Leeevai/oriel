//! The screens, as the system describes them.

use crate::Display;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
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
