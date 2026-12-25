//! Files: opening them, and sending them to people nearby.

use super::with;
use crate::Message;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSSharingService, NSSharingServiceDelegate, NSSharingServiceNameSendViaAirDrop,
    NSWorkspace,
};
use objc2_foundation::{NSArray, NSFileManager, NSObject, NSObjectProtocol, NSString, NSURL};
use std::cell::RefCell;

thread_local! {
    /// Who waits for the end of the last sharing. The service does not keep it.
    static SHARING: RefCell<Option<Retained<Sharing>>> = const { RefCell::new(None) };
}

define_class!(
    /// Hears that files were sent.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrielSharing"]
    #[ivars = Vec<String>]
    struct Sharing;

    unsafe impl NSObjectProtocol for Sharing {}

    unsafe impl NSSharingServiceDelegate for Sharing {
        #[unsafe(method(sharingService:didShareItems:))]
        fn sent(&self, _service: &NSSharingService, _items: &NSArray) {
            let files = self.ivars().clone();
            with(|runtime| runtime.message(Message::Taken(files)));
        }
    }
);

impl Sharing {
    fn new(mtm: MainThreadMarker, files: Vec<String>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(files);
        unsafe { msg_send![super(this), init] }
    }
}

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
        let sharing = Sharing::new(mtm, paths.to_vec());
        service.setDelegate(Some(ProtocolObject::from_ref(&*sharing)));
        SHARING.set(Some(sharing));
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
