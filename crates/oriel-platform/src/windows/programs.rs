//! The programs that run, and what people call them.

use super::com;
use std::path::Path;
use windows::{
    Win32::{
        Foundation::HWND,
        Storage::EnhancedStorage::PKEY_FileDescription,
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Shell::{IShellItem2, SHCreateItemFromParsingName},
            WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId},
        },
    },
    core::{HSTRING, Owned, PWSTR, w},
};

/// The file of the program that a window belongs to.
pub(crate) fn behind(window: HWND) -> Option<String> {
    // Programs from the store are in a window of the system.
    let inside =
        unsafe { FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None) };
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(inside.unwrap_or(window), Some(&mut process)) };
    let wish = PROCESS_QUERY_LIMITED_INFORMATION;
    let process = unsafe { Owned::new(OpenProcess(wish, false, process).ok()?) };
    let mut path = vec![0_u16; 32_768];
    let mut length = path.len() as u32;
    let to = PWSTR(path.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, to, &mut length) }.ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

/// What a program is called: what its maker wrote in its file, or else the name of
/// the file.
pub(crate) fn name(path: &str) -> String {
    let said = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None)
            .and_then(|item| item.GetString(&PKEY_FileDescription))
    };
    let said = said.map(com::taken).unwrap_or_default();
    if said.trim().is_empty() {
        let stem = Path::new(path).file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    } else {
        said.trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::com::Com;
    use windows::Win32::System::Com::COINIT_MULTITHREADED;

    #[test]
    fn programs_are_called_what_their_makers_say() {
        let _com = Com::start(COINIT_MULTITHREADED);
        let windows = std::env::var("SystemRoot").unwrap();
        let explorer = Path::new(&windows).join("explorer.exe");
        assert_eq!(name(explorer.to_str().unwrap()), "Windows Explorer");
        assert_eq!(name(r"C:\Nowhere\Some Player.exe"), "Some Player");
    }
}
