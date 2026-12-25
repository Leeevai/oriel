//! The screens, as the system describes them.

use super::window::LEVEL;
use crate::Display;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationPresentationOptions as Hides, NSEvent, NSRunningApplication,
    NSScreen, NSWorkspace,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFString, CFType, CGPoint, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowLevelForKey, CGWindowLevelKey,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha,
    kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_foundation::NSRect;
use oriel_draw::{Rect, Size};
use oriel_ui::Screen;

/// Every screen, the one with the menu bar first, and where each is in the system's own
/// coordinates.
pub(crate) fn find(mtm: MainThreadMarker) -> (Vec<Display>, Vec<NSRect>) {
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
            let display = Display {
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
            };
            (display, frame)
        })
        .unzip()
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
#[derive(Default)]
struct Seen {
    number: i64,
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
            number: number(unsafe { kCGWindowNumber })?.as_i64()?,
            layer: number(unsafe { kCGWindowLayer })?.as_i64()?,
            process: number(unsafe { kCGWindowOwnerPID })?.as_i32()?,
            alpha: number(unsafe { kCGWindowAlpha }).map_or(1.0, |n| n.as_f64().unwrap_or(1.0)),
            bounds,
        })
    }
}

/// The windows on all screens, from the front to the back.
fn windows() -> Vec<Seen> {
    let on_screen = CGWindowListOption::OptionOnScreenOnly;
    let Some(windows) = CGWindowListCopyWindowInfo(on_screen, kCGNullWindowID) else {
        return Vec::new();
    };
    // Each window is described by a dictionary of strings to numbers and dictionaries.
    let windows: &CFArray<CFDictionary<CFType, CFType>> = unsafe { windows.cast_unchecked() };
    (0..windows.len())
        .filter_map(|at| Seen::read(&*windows.get(at)?))
        .collect()
}

/// The number of the window that somebody works in, and the screen that its middle is on.
pub(crate) fn front(places: &[NSRect]) -> Option<(i64, usize)> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let process = app.processIdentifier();
    let windows = windows().into_iter();
    let window = windows
        .filter(|window| (window.layer, window.process) == (0, process))
        .find(|window| window.alpha > 0.0)?;
    let area = window.bounds;
    // Core Graphics counts from the top of the main screen, AppKit from its bottom.
    let middle = CGPoint {
        x: area.origin.x + area.size.width / 2.0,
        y: places.first()?.size.height - area.origin.y - area.size.height / 2.0,
    };
    Some((window.number, holder(places, middle)?))
}

/// The screen that the pointer is on.
pub(crate) fn pointer(places: &[NSRect]) -> Option<usize> {
    holder(places, NSEvent::mouseLocation())
}

/// Which of the areas has a point. At the top of a screen, the pointer is as high as that.
fn holder(places: &[NSRect], at: CGPoint) -> Option<usize> {
    places.iter().position(|place| {
        let (left, bottom) = (place.origin.x, place.origin.y);
        let (right, top) = (left + place.size.width, bottom + place.size.height);
        (left..right).contains(&at.x) && bottom < at.y && at.y <= top
    })
}

/// The application that is in front of the others.
#[derive(Clone, Copy)]
struct Active {
    process: i32,
    /// Whether it hides the menu bar and the Dock.
    hides: bool,
}

/// A screen that an application may have for itself.
struct Stage {
    screen: CGRect,
    /// How much of its top is beside the camera.
    camera: f64,
    /// Whether the menu bar and the Dock take nothing of it, so that any window can be as
    /// large as the screen.
    bare: bool,
    /// Whether it has a menu bar. The active application may hide that.
    menu_bar: bool,
    active: Option<Active>,
}

impl Stage {
    /// Whether a window is there because an application has the whole screen.
    /// `application` says which one a process is.
    fn is_taken(&self, window: &Seen, application: impl Fn(i32) -> Option<String>) -> bool {
        let covers = |all_but: f64| {
            let close = |a: f64, b: f64| (a - b).abs() < 1.0;
            let (it, all) = (window.bounds, self.screen);
            close(it.origin.x, all.origin.x)
                && close(it.origin.y, all.origin.y + all_but)
                && close(it.size.width, all.size.width)
                && close(it.size.height, all.size.height - all_but)
        };
        // Under a notch, a window in full screen is hardly larger than any other, and two
        // of them can share a screen. But there is always something black behind them,
        // right above the wallpaper.
        let wallpaper = CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey);
        if window.layer == i64::from(wallpaper) + 1 {
            let owner = covers(0.0).then(|| application(window.process)).flatten();
            return owner.is_some_and(|app| BACKDROPS.contains(&app.as_str()));
        }
        if window.alpha < 0.5 || window.process == std::process::id() as i32 {
            return false;
        }
        // Some applications do without it, and put a window over everything.
        match self.active.filter(|app| app.process == window.process) {
            // This one hides the menu bar and the Dock for that. Then the window can also be
            // above others, or leave out what is beside the camera.
            Some(app) if app.hides => {
                let below_the_panel = (0..=LEVEL as i64).contains(&window.layer);
                below_the_panel && (covers(0.0) || covers(self.camera))
            }
            // Its menu bar is in front of the window, so that is only large.
            Some(_) if self.menu_bar => false,
            _ => !self.bare && window.layer == 0 && covers(0.0),
        }
    }
}

/// The application in front of the others, if there is one.
fn active(mtm: MainThreadMarker) -> Option<Active> {
    let hidden = NSApplication::sharedApplication(mtm).currentSystemPresentationOptions();
    let menu_bar = hidden.intersects(Hides::HideMenuBar | Hides::AutoHideMenuBar);
    let dock = hidden.intersects(Hides::HideDock | Hides::AutoHideDock);
    let front = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(Active {
        process: front.processIdentifier(),
        hides: menu_bar && dock,
    })
}

/// Whether an application has the whole of a screen.
pub(crate) fn fullscreen_on(mtm: MainThreadMarker, index: usize) -> bool {
    let screens = NSScreen::screens(mtm);
    if index >= screens.len() {
        return false;
    }
    let (main, on) = (screens.objectAtIndex(0), screens.objectAtIndex(index));
    // Core Graphics counts from the top of the main screen, AppKit from its bottom.
    let mut screen = on.frame();
    screen.origin.y = main.frame().size.height - screen.origin.y - screen.size.height;
    let stage = Stage {
        screen,
        camera: on.safeAreaInsets().top,
        bare: on.visibleFrame() == on.frame(),
        menu_bar: index == 0 || NSScreen::screensHaveSeparateSpaces(mtm),
        active: active(mtm),
    };
    windows()
        .iter()
        .any(|window| stage.is_taken(window, application))
}

/// Whether a window of an application can be seen, and not only something in the menu bar.
pub(super) fn has_window(process: i32) -> bool {
    let below_the_menu_bar = 0..24;
    windows()
        .iter()
        .any(|window| window.process == process && below_the_menu_bar.contains(&window.layer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::CGSize;

    fn area(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
    }

    /// The screen of a laptop with a notch.
    fn stage(active: Option<Active>) -> Stage {
        Stage {
            screen: area(0.0, 0.0, 1512.0, 982.0),
            camera: 32.0,
            bare: false,
            menu_bar: true,
            active,
        }
    }

    /// An application that hides the menu bar and the Dock.
    fn alone(process: i32) -> Option<Active> {
        let hides = true;
        Some(Active { process, hides })
    }

    #[test]
    fn full_screen_is_not_the_same_as_large() {
        let stage = stage(None);
        let screen = stage.screen;
        let taken = |owner: &str, layer, bounds| {
            let window = Seen {
                layer,
                process: 1,
                alpha: 1.0,
                bounds,
                ..Seen::default()
            };
            stage.is_taken(&window, |_| Some(owner.into()))
        };
        let ([dock, manager], other) = (BACKDROPS, "com.example.app");
        let above_wallpaper = -2_147_483_622;
        assert!(taken(dock, above_wallpaper, screen));
        assert!(taken(manager, above_wallpaper, screen));
        assert!(taken(other, 0, screen));
        // Under a notch, both of these are only windows.
        assert!(!taken(other, 0, area(0.0, 32.0, 1512.0, 950.0)));
        assert!(!taken(other, 0, area(0.0, 38.0, 1512.0, 944.0)));
        // The wallpaper is always there, and some programs have their own.
        assert!(!taken(manager, above_wallpaper - 2, screen));
        assert!(!taken(other, above_wallpaper, screen));
        let beside = area(1512.0, 0.0, 1512.0, 982.0);
        assert!(!taken(dock, above_wallpaper, beside), "another screen");
    }

    #[test]
    fn some_fill_the_screen_by_themselves() {
        let stage = stage(alone(7));
        let below_the_camera = area(0.0, 32.0, 1512.0, 950.0);
        let taken = |process, layer, bounds| {
            let window = Seen {
                layer,
                process,
                alpha: 1.0,
                bounds,
                ..Seen::default()
            };
            stage.is_taken(&window, |_| None)
        };
        assert!(taken(7, 0, below_the_camera));
        assert!(taken(7, 3, below_the_camera), "above other windows");
        assert!(taken(7, 25, stage.screen));
        assert!(!taken(7, 0, area(0.0, 38.0, 1512.0, 944.0)));
        // What others draw over the screen says nothing.
        assert!(!taken(1, 3, stage.screen));
        assert!(!taken(1, 0, below_the_camera));
    }

    #[test]
    fn below_its_own_menu_bar_a_window_is_only_large() {
        let shows = Active {
            process: 7,
            hides: false,
        };
        let taken = |process, menu_bar| {
            let stage = Stage {
                menu_bar,
                ..stage(Some(shows))
            };
            let window = Seen {
                layer: 0,
                process,
                alpha: 1.0,
                bounds: stage.screen,
                ..Seen::default()
            };
            stage.is_taken(&window, |_| None)
        };
        assert!(!taken(7, true));
        assert!(taken(7, false), "there is none on this screen");
        // A film goes on while somebody works on another screen.
        assert!(taken(1, true));
    }

    #[test]
    fn any_window_can_be_as_large_as_a_bare_screen() {
        let bare = |active| Stage {
            bare: true,
            ..stage(active)
        };
        let window = Seen {
            layer: 0,
            process: 7,
            alpha: 1.0,
            bounds: bare(None).screen,
            ..Seen::default()
        };
        assert!(!bare(None).is_taken(&window, |_| None), "only zoomed");
        assert!(!bare(alone(1)).is_taken(&window, |_| None));
        assert!(bare(alone(7)).is_taken(&window, |_| None));
        let backdrop = Seen {
            layer: -2_147_483_622,
            ..window
        };
        assert!(bare(None).is_taken(&backdrop, |_| Some(BACKDROPS[0].into())));
    }

    #[test]
    fn a_point_is_on_one_screen() {
        // The second one is on the right, and its lower edge is higher.
        let places = [
            area(0.0, 0.0, 1512.0, 982.0),
            area(1512.0, 200.0, 1920.0, 1080.0),
        ];
        for (x, y, on) in [
            (0.0, 982.0, Some(0)),
            (1511.9, 1.0, Some(0)),
            (1512.0, 201.0, Some(1)),
            (3000.0, 1280.0, Some(1)),
            (3000.0, 100.0, None),
            (-1.0, 500.0, None),
        ] {
            assert_eq!(holder(&places, CGPoint::new(x, y)), on, "{x}, {y}");
        }
    }

    #[test]
    fn what_cannot_be_seen_covers_nothing() {
        let mut window = Seen {
            layer: 0,
            process: 1,
            alpha: 0.1,
            bounds: stage(None).screen,
            ..Seen::default()
        };
        for active in [None, alone(1)] {
            window.alpha = 0.1;
            assert!(!stage(active).is_taken(&window, |_| None));
            window.alpha = 1.0;
            assert!(stage(active).is_taken(&window, |_| None));
        }
        window.process = std::process::id() as i32;
        assert!(!stage(None).is_taken(&window, |_| None), "its own");
    }
}
