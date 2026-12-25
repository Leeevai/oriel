//! Dragging files out of the window.

use super::window::DRAG;
use crate::runtime::with;
use oriel_ui::{Button, Event};
use std::{cell::RefCell, ptr};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK},
        },
        UI::{
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, ILFree, SHCreateShellItemArrayFromIDLists,
                SHDoDragDrop, SHParseDisplayName,
            },
            WindowsAndMessaging::PostMessageW,
        },
    },
    core::{HSTRING, Result},
};

thread_local! {
    /// What is to be dragged next.
    static NEXT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Starts dragging files, as soon as nothing else is being done: the system does
/// not come back before they are dropped, but calls the window meanwhile.
pub(crate) fn begin(window: HWND, paths: &[String]) {
    NEXT.set(paths.to_vec());
    unsafe { PostMessageW(Some(window), DRAG, WPARAM(0), LPARAM(0)) }.ok();
}

/// Drags the files until the button comes up.
pub(crate) fn run(window: HWND) {
    let paths = NEXT.take();
    if paths.is_empty() {
        return;
    }
    let data = match data(&paths) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("oriel: cannot drag this: {}", error.message());
            return;
        }
    };
    // The window will lose the mouse, which means nothing now.
    with(|runtime| runtime.host.mouse.held.clear());
    // Whoever takes them may not move them away.
    let allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
    if let Err(error) = unsafe { SHDoDragDrop(Some(window), &data, None, allowed) } {
        eprintln!("oriel: cannot drag this: {}", error.message());
    }
    // The button came up somewhere else, so the window never heard of it.
    with(|runtime| {
        runtime.left();
        runtime.event(Event::Released(Button::Primary));
    });
}

/// Describes files to the program that they are dropped on.
fn data(paths: &[String]) -> Result<IDataObject> {
    let mut items: Vec<*const ITEMIDLIST> = Vec::new();
    for path in paths {
        let mut item = ptr::null_mut();
        let found = unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut item, 0, None) };
        // Some may be gone by now.
        if found.is_ok() {
            items.push(item);
        }
    }
    unsafe {
        let data = SHCreateShellItemArrayFromIDLists(&items)
            .and_then(|items| items.BindToHandler(None, &BHID_DataObject));
        for item in items {
            ILFree(Some(item));
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::{com::Com, drop};
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

    #[test]
    fn dragged_files_can_be_dropped() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        let windows = std::env::var("SystemRoot").unwrap();
        let files = [windows.clone(), format!(r"{windows}\explorer.exe")];
        let mut paths = files.to_vec();
        paths.push(r"C:\Nowhere\nothing.txt".into());
        let dropped = drop::files(&data(&paths).unwrap()).unwrap();
        assert_eq!(dropped.len(), files.len());
        for (dropped, file) in dropped.iter().zip(&files) {
            assert!(dropped.eq_ignore_ascii_case(file), "{dropped}");
        }
        assert!(data(&["nothing".into()]).is_err());
    }
}
