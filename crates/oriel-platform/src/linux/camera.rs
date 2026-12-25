//! The camera, for the mirror, as the kernel offers it.

use crate::{
    Lens, Proxy, Sight,
    camera::{Format, Raw, Task, called},
};
use image::{
    ColorType, DynamicImage, ImageDecoder, ImageResult, Limits, codecs::jpeg::JpegDecoder,
};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Mode, OFlags},
    io::Errno,
    ioctl::{self, Updater, opcode},
    mm::{MapFlags, ProtFlags, mmap, munmap},
};
use std::{
    ffi::c_void,
    fs,
    io::Cursor,
    os::fd::OwnedFd,
    ptr::null_mut,
    slice,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// How long a camera has for its next picture.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often to look whether the camera is still needed.
const STEP: Duration = Duration::from_millis(150);
/// How long to wait for somebody who still has the camera, which may be this program.
const BUSY: Duration = Duration::from_secs(2);
/// How many pictures the camera can write into.
const BUFFERS: u32 = 4;
/// Up to this width, small pictures are enough.
const SMALL: usize = 640;
/// No camera has longer sides, but a damaged picture may say so.
const LONGEST: u32 = 8192;

// The names and numbers of the kernel, from linux/videodev2.h.
const CAPTURE: u32 = 1;
const MAPPED: u32 = 1;
const CAN_CAPTURE: u32 = 0x1;
const CAN_STREAM: u32 = 0x0400_0000;
const HAS_OWN: u32 = 0x8000_0000;
const DAMAGED: u32 = 0x40;
const MJPG: u32 = u32::from_le_bytes(*b"MJPG");
const JPEG: u32 = u32::from_le_bytes(*b"JPEG");
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const NV12: u32 = u32::from_le_bytes(*b"NV12");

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
fn run(task: &Task) -> Result<(), Sight> {
    let lens = task.lens();
    let mut devices = devices()?;
    let names: Vec<String> = devices.iter().map(|device| device.name.clone()).collect();
    let used = called(names.iter().map(String::as_str), &lens.camera).unwrap_or(0);
    let device = devices.swap_remove(used);
    drop(devices);
    let since = Instant::now();
    let mut stream = loop {
        match Stream::start(&device, lens.size.0) {
            Ok(stream) => break stream,
            Err(Errno::BUSY) if since.elapsed() < BUSY && task.is_wanted() => thread::sleep(STEP),
            Err(_) => return Err(Sight::Broken),
        }
    };
    task.say(Sight::On {
        used: names[used].clone(),
        names,
    });
    let mut last = Instant::now();
    while task.is_wanted() {
        match stream.next() {
            Ok(Some(buffer)) => {
                last = Instant::now();
                if task.needs_more() && buffer.flags & DAMAGED == 0 {
                    stream.show(&buffer, task);
                }
                stream.give(buffer).map_err(|_| Sight::Broken)?;
            }
            Ok(None) if last.elapsed() < PATIENCE => {}
            _ => return Err(Sight::Broken),
        }
    }
    Ok(())
}

/// A camera that can be used.
struct Device {
    file: OwnedFd,
    name: String,
    /// How it can arrange its pictures.
    formats: Vec<u32>,
}

/// All cameras, in the order of their numbers.
fn devices() -> Result<Vec<Device>, Sight> {
    let mut numbers: Vec<u32> = fs::read_dir("/dev")
        .map_err(|_| Sight::Missing)?
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_prefix("video")?
                .parse()
                .ok()
        })
        .collect();
    numbers.sort_unstable();
    let mut found = Vec::new();
    let mut denied = false;
    for number in numbers {
        match Device::open(&format!("/dev/video{number}")) {
            Ok(device) => found.extend(device),
            Err(Errno::ACCESS | Errno::PERM) => denied = true,
            Err(_) => {}
        }
    }
    match (found.is_empty(), denied) {
        (false, _) => Ok(found),
        (true, true) => Err(Sight::Denied),
        (true, false) => Err(Sight::Missing),
    }
}

impl Device {
    /// Opens a device, if it is a camera whose pictures can be read.
    fn open(path: &str) -> Result<Option<Self>, Errno> {
        let flags = OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = rustix::fs::open(path, flags, Mode::empty())?;
        let mut about = Capability::default();
        describe(&file, &mut about)?;
        // One camera can have several devices, such as one that only tells how bright
        // it is.
        let can = if about.all & HAS_OWN != 0 {
            about.own
        } else {
            about.all
        };
        let formats: Vec<u32> = (0..64)
            .map_while(|index| {
                let mut format = Description {
                    index,
                    kind: CAPTURE,
                    ..Description::default()
                };
                list_format(&file, &mut format).ok()?;
                Some(format.pixels)
            })
            .filter(|format| [MJPG, JPEG, YUYV, NV12].contains(format))
            .collect();
        let usable = can & CAN_CAPTURE != 0 && can & CAN_STREAM != 0 && !formats.is_empty();
        let end = about.card.iter().position(|byte| *byte == 0);
        let name = String::from_utf8_lossy(&about.card[..end.unwrap_or(about.card.len())]);
        Ok(usable.then(|| Self {
            name: name.trim().into(),
            file,
            formats,
        }))
    }
}

/// How to ask for pictures that are about this wide: how they are arranged, and how
/// large they are.
fn choice(formats: &[u32], width: usize) -> (u32, u32, u32) {
    // Large pictures only fit through the cable when they are compressed.
    let order = if width > SMALL {
        [
            (MJPG, 1280, 720),
            (JPEG, 1280, 720),
            (NV12, 1280, 720),
            (YUYV, 640, 480),
        ]
    } else {
        [
            (YUYV, 640, 480),
            (NV12, 640, 480),
            (MJPG, 640, 480),
            (JPEG, 640, 480),
        ]
    };
    let has = |(format, ..): &&(u32, u32, u32)| formats.contains(format);
    *order.iter().find(has).unwrap_or(&order[0])
}

/// The part of the memory where the camera leaves a picture.
struct Map {
    place: *mut c_void,
    length: usize,
}

impl Drop for Map {
    fn drop(&mut self) {
        // Nothing looks at it any more.
        unsafe { munmap(self.place, self.length) }.ok();
    }
}

/// A camera that is on.
struct Stream<'a> {
    device: &'a Device,
    picture: Pixels,
    maps: Vec<Map>,
    /// The last JPEG, unpacked. The next one gets the same memory.
    unpacked: Vec<u8>,
}

impl<'a> Stream<'a> {
    fn start(device: &'a Device, width: usize) -> Result<Self, Errno> {
        let file = &device.file;
        let (pixels, wide, high) = choice(&device.formats, width);
        let mut format = Arrangement {
            kind: CAPTURE,
            picture: Pixels {
                width: wide,
                height: high,
                pixels,
                ..Pixels::default()
            },
            ..Arrangement::default()
        };
        // It takes what is closest, and says what that is.
        set_format(file, &mut format)?;
        let mut request = Request {
            count: BUFFERS,
            kind: CAPTURE,
            memory: MAPPED,
            ..Request::default()
        };
        request_buffers(file, &mut request)?;
        let mut stream = Self {
            device,
            picture: format.picture,
            maps: Vec::new(),
            unpacked: Vec::new(),
        };
        for index in 0..request.count {
            let mut buffer = Buffer::at(index);
            find_buffer(file, &mut buffer)?;
            let length = buffer.length as usize;
            let (access, flags) = (ProtFlags::READ | ProtFlags::WRITE, MapFlags::SHARED);
            // The kernel says where it is, and it stays until the map is dropped.
            let place =
                unsafe { mmap(null_mut(), length, access, flags, file, buffer.place.into()) }?;
            stream.maps.push(Map { place, length });
            stream.give(buffer)?;
        }
        turn_on(file, &mut { CAPTURE })?;
        Ok(stream)
    }

    /// Waits a moment for the next picture. When there are several, the older ones go
    /// back at once.
    fn next(&self) -> Result<Option<Buffer>, Errno> {
        let mut waits = [PollFd::new(&self.device.file, PollFlags::IN)];
        let time = Timespec {
            tv_sec: 0,
            tv_nsec: STEP.subsec_nanos().into(),
        };
        match poll(&mut waits, Some(&time)) {
            Ok(0) | Err(Errno::INTR) => return Ok(None),
            Ok(_) => {}
            Err(error) => return Err(error),
        }
        if !waits[0].revents().contains(PollFlags::IN) {
            // Something is wrong, and it says so at once. Perhaps it passes.
            thread::sleep(STEP);
            return Ok(None);
        }
        let mut newest = None;
        loop {
            let mut buffer = Buffer::at(0);
            match take_buffer(&self.device.file, &mut buffer) {
                Ok(()) => {
                    if let Some(older) = newest.replace(buffer) {
                        self.give(older)?;
                    }
                }
                Err(Errno::AGAIN) => return Ok(newest),
                Err(error) => return Err(error),
            }
        }
    }

    /// Lets the camera write into a part of the memory again.
    fn give(&self, mut buffer: Buffer) -> Result<(), Errno> {
        give_buffer(&self.device.file, &mut buffer)
    }

    fn show(&mut self, buffer: &Buffer, task: &Task) {
        let Some(map) = self.maps.get(buffer.index as usize) else {
            return;
        };
        // The camera does not write there until it gets the buffer back.
        let bytes = unsafe { slice::from_raw_parts(map.place.cast::<u8>(), map.length) };
        let (width, height) = (self.picture.width as usize, self.picture.height as usize);
        let (format, least) = match self.picture.pixels {
            MJPG | JPEG => {
                let bytes = &bytes[..bytes.len().min(buffer.used as usize)];
                // Cameras send a damaged one at times. The next one is on its way.
                if let Ok(raw) = unpack(bytes, &mut self.unpacked) {
                    task.show(&raw);
                }
                return;
            }
            YUYV => (Format::Yuyv, width * 2),
            _ => (Format::Nv12, width),
        };
        task.show(&Raw {
            width,
            height,
            stride: least.max(self.picture.stride as usize),
            format,
            upside_down: false,
            bytes,
        });
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        turn_off(&self.device.file, &mut { CAPTURE }).ok();
    }
}

/// Unpacks a JPEG into `pixels`.
fn unpack<'a>(bytes: &[u8], pixels: &'a mut Vec<u8>) -> ImageResult<Raw<'a>> {
    let mut decoder = JpegDecoder::new(Cursor::new(bytes))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST);
    limits.max_image_height = Some(LONGEST);
    decoder.set_limits(limits)?;
    let (width, height) = decoder.dimensions();
    let (width, height) = (width as usize, height as usize);
    if decoder.color_type() == ColorType::Rgb8 {
        pixels.resize(width * height * 3, 0);
        decoder.read_image(pixels)?;
    } else {
        // Some see no colours, such as those that recognize faces in the dark.
        *pixels = DynamicImage::from_decoder(decoder)?.into_rgb8().into_raw();
    }
    Ok(Raw {
        width,
        height,
        stride: width * 3,
        format: Format::Rgb,
        upside_down: false,
        bytes: pixels,
    })
}

/// Declares calls of the kernel, and the structure that each of them takes.
macro_rules! calls {
    ($($name:ident($type:ty) = $kind:ident $number:literal;)+) => {$(
        fn $name(file: &OwnedFd, value: &mut $type) -> Result<(), Errno> {
            // The size of the structure is a part of the call, so the kernel refuses one
            // that it does not know.
            const CALL: ioctl::Opcode = opcode::$kind::<$type>(b'V', $number);
            unsafe { ioctl::ioctl(file, Updater::<CALL, $type>::new(value)) }
        }
    )+};
}

calls! {
    describe(Capability) = read 0;
    list_format(Description) = read_write 2;
    set_format(Arrangement) = read_write 5;
    request_buffers(Request) = read_write 8;
    find_buffer(Buffer) = read_write 9;
    give_buffer(Buffer) = read_write 15;
    take_buffer(Buffer) = read_write 17;
    turn_on(u32) = write 18;
    turn_off(u32) = write 19;
}

/// What a device can do.
#[repr(C)]
#[derive(Default)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus: [u8; 32],
    version: u32,
    /// What all devices of the same thing can do.
    all: u32,
    /// What this one can do.
    own: u32,
    reserved: [u32; 3],
}

/// One of the ways to arrange a picture.
#[repr(C)]
#[derive(Default)]
struct Description {
    index: u32,
    kind: u32,
    flags: u32,
    name: [u8; 32],
    pixels: u32,
    code: u32,
    reserved: [u32; 3],
}

/// How the pictures are.
#[repr(C)]
#[derive(Default)]
struct Arrangement {
    kind: u32,
    gap: u32,
    picture: Pixels,
    rest: [u64; 19],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Pixels {
    width: u32,
    height: u32,
    pixels: u32,
    field: u32,
    stride: u32,
    size: u32,
    /// The colours, and four bytes for each of some other things.
    more: [u32; 6],
}

/// How many pictures the camera can write into.
#[repr(C)]
#[derive(Default)]
struct Request {
    count: u32,
    kind: u32,
    memory: u32,
    can: u32,
    flags: u32,
}

/// Memory for one picture.
#[repr(C)]
#[derive(Default)]
struct Buffer {
    index: u32,
    kind: u32,
    used: u32,
    flags: u32,
    field: u32,
    gap: u32,
    time: [u64; 2],
    code: [u32; 4],
    sequence: u32,
    memory: u32,
    place: u32,
    more: u32,
    length: u32,
    reserved: [u32; 3],
}

impl Buffer {
    fn at(index: u32) -> Self {
        Self {
            index,
            kind: CAPTURE,
            memory: MAPPED,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, ImageFormat, Luma, Rgb, RgbImage};

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn structures_are_as_large_as_those_of_the_kernel() {
        assert_eq!(size_of::<Capability>(), 104);
        assert_eq!(size_of::<Description>(), 64);
        assert_eq!(size_of::<Arrangement>(), 208);
        assert_eq!(size_of::<Request>(), 20);
        assert_eq!(size_of::<Buffer>(), 88);
    }

    #[test]
    fn small_pictures_come_as_they_are() {
        let all = [MJPG, YUYV];
        assert_eq!(choice(&all, 500), (YUYV, 640, 480));
        assert_eq!(choice(&all, 1200), (MJPG, 1280, 720));
        assert_eq!(choice(&[YUYV], 1200), (YUYV, 640, 480));
        assert_eq!(choice(&[JPEG], 300), (JPEG, 640, 480));
    }

    fn jpeg(picture: &DynamicImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn every_jpeg_gets_the_same_memory() {
        let red = RgbImage::from_pixel(48, 32, Rgb([250, 5, 5]));
        let red = jpeg(&red.into());
        let mut pixels = Vec::new();
        let raw = unpack(&red, &mut pixels).unwrap();
        assert_eq!((raw.width, raw.height, raw.stride), (48, 32, 144));
        let near = |byte: u8, wanted: u8| byte.abs_diff(wanted) < 8;
        let (all, _) = raw.bytes.as_chunks::<3>();
        assert!(
            all.iter()
                .all(|[r, g, b]| near(*r, 250) && near(*g, 5) && near(*b, 5))
        );
        let place = pixels.as_ptr();
        // A damaged one in between changes nothing about that.
        assert!(unpack(&red[..20], &mut pixels).is_err());
        assert_eq!(unpack(&red, &mut pixels).unwrap().bytes.as_ptr(), place);
    }

    #[test]
    fn cameras_without_colours_are_shown_too() {
        let grey = GrayImage::from_pixel(20, 10, Luma([90]));
        let mut pixels = Vec::new();
        let raw = unpack(&jpeg(&grey.into()), &mut pixels).unwrap();
        assert_eq!((raw.width, raw.height, raw.bytes.len()), (20, 10, 600));
        assert!(raw.bytes.iter().all(|byte| byte.abs_diff(90) < 4));
    }

    #[test]
    fn a_picture_that_claims_to_be_huge_is_left_out() {
        let small = RgbImage::from_pixel(16, 16, Rgb([1, 2, 3]));
        let mut bytes = jpeg(&small.into());
        // Its height and its width follow the marker of the frame, its length and its depth.
        let frame = bytes
            .windows(2)
            .position(|pair| pair == [0xFF, 0xC0])
            .unwrap();
        bytes[frame + 5..][..4].fill(0xFF);
        assert!(unpack(&bytes, &mut Vec::new()).is_err());
    }
}
