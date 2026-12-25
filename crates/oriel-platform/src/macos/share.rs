//! Files: opening them, and sending them to people nearby.

use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplication, NSSharingService, NSSharingServiceNameSendViaAirDrop, NSWorkspace,
};
use objc2_foundation::{NSArray, NSFileManager, NSString, NSURL};

fn url(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(path))
}

/// Opens a file with the application for it.
pub(crate) fn open(path: &str) {
    NSWorkspace::sharedWorkspace().openURL(&url(path));
}

/// Opens a link with the application for it.
pub(crate) fn open_link(link: &str) {
    if let Some(link) = NSURL::URLWithString(&NSString::from_str(link)) {
        NSWorkspace::sharedWorkspace().openURL(&link);
    }
}

/// Shows a file in the Finder.
pub(crate) fn reveal(path: &str) {
    let files = NSArray::from_retained_slice(&[url(path)]);
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&files);
}

/// Moves a file to the trash.
pub(crate) fn trash(path: &str) -> Result<(), String> {
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url(path), None)
        .map_err(|error| error.localizedDescription().to_string())
}

/// Offers files to people nearby, with AirDrop.
pub(crate) fn airdrop(mtm: MainThreadMarker, paths: &[String]) {
    let urls: Vec<Retained<NSURL>> = paths.iter().map(|path| url(path)).collect();
    let items: Vec<&AnyObject> = urls.iter().map(|url| -> &AnyObject { url }).collect();
    let items = NSArray::from_slice(&items);
    let Some(service) =
        NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop })
    else {
        eprintln!("oriel: AirDrop is not available here");
        return;
    };
    if unsafe { service.canPerformWithItems(Some(&items)) } {
        NSApplication::sharedApplication(mtm).activate();
        unsafe { service.performWithItems(&items) };
    } else {
        eprintln!("oriel: AirDrop cannot send these files");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_the_trash_is_gone_from_its_place() {
        let path = std::env::temp_dir().join(format!("oriel-trash-{}", std::process::id()));
        std::fs::write(&path, "text").unwrap();
        trash(path.to_str().unwrap()).unwrap();
        assert!(!path.exists());
        assert!(trash(path.to_str().unwrap()).is_err(), "it is not there");
    }
}
