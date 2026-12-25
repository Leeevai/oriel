//! The applications that are installed, as the Start menu knows them.

use super::{
    com::{self, Com},
    files, programs,
};
use crate::{Message, Proxy};
use oriel_core::launcher::App;
use std::thread;
use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, HWND, LPARAM, PROPERTYKEY},
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        System::Com::COINIT_APARTMENTTHREADED,
        UI::{
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
                KF_FLAG_DEFAULT, PropertiesSystem::IPropertyStore,
                PropertiesSystem::SHGetPropertyStoreForWindow, SHCreateItemFromParsingName,
                SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
            },
            WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, IsIconic,
                IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, HSTRING, Result},
};

/// Where all applications are, also those from the store. After this comes the
/// identifier of one.
const FOLDER: &str = r"shell:AppsFolder\";

/// Looks for all applications, which takes a moment. They come as
/// [`Message::Apps`].
pub(crate) fn find(proxy: Proxy) {
    let work = move || {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        match installed() {
            Ok(apps) => proxy.send(Message::Apps(apps)),
            Err(error) => eprintln!("oriel: cannot find the applications: {error}"),
        }
    };
    thread::Builder::new().name("apps".into()).spawn(work).ok();
}

fn installed() -> Result<Vec<App>> {
    let items: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut apps = Vec::new();
    loop {
        let mut next = [None];
        // At the end, this works too, but there is nothing.
        unsafe { items.Next(&mut next, None) }?;
        let [Some(item)] = next else {
            return Ok(apps);
        };
        let what = |part| unsafe { item.GetDisplayName(part) }.map(com::taken);
        let (name, id) = (what(SIGDN_NORMALDISPLAY), what(SIGDN_PARENTRELATIVEPARSING));
        if let (Ok(name), Ok(id)) = (name, id)
            && is_app(&name, &id)
        {
            let path = format!("{FOLDER}{id}");
            apps.push(App { name, path });
        }
    }
}

/// Whether something in the Start menu is an application that people look for.
/// Others are links, manuals and programs that remove an application.
fn is_app(name: &str, id: &str) -> bool {
    const MANUALS: [&str; 8] = [
        ".chm", ".htm", ".html", ".md", ".pdf", ".rtf", ".txt", ".url",
    ];
    let (name, id) = (name.to_lowercase(), id.to_ascii_lowercase());
    let link = id.starts_with("http:") || id.starts_with("https:");
    let manual = MANUALS.iter().any(|end| id.ends_with(end));
    let file = id.rsplit('\\').next().unwrap_or(&id);
    let removes = name.starts_with("uninstall ")
        || file.starts_with("unins0")
        || ["uninst.exe", "uninstall.exe", "uninstaller.exe"].contains(&file);
    !(name.trim().is_empty() || link || manual || removes)
}

/// What people call an application, from its identifier.
pub(crate) fn name(id: &str) -> String {
    let item = item(id).and_then(|item| unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) });
    if let Ok(name) = item {
        return com::taken(name);
    }
    // Programs that are not from the store may only have the name of their file.
    match programs::running(id) {
        Some(path) => programs::name(&path),
        None => without_exe(id).to_owned(),
    }
}

fn without_exe(file: &str) -> &str {
    let end = file.len().saturating_sub(4);
    match file.get(end..) {
        Some(exe) if exe.eq_ignore_ascii_case(".exe") => &file[..end],
        _ => file,
    }
}

/// What the Start menu knows about an application.
fn item(id: &str) -> Result<IShellItem2> {
    // This would be the folder with all of them.
    if id.is_empty() {
        return Err(E_INVALIDARG.into());
    }
    let path = HSTRING::from(format!("{FOLDER}{id}"));
    unsafe { SHCreateItemFromParsingName(&path, None) }
}

/// Brings an application to the front, or starts it if it has no window.
pub(crate) fn show(id: &str) {
    // Not every player says who it is.
    if id.is_empty() {
        return;
    }
    let id = id.to_owned();
    files::on_the_side(move || {
        let item = item(&id);
        let target = item.as_ref().ok().and_then(|item| {
            let path = unsafe { item.GetString(&PKEY_Link_TargetParsingPath) };
            path.ok().map(com::taken)
        });
        let file = target.or_else(|| programs::running(&id));
        // The system finds the window of those from the store by itself.
        let from_store = id.contains('!');
        if !from_store && let Some(window) = window(&id, file.as_deref()) {
            unsafe {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            }
            return Ok(());
        }
        match (item, file) {
            (Err(_), Some(file)) => files::execute(&file, None),
            _ => files::execute(&format!("{FOLDER}{id}"), None),
        }
    });
}

/// The window in front among those of an application.
fn window(id: &str, file: Option<&str>) -> Option<HWND> {
    windows().into_iter().find(|window| {
        let said = said(*window, &PKEY_AppUserModel_ID);
        said.is_some_and(|said| said == id)
            || file.is_some_and(|file| {
                programs::behind(*window).is_some_and(|path| path.eq_ignore_ascii_case(file))
            })
    })
}

/// The windows that people can see and switch to, with the one in front first.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn found(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        let tool = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0;
        let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
        if unsafe { IsWindowVisible(window) }.as_bool() && tool == 0 && !owned {
            list.push(window);
        }
        true.into()
    }
    let mut list = Vec::new();
    unsafe { EnumWindows(Some(found), LPARAM((&raw mut list) as isize)) }.ok();
    list
}

/// What a window says about itself.
fn said(window: HWND, what: &PROPERTYKEY) -> Option<String> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    let said = unsafe { store.GetValue(what) }.ok()?.to_string();
    (!said.is_empty()).then_some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applications_of_the_system_are_found() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        let apps = installed().unwrap();
        assert!(apps.len() > 5, "{apps:?}");
        for app in &apps {
            let id = app.path.strip_prefix(FOLDER).unwrap();
            assert_eq!(name(id), app.name);
        }
    }

    #[test]
    fn what_only_comes_with_an_application_is_left_out() {
        let system = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe";
        assert!(is_app("Notepad", system));
        assert!(is_app(
            "Calculator",
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        for (name, id) in [
            ("Player on the Web", "https://example.com/player"),
            ("Release Notes", r"C:\Program Files\Player\notes.TXT"),
            ("Uninstall Player", "Microsoft.AutoGenerated.{1}"),
            ("Remove Player", r"C:\Program Files\Player\unins000.exe"),
            ("", system),
        ] {
            assert!(!is_app(name, id), "{name}");
        }
    }

    #[test]
    fn programs_without_an_entry_have_the_name_of_their_file() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        assert_eq!(name("Some Player.EXE"), "Some Player");
        assert_eq!(name("ñ"), "ñ");
        assert_eq!(name(""), "");
    }
}
