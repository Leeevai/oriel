//! The clipboard: what was copied, and what Oriel puts there.
//!
//! Other programs may have it open for a while, or take their time to hand over
//! what they only promised. So a thread of its own reads and writes it.

use super::{com::Com, programs};
use crate::{Clip, MOST_STYLES, Message, Proxy, Text};
use oriel_draw::{Picture, pixel};
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        Graphics::Gdi::{BI_BITFIELDS, BITMAPINFOHEADER, BITMAPV5HEADER, LCS_GM_IMAGES},
        System::{
            Com::COINIT_APARTMENTTHREADED,
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
                GetClipboardOwner, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT},
        },
        UI::{
            ColorSystem::LCS_sRGB,
            Shell::{DROPFILES, DragQueryFileW, HDROP},
            WindowsAndMessaging::GetForegroundWindow,
        },
    },
    core::{HSTRING, PCWSTR, Param, w},
};

/// How long to leave the clipboard alone after something was copied. Many programs
/// first promise what they copy and then put it there, which fails if somebody else
/// has the clipboard open in between.
const SETTLE: Duration = Duration::from_millis(120);
/// How long to wait before the clipboard is tried again, when others have it.
const PAUSE: Duration = Duration::from_millis(10);
/// How often that is tried when nobody waits for it, and when the panel does.
const PATIENT: u32 = 100;
const HURRIED: u32 = 5;

/// The formats that have the formatting of text.
const STYLES: [&str; 2] = ["Rich Text Format", "HTML Format"];

/// What to do with the clipboard.
enum Job {
    Read,
    Write(Clip),
}

pub(crate) struct Clipboard {
    window: HWND,
    proxy: Proxy,
    /// What the thread has yet to do, once there was anything to do.
    jobs: Option<Sender<Job>>,
}

impl Clipboard {
    pub fn new(window: HWND, proxy: Proxy) -> Self {
        Self {
            window,
            proxy,
            jobs: None,
        }
    }

    /// Has the system tell the window when something is copied, or stop doing so.
    pub fn watch(&self, on: bool) {
        let done = unsafe {
            if on {
                AddClipboardFormatListener(self.window)
            } else {
                RemoveClipboardFormatListener(self.window)
            }
        };
        if let Err(error) = done {
            eprintln!("oriel: cannot follow the clipboard: {error}");
        }
    }

    /// Reads what was copied. It comes as [`Message::Clipboard`].
    pub fn read(&mut self) {
        self.give(Job::Read);
    }

    /// Puts something on the clipboard, in place of what was there.
    pub fn write(&mut self, clip: &Clip) {
        self.give(Job::Write(clip.clone()));
    }

    fn give(&mut self, job: Job) {
        let (window, proxy) = (self.window.0 as isize, self.proxy.clone());
        let jobs = self.jobs.get_or_insert_with(|| {
            let (send, jobs) = channel();
            let thread = thread::Builder::new().name("clipboard".into());
            thread.spawn(move || work(window, &jobs, &proxy)).ok();
            send
        });
        jobs.send(job).ok();
    }
}

fn work(window: isize, jobs: &Receiver<Job>, proxy: &Proxy) {
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    let window = HWND(window as *mut _);
    let mut next = None;
    while let Some(job) = next.take().or_else(|| jobs.recv().ok()) {
        match job {
            Job::Read => {
                thread::sleep(SETTLE);
                next = after_reads(jobs);
                if let Some(message) = read(window) {
                    proxy.send(message);
                }
            }
            Job::Write(clip) => write(window, &clip),
        }
    }
}

/// What there is to do after everything that was copied by now, since one look is
/// enough for all of that.
fn after_reads(jobs: &Receiver<Job>) -> Option<Job> {
    jobs.try_iter().find(|job| !matches!(job, Job::Read))
}

/// The text on the clipboard, if there is any.
pub(crate) fn text(window: HWND) -> Option<String> {
    Open::new(window, HURRIED)?.text()
}

/// What was copied, unless it was Oriel that put it there.
fn read(window: HWND) -> Option<Message> {
    let open = Open::new(window, PATIENT)?;
    let owner = unsafe { GetClipboardOwner() }.ok();
    if owner == Some(window) {
        return None;
    }
    let concealed = open.is_secret();
    let files = || open.files().map(Clip::Files);
    let known = files()
        .or_else(|| open.styled().map(Clip::Text))
        .or_else(|| open.png());
    let bitmap = if known.is_none() { open.bitmap() } else { None };
    // Others can have it while the rest is done.
    drop(open);
    let clip = known.or_else(|| {
        let picture = Picture::decode(&bitmap?, usize::MAX)?;
        let pixels = picture.pixels();
        Some(Clip::Image {
            png: pixels.to_png(),
            width: pixels.width() as u32,
            height: pixels.height() as u32,
        })
    })?;
    // Some programs do not say that it was them, but they are in front then.
    let window = owner.unwrap_or_else(|| unsafe { GetForegroundWindow() });
    Some(Message::Clipboard {
        clip,
        app: programs::behind(window).map(|path| programs::name(&path)),
        concealed,
    })
}

fn write(window: HWND, clip: &Clip) {
    let formats = formats(clip);
    let Some(open) = Open::new(window, PATIENT) else {
        eprintln!("oriel: another program does not let go of the clipboard");
        return;
    };
    unsafe { EmptyClipboard() }.ok();
    for (format, bytes) in formats {
        open.put(format, &bytes);
    }
}

/// The number of a format that has a name.
fn named(name: impl Param<PCWSTR>) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

/// The clipboard, while nobody else can change it.
struct Open;

impl Open {
    /// Opens it for a window, as soon as others are done with it.
    fn new(window: HWND, tries: u32) -> Option<Self> {
        for again in 0..tries {
            if again > 0 {
                thread::sleep(PAUSE);
            }
            if unsafe { OpenClipboard(Some(window)) }.is_ok() {
                return Some(Self);
            }
        }
        None
    }

    fn has(&self, format: u32) -> bool {
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    }

    /// Looks at what there is in a format.
    fn get<T>(&self, format: u32, look: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
        if !self.has(format) {
            return None;
        }
        let memory = HGLOBAL(unsafe { GetClipboardData(format) }.ok()?.0);
        let start = unsafe { GlobalLock(memory) };
        if start.is_null() {
            return None;
        }
        // It is there as long as it is locked.
        let bytes = unsafe { std::slice::from_raw_parts(start.cast(), GlobalSize(memory)) };
        let seen = look(bytes);
        unsafe { GlobalUnlock(memory) }.ok();
        seen
    }

    fn put(&self, format: u32, bytes: &[u8]) {
        let Some(memory) = memory(bytes) else {
            return;
        };
        if unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }.is_err() {
            // It is only the system's when that worked.
            unsafe { GlobalFree(Some(memory)) }.ok();
        }
    }

    /// Whether whoever put it there does not want it to be kept, as password
    /// managers do.
    fn is_secret(&self) -> bool {
        let kept = self.get(named(w!("CanIncludeInClipboardHistory")), |bytes| {
            Some(bytes.iter().any(|byte| *byte != 0))
        });
        kept == Some(false)
            || self.has(named(w!("ExcludeClipboardContentFromMonitorProcessing")))
            || self.has(named(w!("Clipboard Viewer Ignore")))
    }

    fn text(&self) -> Option<String> {
        self.get(CF_UNICODETEXT.0.into(), |bytes| {
            let (units, _) = bytes.as_chunks();
            let units = units.iter().map(|unit| u16::from_le_bytes(*unit));
            let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
            (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
        })
    }

    /// The text with its formatting.
    fn styled(&self) -> Option<Text> {
        let mut text = Text::from(self.text()?);
        for kind in STYLES {
            let bytes = self.get(named(&HSTRING::from(kind)), |bytes| {
                (bytes.len() <= MOST_STYLES).then(|| bytes.to_vec())
            });
            text.add_styles(kind, bytes.unwrap_or_default());
        }
        Some(text)
    }

    fn files(&self) -> Option<Vec<String>> {
        if !self.has(CF_HDROP.0.into()) {
            return None;
        }
        let files = unsafe { GetClipboardData(CF_HDROP.0.into()) }.ok()?;
        Some(paths(HDROP(files.0))).filter(|paths| !paths.is_empty())
    }

    /// A picture that is there as a PNG file.
    fn png(&self) -> Option<Clip> {
        self.get(named(w!("PNG")), |bytes| {
            let (width, height) = png_size(bytes)?;
            Some(Clip::Image {
                png: bytes.to_vec(),
                width,
                height,
            })
        })
    }

    /// Any other picture, as a BMP file.
    fn bitmap(&self) -> Option<Vec<u8>> {
        self.get(CF_DIB.0.into(), bitmap_file)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() }.ok();
    }
}

/// Copies bytes to where other programs can have them.
pub(crate) fn memory(bytes: &[u8]) -> Option<HGLOBAL> {
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }.ok()?;
    unsafe {
        let start: *mut u8 = GlobalLock(memory).cast();
        if start.is_null() {
            GlobalFree(Some(memory)).ok();
            return None;
        }
        start.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        // It says that it fails once nobody has it locked any more.
        GlobalUnlock(memory).ok();
    }
    Some(memory)
}

/// The paths of files that are copied or dragged.
pub(crate) fn paths(files: HDROP) -> Vec<String> {
    let count = unsafe { DragQueryFileW(files, u32::MAX, None) };
    let path = |file| {
        let length = unsafe { DragQueryFileW(files, file, None) } as usize;
        let mut path = vec![0; length + 1];
        unsafe { DragQueryFileW(files, file, Some(&mut path)) };
        String::from_utf16_lossy(&path[..length])
    };
    (0..count).map(path).collect()
}

/// The width and height of a PNG file, which are always at the same place.
fn png_size(file: &[u8]) -> Option<(u32, u32)> {
    if !file.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let number = |at: usize| Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}

/// Pixels as they are on the clipboard, as a BMP file. That starts with where in the
/// file the pixels begin.
fn bitmap_file(copied: &[u8]) -> Option<Vec<u8>> {
    const START: usize = 14;
    let number = |at: usize| Some(u32::from_le_bytes(copied.get(at..at + 4)?.try_into().ok()?));
    let (header, depth) = (number(0)? as usize, number(12)? >> 16);
    let (packing, colors) = (number(16)?, number(32)? as usize);
    if header < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    // Longer headers say themselves which bits are for which colour.
    let short = header == size_of::<BITMAPINFOHEADER>();
    let masks = if short && packing == BI_BITFIELDS.0 {
        3
    } else {
        0
    };
    let table = match depth {
        1..=8 if colors == 0 => 1 << depth,
        _ => colors,
    };
    let begin = START + header + (masks + table) * 4;
    let mut file = b"BM".to_vec();
    file.extend(((START + copied.len()) as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend((begin as u32).to_le_bytes());
    file.extend(copied);
    Some(file)
}

/// What goes on the clipboard, in the formats that programs look for.
fn formats(clip: &Clip) -> Vec<(u32, Vec<u8>)> {
    match clip {
        Clip::Text(text) => {
            let styles = text.styled.iter();
            let styles = styles.map(|(kind, bytes)| (named(&HSTRING::from(kind)), bytes.clone()));
            // Those with more in them come first.
            let plain = (CF_UNICODETEXT.0.into(), wide(&text.plain));
            styles.chain([plain]).collect()
        }
        Clip::Image { png, .. } => {
            let mut formats = vec![(named(w!("PNG")), png.clone())];
            formats.extend(pixels(png).map(|pixels| (CF_DIBV5.0.into(), pixels)));
            formats
        }
        Clip::Files(paths) => vec![(CF_HDROP.0.into(), files(paths))],
    }
}

/// Text with the zero at its end that other programs look for.
fn wide(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// Files as a list that ends with an empty path.
pub(crate) fn files(paths: &[String]) -> Vec<u8> {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: true.into(),
        ..Default::default()
    };
    let mut bytes = bytes_of(&header).to_vec();
    bytes.extend(paths.iter().flat_map(|path| wide(path)));
    bytes.extend([0; 2]);
    bytes
}

/// A picture as most programs want it: rows from the bottom up, with four bytes for
/// each pixel.
fn pixels(png: &[u8]) -> Option<Vec<u8>> {
    let picture = Picture::decode(png, usize::MAX)?;
    let pixels = picture.pixels();
    let header = BITMAPV5HEADER {
        bV5Size: size_of::<BITMAPV5HEADER>() as u32,
        bV5Width: pixels.width() as i32,
        bV5Height: pixels.height() as i32,
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5SizeImage: (pixels.pixels().len() * 4) as u32,
        bV5RedMask: 0x00FF_0000,
        bV5GreenMask: 0x0000_FF00,
        bV5BlueMask: 0x0000_00FF,
        bV5AlphaMask: 0xFF00_0000,
        bV5CSType: LCS_sRGB.0 as u32,
        bV5Intent: LCS_GM_IMAGES as u32,
        ..Default::default()
    };
    let mut bytes = bytes_of(&header).to_vec();
    for y in (0..pixels.height()).rev() {
        for &packed in pixels.row(y) {
            let color = pixel::unpack(packed);
            bytes.extend([color.b, color.g, color.r, color.a]);
        }
    }
    Some(bytes)
}

/// The bytes that a description for the system is made of.
fn bytes_of<T: Copy>(header: &T) -> &[u8] {
    // Those that are used here have no gaps.
    unsafe { std::slice::from_raw_parts((&raw const *header).cast(), size_of::<T>()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::Pixmap;

    fn picture() -> Pixmap {
        // One pixel can be seen through.
        let pixels = [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0x8000_0000];
        Pixmap::from_pixels(2, 2, pixels.to_vec())
    }

    #[test]
    fn copied_pictures_look_the_same_in_every_format() {
        let copied = pixels(&picture().to_png()).unwrap();
        let read = Picture::decode(&bitmap_file(&copied).unwrap(), usize::MAX).unwrap();
        assert_eq!(read.pixels().pixels(), picture().pixels());
    }

    #[test]
    fn pictures_of_older_programs_are_read_too() {
        // Two pixels of three bytes, from a short header.
        let mut copied = Vec::new();
        for number in [40_u32, 2, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0] {
            copied.extend(number.to_le_bytes());
        }
        copied.extend([0, 0, 255, 255, 0, 0, 0, 0]);
        let read = Picture::decode(&bitmap_file(&copied).unwrap(), usize::MAX).unwrap();
        assert_eq!(read.pixels().pixels(), [0xFFFF_0000, 0xFF00_00FF]);

        // Eight pixels of one bit, with a table of two colours.
        let mut copied = Vec::new();
        for number in [40_u32, 8, 1, 1 << 16 | 1, 0, 0, 0, 0, 0, 0, 0, 0xFF_FFFF] {
            copied.extend(number.to_le_bytes());
        }
        copied.extend([0b1000_0001, 0, 0, 0]);
        let read = Picture::decode(&bitmap_file(&copied).unwrap(), usize::MAX).unwrap();
        assert_eq!(read.pixels().row(0)[0], 0xFFFF_FFFF);
        assert_eq!(read.pixels().row(0)[1], 0xFF00_0000);
    }

    #[test]
    fn what_is_no_picture_is_left_alone() {
        assert_eq!(bitmap_file(&[]), None);
        let nonsense = bitmap_file(&[12; 60]).unwrap();
        assert!(Picture::decode(&nonsense, usize::MAX).is_none());
        assert_eq!(png_size(b"GIF89a"), None);
        assert_eq!(png_size(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(png_size(&picture().to_png()), Some((2, 2)));
    }

    #[test]
    fn files_are_listed_the_way_the_system_does() {
        let list = [r"C:\One.txt", r"D:\Two words\ñ🎵.png"].map(str::to_owned);
        let memory = memory(&files(&list)).unwrap();
        assert_eq!(paths(HDROP(memory.0)), list);
        unsafe { GlobalFree(Some(memory)) }.ok();
    }

    #[test]
    fn several_copies_in_a_row_are_read_once() {
        let (send, jobs) = channel();
        let write = Job::Write(Clip::Text("text".into()));
        for job in [Job::Read, Job::Read, write, Job::Read] {
            send.send(job).unwrap();
        }
        // What the person wants there is not lost, and neither is what comes after.
        assert!(matches!(after_reads(&jobs), Some(Job::Write(_))));
        assert!(matches!(jobs.try_recv(), Ok(Job::Read)));
        assert!(after_reads(&jobs).is_none());
    }

    #[test]
    fn what_is_written_can_be_read() {
        // Without a window, nobody owns what is there.
        let nobody = HWND::default();
        if Open::new(nobody, PATIENT).is_none() {
            return;
        }
        let mut words = Text::from("line\nñ🎵");
        words.add_styles(STYLES[1], b"Version:0.9\r\n<b>line</b>".to_vec());
        write(nobody, &Clip::Text(words.clone()));
        assert_eq!(text(nobody).as_deref(), Some("line\nñ🎵"));
        let read = Open::new(nobody, PATIENT).unwrap().styled().unwrap();
        // The system may add zeros at the end.
        assert_eq!(read.plain, words.plain);
        assert!(read.styled[0].1.starts_with(&words.styled[0].1));
        let png = picture().to_png();
        let (width, height) = (2, 2);
        let image = Clip::Image { png, width, height };
        write(nobody, &image);
        let open = Open::new(nobody, PATIENT).unwrap();
        assert_eq!(open.png(), Some(image));
        let bitmap = Picture::decode(&open.bitmap().unwrap(), usize::MAX).unwrap();
        assert_eq!(bitmap.pixels().row(0)[..], picture().row(0)[..]);
        assert!(!open.is_secret());
        assert_eq!(open.text(), None);
    }
}
