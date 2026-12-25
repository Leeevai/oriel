//! The camera, for the mirror, through Media Foundation.
//!
//! Some editions of Windows come without that, and most people never look into the
//! mirror. So it is only loaded when somebody does.

use super::com::{Com, taken};
use crate::{
    Lens, Proxy, Sight,
    camera::{Format, Raw, Task, called},
};
use std::{
    ffi::c_void,
    mem::{size_of, transmute_copy},
    ptr::null_mut,
    slice,
    sync::Arc,
    thread,
};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL},
        Media::MediaFoundation::{
            IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSample, IMFSourceReader,
            MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
            MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION, MFMediaType_Video,
            MFSTARTUP_LITE, MFVideoFormat_RGB32,
        },
        System::{
            Com::{COINIT_MULTITHREADED, CoTaskMemFree},
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        },
    },
    core::{Error, HRESULT, Interface, PCSTR, PCWSTR, PWSTR, Result, s, w},
};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// Larger pictures than this are not needed.
const LARGE: u32 = 1280;

/// A camera that is on, or about to be. It turns off when this is dropped.
pub(crate) struct Camera {
    task: Arc<Task>,
}

impl Camera {
    pub fn start(lens: &Lens, proxy: Proxy) -> Self {
        let task = Task::new(lens, proxy);
        let works = task.clone();
        thread::Builder::new()
            .name("camera".into())
            .spawn(move || {
                if let Err(sight) = run(&works) {
                    works.say(sight);
                }
            })
            .ok();
        Self { task }
    }

    /// Changes what is needed from it. Returns whether that is possible while it is on.
    pub fn change(&self, lens: &Lens) -> bool {
        self.task.change(lens)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.task.end();
    }
}

/// Shows what a camera sees until nobody needs that, or says why there is nothing.
fn run(task: &Task) -> std::result::Result<(), Sight> {
    let _com = Com::start(COINIT_MULTITHREADED);
    let kit = Kit::load().ok_or(Sight::Broken)?;
    let lens = task.lens();
    let cameras = kit.cameras().map_err(why)?;
    let names: Vec<String> = cameras.iter().map(|(name, _)| name.clone()).collect();
    if cameras.is_empty() {
        return Err(Sight::Missing);
    }
    let used = called(names.iter().map(String::as_str), &lens.camera).unwrap_or(0);
    let source = Source(unsafe { cameras[used].1.ActivateObject() }.map_err(why)?);
    let reader = kit.reader(&source.0).map_err(why)?;
    let width = u32::try_from(lens.size.0).unwrap_or(LARGE);
    let picture = kit.arrange(&reader, width).map_err(why)?;
    task.say(Sight::On {
        used: names[used].clone(),
        names,
    });
    while task.is_wanted() {
        let sample = next(&reader).map_err(why)?;
        if let Some(sample) = sample.filter(|_| task.needs_more()) {
            picture.show(&sample, task).map_err(why)?;
        }
    }
    Ok(())
}

/// What an error means for the person.
fn why(error: Error) -> Sight {
    if error.code() == E_ACCESSDENIED {
        Sight::Denied
    } else {
        Sight::Broken
    }
}

/// A camera that has to be told when nobody needs it any more.
struct Source(IMFMediaSource);

impl Drop for Source {
    fn drop(&mut self) {
        unsafe { self.0.Shutdown() }.ok();
    }
}

/// Waits for the next picture. Now and then, there is none.
fn next(reader: &IMFSourceReader) -> Result<Option<IMFSample>> {
    let (mut flags, mut sample) = (0, None);
    unsafe { reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample)) }?;
    let over = MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0;
    if flags.cast_signed() & over != 0 {
        return Err(E_FAIL.into());
    }
    Ok(sample)
}

/// How the pictures of a camera are.
#[derive(Debug, PartialEq)]
struct Shape {
    width: usize,
    height: usize,
    /// How many bytes there are from one row to the next, and whether the last row
    /// comes first.
    stride: usize,
    upside_down: bool,
}

impl Shape {
    fn show(&self, sample: &IMFSample, task: &Task) -> Result<()> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut bytes, mut length) = (null_mut(), 0);
            buffer.Lock(&mut bytes, None, Some(&mut length))?;
            if !bytes.is_null() {
                task.show(&Raw {
                    width: self.width,
                    height: self.height,
                    stride: self.stride,
                    format: Format::Bgrx,
                    upside_down: self.upside_down,
                    bytes: slice::from_raw_parts(bytes, length as usize),
                });
            }
            buffer.Unlock()
        }
    }
}

/// A size and how many pictures there are in a second, the way that the system puts
/// two numbers into one.
type Way = (u64, u64);

/// Takes two numbers out of one.
fn both(pair: u64) -> (u32, u32) {
    ((pair >> 32) as u32, pair as u32)
}

/// Which way of a camera suits pictures that are about this wide.
fn best(ways: &[Way], width: u32) -> Option<Way> {
    let wanted = width.min(LARGE);
    let rate = |(_, rate): &Way| {
        let (pictures, seconds) = both(*rate);
        f64::from(pictures) / f64::from(seconds.max(1))
    };
    let area = |(size, _): &Way| {
        let (width, height) = both(*size);
        u64::from(width) * u64::from(height)
    };
    let smooth = |way: &&Way| rate(way) > 14.0;
    let cost = |way: &&Way| {
        let (width, _) = both(way.0);
        let missing = width < wanted;
        // Among those that are too small, the largest is best.
        let area = if missing {
            u64::MAX - area(way)
        } else {
            area(way)
        };
        (missing, area, (rate(way) - 30.0).abs() as u64)
    };
    let smooth_ones = ways.iter().filter(smooth).min_by_key(cost);
    smooth_ones
        .or_else(|| ways.iter().min_by_key(cost))
        .copied()
}

type Out = *mut *mut c_void;

/// What the system has for cameras.
struct Kit {
    stop: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(Out, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(Out) -> HRESULT,
    devices: unsafe extern "system" fn(*mut c_void, *mut Out, *mut u32) -> HRESULT,
    reader: unsafe extern "system" fn(*mut c_void, *mut c_void, Out) -> HRESULT,
}

impl Drop for Kit {
    fn drop(&mut self) {
        unsafe { (self.stop)() }.ok().ok();
    }
}

impl Kit {
    fn load() -> Option<Self> {
        // Every function is called with the types that its declaration has.
        unsafe {
            let start: unsafe extern "system" fn(u32, u32) -> HRESULT =
                function(w!("mfplat.dll"), s!("MFStartup"))?;
            let kit = Self {
                stop: function(w!("mfplat.dll"), s!("MFShutdown"))?,
                attributes: function(w!("mfplat.dll"), s!("MFCreateAttributes"))?,
                media_type: function(w!("mfplat.dll"), s!("MFCreateMediaType"))?,
                devices: function(w!("mf.dll"), s!("MFEnumDeviceSources"))?,
                reader: function(
                    w!("mfreadwrite.dll"),
                    s!("MFCreateSourceReaderFromMediaSource"),
                )?,
            };
            // Stopping what did not start is fine.
            start(MF_VERSION, MFSTARTUP_LITE).is_ok().then_some(kit)
        }
    }

    fn attributes(&self) -> Result<IMFAttributes> {
        make(|out| unsafe { (self.attributes)(out, 1) })
    }

    /// All cameras, with their names.
    fn cameras(&self) -> Result<Vec<(String, IMFActivate)>> {
        let wanted = self.attributes()?;
        let (mut list, mut count) = (null_mut(), 0);
        unsafe {
            wanted.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )?;
            (self.devices)(wanted.as_raw(), &mut list, &mut count).ok()?;
        }
        let mut cameras = Vec::new();
        for at in 0..count as usize {
            // Each of them is ours now, and so is the list.
            let camera = unsafe { IMFActivate::from_raw(*list.add(at)) };
            let (mut name, mut length) = (PWSTR::null(), 0);
            let known = unsafe {
                let key = &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME;
                camera.GetAllocatedString(key, &mut name, &mut length)
            };
            let name = known.map_or_else(|_| "Camera".into(), |()| taken(name));
            cameras.push((name, camera));
        }
        unsafe { CoTaskMemFree(Some(list.cast_const().cast())) };
        Ok(cameras)
    }

    /// Something that reads the pictures of a camera, and changes how they are arranged.
    fn reader(&self, source: &IMFMediaSource) -> Result<IMFSourceReader> {
        let wishes = self.wishes()?;
        make(|out| unsafe { (self.reader)(source.as_raw(), wishes.as_raw(), out) })
    }

    /// What a reader has to do.
    fn wishes(&self) -> Result<IMFAttributes> {
        let wishes = self.attributes()?;
        unsafe { wishes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) }?;
        Ok(wishes)
    }

    /// Asks for pictures of about that width, as blue, green and red.
    fn arrange(&self, reader: &IMFSourceReader, width: u32) -> Result<Shape> {
        let ways = (0..).map_while(|at| unsafe {
            let way = reader.GetNativeMediaType(STREAM, at).ok()?;
            let rate = way.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or_default();
            Some((way.GetUINT64(&MF_MT_FRAME_SIZE).ok()?, rate))
        });
        let ways: Vec<Way> = ways.collect();
        let set = |way: Option<Way>| -> Result<()> {
            let kind: IMFMediaType = make(|out| unsafe { (self.media_type)(out) })?;
            unsafe {
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                if let Some((size, rate)) = way {
                    kind.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
                    kind.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
                }
                reader.SetCurrentMediaType(STREAM, None, &kind)
            }
        };
        let way = best(&ways, width);
        // If it cannot be what is best, it can be anything.
        set(way).or_else(|_| set(None))?;
        let now = unsafe { reader.GetCurrentMediaType(STREAM) }?;
        let (width, height) = both(unsafe { now.GetUINT64(&MF_MT_FRAME_SIZE) }?);
        let row = width.cast_signed() * 4;
        // Where nothing else is said, the last row of such pictures comes first.
        let stride = unsafe { now.GetUINT32(&MF_MT_DEFAULT_STRIDE) };
        let stride = stride.map_or(-row, u32::cast_signed);
        Ok(Shape {
            width: width as usize,
            height: height as usize,
            stride: stride.unsigned_abs() as usize,
            upside_down: stride < 0,
        })
    }
}

/// Gets something that a function of the system makes.
fn make<T: Interface>(call: impl FnOnce(Out) -> HRESULT) -> Result<T> {
    let mut place = null_mut();
    call(&mut place).ok()?;
    if place.is_null() {
        return Err(E_FAIL.into());
    }
    Ok(unsafe { T::from_raw(place) })
}

/// Finds a function of a library that comes with the system, which stays loaded.
///
/// # Safety
///
/// `F` has to be the type of that function.
unsafe fn function<F>(library: PCWSTR, name: PCSTR) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    let place = unsafe {
        let library = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(library, name)?
    };
    Some(unsafe { transmute_copy(&place) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;
    use std::{fs, sync::Mutex};
    use windows::core::HSTRING;

    fn way(width: u64, height: u64, rate: u64) -> Way {
        (width << 32 | height, rate << 32 | 1)
    }

    #[test]
    fn the_smallest_picture_that_is_large_enough_is_best() {
        let ways = [
            way(1920, 1080, 30),
            way(640, 480, 30),
            way(1280, 720, 10),
            way(1280, 720, 60),
            way(1280, 720, 30),
        ];
        assert_eq!(best(&ways, 600), Some(ways[1]));
        assert_eq!(
            best(&ways, 1200),
            Some(ways[4]),
            "not the one that stutters"
        );
        assert_eq!(
            best(&ways, 4000),
            Some(ways[4]),
            "larger ones are not needed"
        );
        assert_eq!(best(&ways[1..2], 1200), Some(ways[1]));
        assert_eq!(
            best(&ways[2..3], 1200),
            Some(ways[2]),
            "better than nothing"
        );
        assert_eq!(best(&[], 600), None);
    }

    /// A film whose pictures are white above and black below, as a file.
    fn film(width: u32, height: u32) -> Vec<u8> {
        const COUNT: u32 = 5;
        let chunk = |name: &[u8], body: &[u8]| {
            let size = u32::try_from(body.len()).unwrap();
            [name, &size.to_le_bytes()[..], body].concat()
        };
        let list = |name: &[u8], body: &[u8]| chunk(b"LIST", &[name, body].concat());
        let numbers = |numbers: &[u32]| -> Vec<u8> {
            let bytes = numbers.iter().map(|number| number.to_le_bytes());
            bytes.flatten().collect()
        };
        let yuy2 = u32::from_le_bytes(*b"YUY2");
        let size = width * height * 2;
        let half = size as usize / 2;
        let picture = [[235, 128].repeat(half / 2), [16, 128].repeat(half / 2)].concat();
        // One of 30 pictures a second, all of them in one stream that begins at once.
        let main = [
            33_333, 0, 0, 0x10, COUNT, 0, 1, size, width, height, 0, 0, 0, 0,
        ];
        let vids = u32::from_le_bytes(*b"vids");
        let place = width | height << 16;
        let stream = [
            vids,
            yuy2,
            0,
            0,
            0,
            1,
            30,
            0,
            COUNT,
            size,
            u32::MAX,
            0,
            0,
            place,
        ];
        let format = [40, width, height, 1 | 16 << 16, yuy2, size, 0, 0, 0, 0];
        let stream = [
            chunk(b"strh", &numbers(&stream)),
            chunk(b"strf", &numbers(&format)),
        ];
        let head = [
            chunk(b"avih", &numbers(&main)),
            list(b"strl", &stream.concat()),
        ];
        let id = u32::from_le_bytes(*b"00db");
        let index = (0..COUNT).flat_map(|at| [id, 0x10, 4 + at * (size + 8), size]);
        let index: Vec<u32> = index.collect();
        let body = [
            b"AVI ".to_vec(),
            list(b"hdrl", &head.concat()),
            list(b"movi", &chunk(b"00db", &picture).repeat(COUNT as usize)),
            chunk(b"idx1", &numbers(&index)),
        ];
        chunk(b"RIFF", &body.concat())
    }

    #[test]
    fn pictures_are_the_right_way_up() {
        let _com = Com::start(COINIT_MULTITHREADED);
        // A server may come without all of this.
        let Some(kit) = Kit::load() else {
            eprintln!("There is no Media Foundation here.");
            return;
        };
        let path = std::env::temp_dir().join(format!("oriel-{}.avi", std::process::id()));
        fs::write(&path, film(64, 48)).unwrap();
        let open: unsafe extern "system" fn(PCWSTR, *mut c_void, Out) -> HRESULT =
            unsafe { function(w!("mfreadwrite.dll"), s!("MFCreateSourceReaderFromURL")) }.unwrap();
        let (name, wishes) = (HSTRING::from(path.as_path()), kit.wishes().unwrap());
        let reader: IMFSourceReader =
            make(|out| unsafe { open(PCWSTR(name.as_ptr()), wishes.as_raw(), out) }).unwrap();
        let shape = kit.arrange(&reader, 64).unwrap();
        let lens = Lens {
            size: (64, 48),
            zoom: 1.0,
            ..Lens::default()
        };
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = told.clone();
        let proxy = Proxy::new(move |message| hears.lock().unwrap().push(message));
        let task = Task::new(&lens, proxy);
        let sample = (0..10).find_map(|_| next(&reader).unwrap()).unwrap();
        shape.show(&sample, &task).unwrap();
        let picture = match told.lock().unwrap().as_slice() {
            [Message::Camera(Sight::Picture(film))] => film.take().unwrap(),
            other => panic!("there is no picture: {other:?}"),
        };
        let green = |y: usize| picture.pixels().row(y)[32] >> 8 & 0xFF;
        assert!(green(4) > 200 && green(43) < 50, "{shape:?}");
        drop(reader);
        fs::remove_file(path).ok();
    }

    #[test]
    fn the_system_can_be_asked_for_cameras() {
        let _com = Com::start(COINIT_MULTITHREADED);
        // A server may come without all of this.
        if let Some(kit) = Kit::load() {
            for (name, _) in kit.cameras().unwrap() {
                assert!(!name.is_empty());
            }
        }
    }
}
