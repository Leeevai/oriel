//! The screens, as the system describes them.

use crate::Display;
use oriel_draw::Size;
use oriel_ui::Screen;
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
            DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
            QueryDisplayConfig,
        },
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    },
    core::BOOL,
};

/// What the system calls a screen in its programming interfaces.
type Device = [u16; 32];

/// All screens with the main one first, and which pixels of all of them together
/// each one has.
pub(crate) fn find() -> (Vec<Display>, Vec<RECT>) {
    let mut monitors: Vec<HMONITOR> = Vec::new();
    let all = LPARAM(&raw mut monitors as isize);
    unsafe { EnumDisplayMonitors(None, None, Some(add), all) }
        .ok()
        .ok();
    let names = names();
    let mut found: Vec<_> = monitors
        .into_iter()
        .filter_map(|monitor| describe(monitor, &names))
        .collect();
    found.sort_by_key(|(display, _)| !display.main);
    let (mut displays, places): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    tell_apart(&mut displays);
    (displays, places)
}

unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
    // It is the list that was handed over a moment ago.
    let all = unsafe { &mut *(all.0 as *mut Vec<HMONITOR>) };
    all.push(monitor);
    true.into()
}

fn describe(monitor: HMONITOR, names: &[(Device, String)]) -> Option<(Display, RECT)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }
        .ok()
        .ok()?;
    let place = info.monitorInfo.rcMonitor;
    let (mut dpi, mut same) = (96, 96);
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) }.ok();
    let scale = dpi as f32 / 96.0;
    let name = names.iter().find(|(device, _)| *device == info.szDevice);
    let name = name.map(|(_, name)| name.clone()).unwrap_or_default();
    let name = if name.is_empty() {
        // Such as `\\.\DISPLAY1`.
        let device = text(&info.szDevice);
        let number = device.trim_start_matches(|letter: char| !letter.is_ascii_digit());
        format!("Display {number}")
    } else {
        name
    };
    let display = Display {
        name,
        screen: Screen {
            size: Size {
                w: (place.right - place.left) as f32 / scale,
                h: (place.bottom - place.top) as f32 / scale,
            },
            scale,
            notch: None,
        },
        main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    };
    Some((display, place))
}

/// What people call the screens, which is what is printed on them.
fn names() -> Vec<(Device, String)> {
    let (mut paths, mut modes) = (0, 0);
    let sizes =
        unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
    if sizes.is_err() {
        return Vec::new();
    }
    let mut all = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut unused = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    let asked = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            all.as_mut_ptr(),
            &mut modes,
            unused.as_mut_ptr(),
            None,
        )
    };
    if asked.is_err() {
        return Vec::new();
    }
    all.truncate(paths as usize);
    all.iter().filter_map(name).collect()
}

fn name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<(Device, String)> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // The header is the first thing in both, and says how much room there is.
    let known = unsafe {
        DisplayConfigGetDeviceInfo((&raw mut source).cast()) == 0
            && DisplayConfigGetDeviceInfo((&raw mut target).cast()) == 0
    };
    known.then(|| {
        (
            source.viewGdiDeviceName,
            text(&target.monitorFriendlyDeviceName),
        )
    })
}

/// Numbers screens that have the same name.
fn tell_apart(displays: &mut [Display]) {
    let names: Vec<String> = displays
        .iter()
        .map(|display| display.name.clone())
        .collect();
    for (index, display) in displays.iter_mut().enumerate() {
        if names.iter().filter(|name| **name == names[index]).count() > 1 {
            let before = &names[..=index];
            let number = before.iter().filter(|name| **name == names[index]).count();
            display.name = format!("{} ({number})", names[index]);
        }
    }
}

/// Text that ends at the first zero.
pub(crate) fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_make_sense() {
        let (displays, places) = find();
        assert_eq!(displays.len(), places.len());
        for (display, place) in displays.iter().zip(&places) {
            let screen = display.screen;
            assert!(screen.scale >= 1.0 && !display.name.is_empty());
            let width = (screen.size.w * screen.scale).round() as i32;
            assert_eq!(width, place.right - place.left);
        }
        assert!(displays.first().is_none_or(|display| display.main));
    }

    #[test]
    fn screens_of_the_same_kind_get_numbers() {
        let display = |name: &str| Display {
            name: name.into(),
            screen: Screen {
                size: Size { w: 1.0, h: 1.0 },
                scale: 1.0,
                notch: None,
            },
            main: false,
        };
        let mut displays = ["One", "Two", "One"].map(display);
        tell_apart(&mut displays);
        let names = displays.map(|display| display.name);
        assert_eq!(names, ["One (1)", "Two", "One (2)"]);
    }

    #[test]
    fn text_ends_at_a_zero() {
        assert_eq!(text(&[72, 105, 0, 33]), "Hi");
        assert_eq!(text(&[72, 105]), "Hi");
        assert_eq!(text(&[]), "");
    }
}
