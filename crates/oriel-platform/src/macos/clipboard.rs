//! The pasteboard: what was copied, and what Oriel puts there.

use super::pasteboard;
use crate::{Clip, Message, Proxy, Text};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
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
/// How long it is left alone after a change, in seconds. Programs clear it, which is the
/// change, and then put one kind after the other on it. What it is may come last.
const SETTLES: f64 = 0.1;
/// How often it is read before nothing is expected to come any more.
const TRIES: u8 = 8;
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
    board: Rc<Board>,
}

impl Watcher {
    pub fn start(proxy: Proxy) -> Self {
        let board = Rc::new(Board::new(NSPasteboard::generalPasteboard(), proxy));
        let watched = board.clone();
        let timer = after(EVERY, true, move || watched.look());
        // Waking up a little late is fine, and lets the system group wake-ups.
        timer.setTolerance(EVERY / 3.0);
        Self { timer, board }
    }

    /// Does not wait for the next time to look at the pasteboard.
    pub fn look(&self) {
        self.board.look();
    }

    /// Takes note that Oriel itself changed the pasteboard, so that is not read back.
    pub fn skip(&self) {
        self.board.seen.set(self.board.pasteboard.changeCount());
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

/// Does something after so many seconds, once or again and again.
fn after(seconds: f64, again: bool, what: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| what());
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, again, &block) }
}

/// A pasteboard, and how much of it the program knows.
struct Board {
    pasteboard: Retained<NSPasteboard>,
    /// The count it had when the program last heard of it.
    seen: Cell<isize>,
    /// How often it was read in vain, and the count it had then.
    tried: Cell<(isize, u8)>,
    /// Large pictures take a while, and what is copied after them comes after them.
    queue: DispatchRetained<DispatchQueue>,
    proxy: Proxy,
}

impl Board {
    fn new(pasteboard: Retained<NSPasteboard>, proxy: Proxy) -> Self {
        let count = pasteboard.changeCount();
        Self {
            pasteboard,
            seen: Cell::new(count),
            tried: Cell::new((count, 0)),
            queue: DispatchQueue::new("oriel.clipboard", None),
            proxy,
        }
    }

    fn has_news(&self) -> bool {
        self.pasteboard.changeCount() != self.seen.get()
    }

    /// Has the pasteboard read in a moment, if it changed.
    fn look(self: &Rc<Self>) {
        if self.has_news() {
            let (board, count) = (self.clone(), self.pasteboard.changeCount());
            after(SETTLES, false, move || board.read(count));
        }
    }

    /// Tells the program what is there, if it is still what came with this count.
    fn read(self: &Rc<Self>, count: isize) {
        if !self.has_news() {
            return;
        }
        let found = look(&self.pasteboard);
        if self.pasteboard.changeCount() != count {
            // Something else has come in the meantime. It needs its moment, too.
            self.look();
            return;
        }
        let Some((found, concealed)) = found else {
            // It may be cleared already for something large that is still on its way.
            let (before, tries) = self.tried.get();
            let tries = if before == count { tries + 1 } else { 1 };
            self.tried.set((count, tries));
            if tries == TRIES {
                self.seen.set(count);
            }
            return;
        };
        self.seen.set(count);
        let (app, proxy) = (in_front(), self.proxy.clone());
        self.queue.exec_async(move || {
            if let Some(clip) = found.clip() {
                proxy.send(Message::Clipboard {
                    clip,
                    app,
                    concealed,
                });
            }
        });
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
    use std::{sync::mpsc::channel, time::Duration};

    const SOON: Duration = Duration::from_secs(20);

    fn dots() -> Pixmap {
        let red = 0xFFFF_0000;
        let mut pixels = vec![0xFF00_00FF; 6];
        pixels[1] = red;
        Pixmap::from_pixels(3, 2, pixels)
    }

    /// A pasteboard that only the test has.
    fn with_pasteboard(test: impl FnOnce(&Retained<NSPasteboard>)) {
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
    fn what_comes_a_while_after_the_change_is_not_missed() {
        with_pasteboard(|own| {
            let (sender, receiver) = channel();
            let proxy = Proxy::new(move |message| sender.send(message).unwrap());
            let board = Rc::new(Board::new(own.clone(), proxy));
            let copy = |text| own.setString_forType(text, unsafe { NSPasteboardTypeString });
            assert!(!board.has_news());
            let first = own.clearContents();
            board.read(first);
            assert!(board.has_news(), "it is not over yet");
            copy(ns_string!("late"));
            board.read(first);
            assert!(!board.has_news());
            let Ok(Message::Clipboard { clip, .. }) = receiver.recv_timeout(SOON) else {
                panic!("the program has to know");
            };
            assert!(matches!(clip, Clip::Text(text) if text.plain == "late"));
            let hears_nothing = || {
                board.queue.exec_sync(|| {});
                receiver.try_recv().is_err()
            };
            board.read(first);
            assert!(hears_nothing(), "once is enough");

            // Some programs clear it and leave it at that.
            let empty = own.clearContents();
            for _ in 0..TRIES {
                assert!(board.has_news());
                board.read(empty);
            }
            assert!(!board.has_news());

            // It may say in a moment that this is a secret.
            own.clearContents();
            copy(ns_string!("too early"));
            board.read(empty);
            assert!(board.has_news() && hears_nothing(), "it was read too early");
        });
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
