//! Files: opening them, and sending them to people nearby.

use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplication, NSSharingService, NSSharingServiceNameSendViaAirDrop, NSWorkspace,
};
use objc2_foundation::{NSArray, NSString, NSURL};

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
