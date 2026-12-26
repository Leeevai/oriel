//! Files: opening them, and sending them to people nearby.

use super::{front, with};
use crate::Message;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSRunningApplication, NSSharingService, NSSharingServiceDelegate,
    NSSharingServiceNameSendViaAirDrop, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{
    NSArray, NSError, NSFileManager, NSObject, NSObjectProtocol, NSString, NSURL,
};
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
            finish();
        }

        #[unsafe(method(sharingService:didFailToShareItems:error:))]
        fn not_sent(&self, _service: &NSSharingService, _items: &NSArray, _error: &NSError) {
            finish();
        }
    }
);

impl Sharing {
    fn new(mtm: MainThreadMarker, files: Vec<String>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(files);
        unsafe { msg_send![super(this), init] }
    }
}

/// Whether files are being sent, in a window that needs the keyboard.
pub(super) fn goes_on() -> bool {
    SHARING.with_borrow(Option::is_some)
}

fn finish() {
    // The service may still need the one that is told this.
    DispatchQueue::main().exec_async(|| {
        SHARING.take();
        front::done();
    });
}

fn url(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(path))
}

/// Opens a file with the application for it, or an application.
pub(crate) fn open(path: &str) {
    start(&url(path), path.ends_with(".app"));
}

/// Opens a link with the application for it.
pub(crate) fn open_link(link: &str) {
    if let Some(link) = NSURL::URLWithString(&NSString::from_str(link)) {
        start(&link, false);
    }
}

/// Has something opened. That goes on by itself, since the panel closes meanwhile and
/// would stand still until an application has started.
fn start(what: &NSURL, is_app: bool) {
    let name = what.absoluteString().map(|name| name.to_string());
    let done = RcBlock::new(move |_: *mut NSRunningApplication, error: *mut NSError| {
        if let Some(error) = unsafe { error.as_ref() } {
            let name = name.as_deref().unwrap_or_default();
            eprintln!(
                "oriel: cannot open {name}: {}",
                error.localizedDescription()
            );
        }
    });
    let workspace = NSWorkspace::sharedWorkspace();
    let how = NSWorkspaceOpenConfiguration::configuration();
    how.setAddsToRecentItems(true);
    if is_app {
        workspace.openApplicationAtURL_configuration_completionHandler(what, &how, Some(&done));
    } else {
        workspace.openURL_configuration_completionHandler(what, &how, Some(&done));
    }
}

/// Shows a file in the Finder.
pub(crate) fn reveal(path: &str) {
    let files = NSArray::from_retained_slice(&[url(path)]);
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&files);
}

/// Moves a file to the trash.
pub(crate) fn trash(path: &str) -> Result<(), String> {
    // Only the main thread has one that is emptied by itself.
    autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url(path), None)
            .map_err(|error| error.localizedDescription().to_string())
    })
}

/// Offers files to people nearby, with AirDrop.
pub(crate) fn airdrop(mtm: MainThreadMarker, paths: &[String]) -> Result<(), String> {
    let urls: Vec<Retained<NSURL>> = paths.iter().map(|path| url(path)).collect();
    let items: Vec<&AnyObject> = urls.iter().map(|url| -> &AnyObject { url }).collect();
    let items = NSArray::from_slice(&items);
    let name = unsafe { NSSharingServiceNameSendViaAirDrop };
    let service = NSSharingService::sharingServiceNamed(name);
    let service = service.filter(|service| unsafe { service.canPerformWithItems(Some(&items)) });
    let service = service.ok_or("Not available now")?;
    NSApplication::sharedApplication(mtm).activate();
    let sharing = Sharing::new(mtm, paths.to_vec());
    service.setDelegate(Some(ProtocolObject::from_ref(&*sharing)));
    SHARING.set(Some(sharing));
    unsafe { service.performWithItems(&items) };
    Ok(())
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
