//! The pasteboard: what was copied, and what Oriel puts there.

use super::with;
use crate::{Clip, Message, Text};
use block2::RcBlock;
use objc2::{
    ClassType,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypeHTML,
    NSPasteboardTypePNG, NSPasteboardTypeRTF, NSPasteboardTypeString, NSPasteboardTypeTIFF,
    NSPasteboardURLReadingFileURLsOnlyKey, NSPasteboardWriting, NSWorkspace,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSTimer, NSURL};
use std::{cell::Cell, ptr::NonNull, rc::Rc};

/// How often the pasteboard is asked whether it changed, in seconds.
const EVERY: f64 = 0.75;
/// What password managers mark their copies with.
const CONCEALED: &str = "org.nspasteboard.ConcealedType";
/// What marks a copy that is not meant to be kept.
const TRANSIENT: &str = "org.nspasteboard.TransientType";

/// Watches the pasteboard, and tells the program what comes on it.
pub(crate) struct Watcher {
    timer: Retained<NSTimer>,
    /// The count the pasteboard had when it was last read.
    seen: Rc<Cell<isize>>,
}

impl Watcher {
    pub fn start() -> Self {
        let seen = Rc::new(Cell::new(NSPasteboard::generalPasteboard().changeCount()));
        let watched = seen.clone();
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            let pasteboard = NSPasteboard::generalPasteboard();
            let count = pasteboard.changeCount();
            if count == watched.get() {
                return;
            }
            watched.set(count);
            if let Some(message) = read(&pasteboard) {
                with(move |runtime| runtime.message(message));
            }
        });
        let timer =
            unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(EVERY, true, &block) };
        // Waking up a little late is fine, and lets the system group wake-ups.
        timer.setTolerance(EVERY / 3.0);
        Self { timer, seen }
    }

    /// Takes note that Oriel itself changed the pasteboard, so that is not read back.
    pub fn skip(&self) {
        self.seen
            .set(NSPasteboard::generalPasteboard().changeCount());
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

/// What is on the pasteboard, as a message, if it is anything to keep.
fn read(pasteboard: &NSPasteboard) -> Option<Message> {
    let types = pasteboard.types()?;
    let has = |name: &str| types.iter().any(|kind| kind.to_string() == name);
    if has(TRANSIENT) {
        return None;
    }
    let concealed = has(CONCEALED);
    let clip = files(pasteboard)
        .map(Clip::Files)
        .or_else(|| styled(pasteboard).map(Clip::Text))
        .or_else(|| image(pasteboard))?;
    let app = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .and_then(|app| app.localizedName())
        .map(|name| name.to_string());
    Some(Message::Clipboard {
        clip,
        app,
        concealed,
    })
}

/// The paths of the files on a pasteboard, if there are any.
pub(crate) fn files(pasteboard: &NSPasteboard) -> Option<Vec<String>> {
    let classes = NSArray::from_slice(&[NSURL::class()]);
    let only_files = NSNumber::numberWithBool(true);
    let only_files: &AnyObject = &only_files;
    let options = NSDictionary::from_slices(
        &[unsafe { NSPasteboardURLReadingFileURLsOnlyKey }],
        &[only_files],
    );
    let objects = unsafe { pasteboard.readObjectsForClasses_options(&classes, Some(&options)) }?;
    let paths: Vec<String> = objects
        .iter()
        .filter_map(|object| object.downcast_ref::<NSURL>()?.path())
        .map(|path| path.to_string())
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// The text on the pasteboard, if there is any.
pub(crate) fn text(pasteboard: &NSPasteboard) -> Option<String> {
    pasteboard
        .stringForType(unsafe { NSPasteboardTypeString })
        .map(|text| text.to_string())
}

/// The text on the pasteboard, with its formatting.
fn styled(pasteboard: &NSPasteboard) -> Option<Text> {
    let mut text = Text::from(text(pasteboard)?);
    for kind in unsafe { [NSPasteboardTypeRTF, NSPasteboardTypeHTML] } {
        if let Some(data) = pasteboard.dataForType(kind) {
            text.add_styles(&kind.to_string(), data.to_vec());
        }
    }
    Some(text)
}

/// The picture on the pasteboard, as PNG, if there is one.
fn image(pasteboard: &NSPasteboard) -> Option<Clip> {
    let png = pasteboard.dataForType(unsafe { NSPasteboardTypePNG });
    let data = png
        .clone()
        .or_else(|| pasteboard.dataForType(unsafe { NSPasteboardTypeTIFF }))?;
    let picture = NSBitmapImageRep::imageRepWithData(&data)?;
    let (width, height) = (picture.pixelsWide() as u32, picture.pixelsHigh() as u32);
    let png = match png {
        Some(png) => png,
        None => unsafe {
            picture.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?,
    };
    Some(Clip::Image {
        png: png.to_vec(),
        width,
        height,
    })
}

/// Puts something on the pasteboard, in place of what was there.
pub(crate) fn write(clip: &Clip) {
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    match clip {
        Clip::Text(text) => {
            for (kind, bytes) in &text.styled {
                let data = NSData::with_bytes(bytes);
                pasteboard.setData_forType(Some(&data), &NSString::from_str(kind));
            }
            let plain = NSString::from_str(&text.plain);
            pasteboard.setString_forType(&plain, unsafe { NSPasteboardTypeString });
        }
        Clip::Image { png, .. } => {
            pasteboard.setData_forType(Some(&NSData::with_bytes(png)), unsafe {
                NSPasteboardTypePNG
            });
        }
        Clip::Files(paths) => {
            let urls: Vec<Retained<NSURL>> = paths
                .iter()
                .map(|path| NSURL::fileURLWithPath(&NSString::from_str(path)))
                .collect();
            let writers: Vec<&ProtocolObject<dyn NSPasteboardWriting>> = urls
                .iter()
                .map(|url| ProtocolObject::from_ref(&**url))
                .collect();
            pasteboard.writeObjects(&NSArray::from_slice(&writers));
        }
    }
}
