//! The screens, as the system describes them.

use crate::Display;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSRunningApplication, NSScreen};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowLevelForKey, CGWindowLevelKey,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha,
    kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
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

/// Who puts something black behind applications in full screen. Until macOS 26, it was the
/// Dock.
const BACKDROPS: [&str; 2] = ["com.apple.dock", "com.apple.WindowManager"];

/// Which application a process is. Its name would depend on the language.
fn application(process: i32) -> Option<String> {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process)?;
    Some(app.bundleIdentifier()?.to_string())
}

/// A window, as the window server describes it.
struct Seen {
    layer: i64,
    process: i32,
    alpha: f64,
    bounds: CGRect,
}

impl Seen {
    fn read(window: &CFDictionary<CFType, CFType>) -> Option<Self> {
        let number = |key: &CFString| window.get(key)?.downcast::<CFNumber>().ok();
        let place = window.get(unsafe { kCGWindowBounds })?;
        let place = place.downcast::<CFDictionary>().ok()?;
        let mut bounds = CGRect::ZERO;
        if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&place), &mut bounds) } {
            return None;
        }
        Some(Self {
            layer: number(unsafe { kCGWindowLayer })?.as_i64()?,
            process: number(unsafe { kCGWindowOwnerPID })?.as_i32()?,
            alpha: number(unsafe { kCGWindowAlpha }).map_or(1.0, |n| n.as_f64().unwrap_or(1.0)),
            bounds,
        })
    }

    /// Whether it is there because an application has the whole of this screen.
    /// `application` says which one a process is.
    fn tells_of_full_screen(
        &self,
        screen: CGRect,
        application: impl Fn(i32) -> Option<String>,
    ) -> bool {
        let close = |a: f64, b: f64| (a - b).abs() < 1.0;
        let all = close(self.bounds.origin.x, screen.origin.x)
            && close(self.bounds.origin.y, screen.origin.y)
            && close(self.bounds.size.width, screen.size.width)
            && close(self.bounds.size.height, screen.size.height);
        // Under a notch, a window in full screen is hardly larger than any other, and two
        // of them can share a screen. But there is always something black behind them,
        // right above the wallpaper.
        let wallpaper = CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey);
        let of_the_system =
            || application(self.process).is_some_and(|app| BACKDROPS.contains(&app.as_str()));
        let backdrop = self.layer == i64::from(wallpaper) + 1;
        // Some applications do without it, and put a window over everything.
        let mine = self.process == std::process::id() as i32;
        let window = self.layer == 0 && !mine && self.alpha >= 0.5;
        all && (window || backdrop && of_the_system())
    }
}

/// Whether an application has the whole of a screen.
pub(crate) fn fullscreen_on(mtm: MainThreadMarker, index: usize) -> bool {
    let (Some(main), Some(mut screen)) = (frame(mtm, 0), frame(mtm, index)) else {
        return false;
    };
    // Core Graphics counts from the top of the main screen, AppKit from its bottom.
    screen.origin.y = main.size.height - screen.origin.y - screen.size.height;
    let on_screen = CGWindowListOption::OptionOnScreenOnly;
    let Some(windows) = CGWindowListCopyWindowInfo(on_screen, kCGNullWindowID) else {
        return false;
    };
    // Each window is described by a dictionary of strings to numbers and dictionaries.
    let windows: &CFArray<CFDictionary<CFType, CFType>> = unsafe { windows.cast_unchecked() };
    (0..windows.len())
        .filter_map(|at| Seen::read(&*windows.get(at)?))
        .any(|window| window.tells_of_full_screen(screen, application))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CGPoint, CGSize};

    fn area(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
    }

    #[test]
    fn full_screen_is_not_the_same_as_large() {
        let screen = area(0.0, 0.0, 1512.0, 982.0);
        let tells = |owner: &str, layer, bounds| {
            let window = Seen {
                layer,
                process: 1,
                alpha: 1.0,
                bounds,
            };
            window.tells_of_full_screen(screen, |_| Some(owner.into()))
        };
        let ([dock, manager], other) = (BACKDROPS, "com.example.app");
        let above_wallpaper = -2_147_483_622;
        assert!(tells(dock, above_wallpaper, screen));
        assert!(tells(manager, above_wallpaper, screen));
        assert!(tells(other, 0, screen));
        // Under a notch, both of these are only windows.
        assert!(!tells(other, 0, area(0.0, 32.0, 1512.0, 950.0)));
        assert!(!tells(other, 0, area(0.0, 38.0, 1512.0, 944.0)));
        // The wallpaper is always there, and some programs have their own.
        assert!(!tells(manager, above_wallpaper - 2, screen));
        assert!(!tells(other, above_wallpaper, screen));
        let beside = area(1512.0, 0.0, 1512.0, 982.0);
        assert!(!tells(dock, above_wallpaper, beside), "another screen");
    }

    #[test]
    fn what_cannot_be_seen_covers_nothing() {
        let screen = area(0.0, 0.0, 1512.0, 982.0);
        let mut window = Seen {
            layer: 0,
            process: 1,
            alpha: 0.1,
            bounds: screen,
        };
        assert!(!window.tells_of_full_screen(screen, |_| None));
        window.alpha = 1.0;
        assert!(window.tells_of_full_screen(screen, |_| None));
        window.process = std::process::id() as i32;
        assert!(!window.tells_of_full_screen(screen, |_| None), "its own");
    }
}
