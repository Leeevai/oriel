//! The pasteboard: what was copied, and what Oriel puts there.

use super::pasteboard;
use crate::{Clip, Message, Proxy, Text};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    ClassType,
    rc::{Retained, autoreleasepool},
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
/// What every PNG file begins with.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What was found on the pasteboard.
enum Found {
    Clip(Clip),
    Picture(File),
}

/// A file of a picture that was on the pasteboard, of any kind.
struct File(Retained<NSData>);

// SAFETY: nobody changes what came from the pasteboard, and one thread has it at a time.
unsafe impl Send for File {}

/// Watches the pasteboard, and tells the program what comes on it.
pub(crate) struct Watcher {
    timer: Retained<NSTimer>,
    /// The count the pasteboard had when it was last read.
    seen: Rc<Cell<isize>>,
}

impl Watcher {
    pub fn start(proxy: Proxy) -> Self {
        let seen = Rc::new(Cell::new(NSPasteboard::generalPasteboard().changeCount()));
        let watched = seen.clone();
        // Large pictures take a while, and what is copied after them comes after them.
        let queue = DispatchQueue::new("oriel.clipboard", None);
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            let pasteboard = NSPasteboard::generalPasteboard();
            let count = pasteboard.changeCount();
            if count == watched.get() {
                return;
            }
            watched.set(count);
            let Some((found, concealed)) = look(&pasteboard) else {
                return;
            };
            let (app, proxy) = (in_front(), proxy.clone());
            queue.exec_async(move || {
                if let Some(clip) = found.clip() {
                    proxy.send(Message::Clipboard {
                        clip,
                        app,
                        concealed,
                    });
                }
            });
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

/// What is on a pasteboard, if it is anything to keep, and whether it is a secret.
fn look(pasteboard: &NSPasteboard) -> Option<(Found, bool)> {
    let types = pasteboard.types()?;
    let has = |name: &str| types.iter().any(|kind| kind.to_string() == name);
    if has(TRANSIENT) {
        return None;
    }
    let concealed = has(CONCEALED);
    let clip = files(pasteboard)
        .map(Clip::Files)
        .or_else(|| styled(pasteboard).map(Clip::Text));
    let found = match clip {
        Some(clip) => Found::Clip(clip),
        None => Found::Picture(picture(pasteboard, &types)?),
    };
    Some((found, concealed))
}

/// The name of the application in front.
fn in_front() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    app.localizedName().map(|name| name.to_string())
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

/// The picture on the pasteboard, if there is one. `types` is what it has.
fn picture(pasteboard: &NSPasteboard, types: &NSArray<NSString>) -> Option<File> {
    let kinds = unsafe { [NSPasteboardTypePNG, NSPasteboardTypeTIFF] };
    let kind = kinds.into_iter().find(|kind| types.containsObject(kind))?;
    pasteboard::read(&pasteboard.name(), kind)
        .or_else(|| pasteboard.dataForType(kind))
        .map(File)
}

impl Found {
    /// The same in the way that the program knows. This can take a while.
    fn clip(self) -> Option<Clip> {
        match self {
            Self::Clip(clip) => Some(clip),
            Self::Picture(file) => autoreleasepool(|_| image(&file.0)),
        }
    }
}

/// Makes a PNG file of a picture, unless it is one.
fn image(file: &NSData) -> Option<Clip> {
    let picture = NSBitmapImageRep::imageRepWithData(file)?;
    let (width, height) = (picture.pixelsWide() as u32, picture.pixelsHigh() as u32);
    // SAFETY: nobody changes the file.
    let png = if unsafe { file.as_bytes_unchecked() }.starts_with(PNG) {
        file.to_vec()
    } else {
        let kind = NSBitmapImageFileType::PNG;
        let nothing = NSDictionary::new();
        unsafe { picture.representationUsingType_properties(kind, &nothing) }?.to_vec()
    };
    Some(Clip::Image { png, width, height })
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

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::ns_string;
    use oriel_draw::{Picture, Pixmap};

    fn dots() -> Pixmap {
        let red = 0xFFFF_0000;
        let mut pixels = vec![0xFF00_00FF; 6];
        pixels[1] = red;
        Pixmap::from_pixels(3, 2, pixels)
    }

    /// A pasteboard that only the test has.
    fn with_pasteboard(test: impl FnOnce(&NSPasteboard)) {
        let own = NSPasteboard::pasteboardWithUniqueName();
        own.clearContents();
        test(&own);
        own.clearContents();
    }

    #[test]
    fn pictures_become_png_files() {
        let png = dots().to_png();
        let data = NSData::with_bytes(&png);
        let tiff = NSBitmapImageRep::imageRepWithData(&data)
            .and_then(|picture| picture.TIFFRepresentation())
            .unwrap();
        for (kind, file) in unsafe { [(NSPasteboardTypePNG, data), (NSPasteboardTypeTIFF, tiff)] } {
            with_pasteboard(|own| {
                own.setData_forType(Some(&file), kind);
                let (found, concealed) = look(own).unwrap();
                assert!(!concealed);
                let Some(Clip::Image { png, width, height }) = found.clip() else {
                    panic!("it is a picture");
                };
                assert_eq!((width, height), (3, 2));
                let read = Picture::decode(&png, 10).unwrap();
                assert_eq!(read.pixels().pixels(), dots().pixels());
            });
        }
        let nothing = File(NSData::with_bytes(b"nothing"));
        assert!(Found::Picture(nothing).clip().is_none());
    }

    #[test]
    fn what_password_managers_copy_is_a_secret() {
        with_pasteboard(|own| {
            own.setString_forType(ns_string!("hunter2"), unsafe { NSPasteboardTypeString });
            assert!(!look(own).unwrap().1);
            own.setString_forType(ns_string!(""), &NSString::from_str(CONCEALED));
            assert!(look(own).unwrap().1);
            own.setString_forType(ns_string!(""), &NSString::from_str(TRANSIENT));
            assert!(look(own).is_none(), "nobody wants that to be kept");
        });
    }
}
