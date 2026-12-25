//! What the interfaces of the system need from everyone who uses them.

use windows::{
    Win32::System::Com::{COINIT, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    core::PWSTR,
};

/// Makes the interfaces of the system work on this thread, until it is dropped.
pub(crate) struct Com;

impl Com {
    pub fn start(kind: COINIT) -> Option<Self> {
        let started = unsafe { CoInitializeEx(None, kind) };
        started.is_ok().then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// Text that the system made for us, and that is ours to free.
pub(crate) fn taken(text: PWSTR) -> String {
    let copy = unsafe { text.to_hstring() }.to_string_lossy();
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    copy
}
