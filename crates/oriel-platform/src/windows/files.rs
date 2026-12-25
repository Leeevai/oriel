//! Files and links: opening them, finding them and throwing them away.

use super::com::Com;
use std::{path::Path, ptr, thread};
use windows::{
    Win32::{
        System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance},
        UI::{
            Shell::{
                FOF_ALLOWUNDO, FOF_NO_UI, FOF_WANTNUKEWARNING, FileOperation, IFileOperation,
                ILFree, IShellItem, SEE_MASK_NOASYNC, SHCreateItemFromParsingName,
                SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
            },
            WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL},
        },
    },
    core::{HSTRING, PCWSTR, Result},
};

/// Opens a file, a folder or an application with whatever is there for it.
pub(crate) fn open(path: &str) {
    let path = path.to_owned();
    // Programs expect to start in their own folder.
    let folder = Path::new(&path).parent().filter(|_| is_file(&path));
    let folder = folder.map(|folder| HSTRING::from(folder.as_os_str()));
    on_the_side(move || execute(&path, folder.as_ref()));
}

/// Opens a link with the application for it.
pub(crate) fn open_link(link: &str) {
    if leads_somewhere(link) {
        let link = link.to_owned();
        on_the_side(move || execute(&link, None));
    } else {
        eprintln!("oriel: this is not a link that can be opened");
    }
}

/// Shows a file in the Explorer.
pub(crate) fn reveal(path: &str) {
    let path = HSTRING::from(path);
    on_the_side(move || unsafe {
        let mut item = ptr::null_mut();
        SHParseDisplayName(&path, None, &mut item, 0, None)?;
        let shown = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
        shown
    });
}

/// Moves a file to the recycle bin. If that does not work where the file is, the
/// system asks before it deletes it for good.
pub(crate) fn trash(path: &str) -> std::result::Result<(), String> {
    let done = || unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        work.SetOperationFlags(FOF_ALLOWUNDO | FOF_NO_UI | FOF_WANTNUKEWARNING)?;
        work.DeleteItem(&item, None)?;
        work.PerformOperations()?;
        work.GetAnyOperationsAborted()
    };
    match done() {
        Ok(aborted) if !aborted.as_bool() => Ok(()),
        Ok(_) => Err("the file is still there".into()),
        Err(error) => Err(error.message()),
    }
}

fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

/// Whether text is a link, and nothing that would start a program right away: the
/// system opens both in the same way.
fn leads_somewhere(link: &str) -> bool {
    let Some((scheme, _)) = link.split_once(':') else {
        return false;
    };
    // A single letter is a drive.
    scheme.len() > 1
        && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && !["file", "shell"].contains(&scheme.to_ascii_lowercase().as_str())
}

pub(crate) fn execute(what: &str, folder: Option<&HSTRING>) -> Result<()> {
    let what = HSTRING::from(what);
    let mut wish = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends once it is done.
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(what.as_ptr()),
        lpDirectory: folder.map_or(PCWSTR::null(), |folder| PCWSTR(folder.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut wish) }
}

/// Does something for which the system may take a while, without keeping the panel
/// waiting.
pub(crate) fn on_the_side(job: impl FnOnce() -> Result<()> + Send + 'static) {
    // The person clicked in the panel, so what opens now may come to the front.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) }.ok();
    let work = move || {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        if let Err(error) = job() {
            eprintln!("oriel: the system could not open it: {}", error.message());
        }
    };
    thread::Builder::new().name("open".into()).spawn(work).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_the_recycle_bin_is_gone_from_its_place() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        let path = std::env::temp_dir().join(format!("oriel-trash-{}.txt", std::process::id()));
        std::fs::write(&path, "text").unwrap();
        trash(path.to_str().unwrap()).unwrap();
        assert!(!path.exists());
        assert!(trash(path.to_str().unwrap()).is_err(), "it is not there");
    }

    #[test]
    fn only_links_are_opened_as_links() {
        for link in ["https://example.com", "mailto:a@example.com", "zoommtg://x"] {
            assert!(leads_somewhere(link), "{link}");
        }
        for other in [
            r"C:\Windows\notepad.exe",
            "calc.exe",
            "file:///C:/Windows/notepad.exe",
            "Shell:AppsFolder",
            "two words: more",
            "",
        ] {
            assert!(!leads_somewhere(other), "{other}");
        }
    }
}
