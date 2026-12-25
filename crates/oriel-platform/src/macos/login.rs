//! Starting with the session, through the system's own list of login items.

use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::NSError;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// The system's view of this program as a login item, on macOS 13 and later.
fn service() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"SMAppService")?;
    unsafe { msg_send![class, mainAppService] }
}

/// Whether the program is in the list of login items.
pub(crate) fn is_on() -> bool {
    const ENABLED: isize = 1;
    service().is_some_and(|service| {
        let status: isize = unsafe { msg_send![&*service, status] };
        status == ENABLED
    })
}

/// Puts the program in the list, or takes it out. This only works when it
/// runs from its bundle.
pub(crate) fn set(on: bool) -> Result<(), String> {
    let service = service().ok_or("login items are not available here")?;
    let result: Result<(), Retained<NSError>> = unsafe {
        if on {
            msg_send![&*service, registerAndReturnError: _]
        } else {
            msg_send![&*service, unregisterAndReturnError: _]
        }
    };
    result.map_err(|error| error.localizedDescription().to_string())
}
