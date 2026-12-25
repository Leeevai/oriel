//! Reads large things from a pasteboard.
//!
//! AppKit keeps everything that it was asked for until something else is copied, which
//! is 50 MB for a large picture. These functions are older, and leave nothing behind.

use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CFType};
use objc2_foundation::{NSData, NSString};
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
};

/// What the pasteboard of this name has of one kind.
///
/// Only a kind that it lists should be asked for. The system makes others from what is
/// there, and that can take a while.
pub(crate) fn read(name: &NSString, kind: &NSString) -> Option<Retained<NSData>> {
    let mut board = null_mut();
    // SAFETY: the function gives back something that has to be released, which `from_raw`
    // takes care of, or nothing.
    let board = unsafe {
        PasteboardCreate(name, &mut board);
        CFRetained::from_raw(NonNull::new(board)?)
    };
    let mut items = 0;
    // SAFETY: it is a pasteboard, and nobody else has this reference to it.
    unsafe {
        PasteboardSynchronize(&board);
        PasteboardGetItemCount(&board, &mut items);
    }
    (1..=items).find_map(|place| {
        let (mut item, mut data) = (null_mut(), null_mut());
        // SAFETY: the item is one of this pasteboard, and what is copied has to be
        // released, or is nothing.
        unsafe {
            if PasteboardGetItemIdentifier(&board, place, &mut item) != 0 {
                return None;
            }
            PasteboardCopyItemFlavorData(&board, item, kind, &mut data);
            Retained::from_raw(data)
        }
    })
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn PasteboardCreate(name: &NSString, board: &mut *mut CFType) -> i32;
    fn PasteboardSynchronize(board: &CFType) -> u32;
    fn PasteboardGetItemCount(board: &CFType, items: &mut usize) -> i32;
    fn PasteboardGetItemIdentifier(board: &CFType, place: usize, item: &mut *mut c_void) -> i32;
    fn PasteboardCopyItemFlavorData(
        board: &CFType,
        item: *mut c_void,
        kind: &NSString,
        data: &mut *mut NSData,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::ns_string;

    #[test]
    fn what_was_copied_can_be_read() {
        let (kind, other) = (ns_string!("app.oriel.dots"), ns_string!("app.oriel.lines"));
        let own = NSPasteboard::pasteboardWithUniqueName();
        let read = |kind| read(&own.name(), kind).map(|data| data.to_vec());
        assert_eq!(read(kind), None);
        for copied in [b"dots", b"more"] {
            own.clearContents();
            own.setData_forType(Some(&NSData::with_bytes(copied)), kind);
            assert_eq!(read(kind).as_deref(), Some(&copied[..]));
            assert_eq!(read(other), None);
        }
        own.clearContents();
        assert_eq!(read(kind), None);
    }
}
