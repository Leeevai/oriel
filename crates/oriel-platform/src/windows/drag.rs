//! Dragging files out of the window.

use super::window::DRAG;
use crate::{Message, runtime::with};
use oriel_ui::{Button, Event};
use std::{cell::RefCell, ptr};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE},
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
    /// What is on its way to another program.
    static AWAY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Starts dragging files, as soon as nothing else is being done: the system does
/// not come back before they are dropped, but calls the window meanwhile.
pub(crate) fn begin(window: HWND, paths: &[String]) {
    NEXT.set(paths.to_vec());
    unsafe { PostMessageW(Some(window), DRAG, WPARAM(0), LPARAM(0)) }.ok();
}

/// What is being dragged was dropped here again, so it did not go anywhere.
pub(crate) fn came_back() {
    AWAY.take();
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
    AWAY.set(paths);
    // Whoever takes them may not move them away.
    let allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
    let done = unsafe { SHDoDragDrop(Some(window), &data, None, allowed) }
        .inspect_err(|error| eprintln!("oriel: cannot drag this: {}", error.message()))
        .unwrap_or(DROPEFFECT_NONE);
    let files = AWAY.take();
    with(move |runtime| {
        // The button came up somewhere else, so the window never heard of it.
        runtime.left();
        runtime.event(Event::Released(Button::Primary));
        if done != DROPEFFECT_NONE && !files.is_empty() {
            runtime.message(Message::Taken(files));
        }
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
