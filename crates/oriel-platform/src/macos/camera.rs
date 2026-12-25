//! The camera, for the mirror.
//!
//! What the system has for that is large, and most people never look into the mirror.
//! So it is only loaded when somebody does.

use crate::{
    Lens, Proxy, Sight,
    camera::{Format, Raw, Task, called, lock},
};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool, NSObject},
};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSNumber, NSString, ns_string};
use std::{
    ffi::{CStr, c_void},
    mem::transmute_copy,
    sync::{Arc, Mutex, OnceLock},
};

const LIBRARY: &CStr = c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation";
/// Pictures with blue, green, red and nothing.
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// How the system calls a picture that is only looked at.
const READ_ONLY: u64 = 1;
/// Up to this width, small pictures are enough.
const SMALL: usize = 640;

/// A camera that is on, or about to be. It turns off when this is dropped.
pub(crate) struct Camera {
    shared: Arc<Shared>,
}

struct Shared {
    task: Arc<Task>,
    /// What the system does with the camera, once it does something.
    session: Mutex<Option<Session>>,
    /// Turning a camera on and off takes a while. That happens there.
    queue: DispatchRetained<DispatchQueue>,
}

/// The session and what gets its pictures.
struct Session(Retained<AnyObject>, #[expect(dead_code)] Retained<Eye>);

// The system lets every thread use a session, and only one at a time does.
unsafe impl Send for Session {}

impl Camera {
    pub fn start(lens: &Lens, proxy: Proxy) -> Self {
        let shared = Arc::new(Shared {
            task: Task::new(lens, proxy),
            session: Mutex::new(None),
            queue: DispatchQueue::new("oriel.camera", None),
        });
        let this = shared.clone();
        shared.queue.exec_async(move || Shared::open(&this));
        Self { shared }
    }

    /// Changes what is needed from it. Returns whether that is possible while it is on.
    pub fn change(&self, lens: &Lens) -> bool {
        self.shared.task.change(lens)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.shared.task.end();
        let shared = self.shared.clone();
        self.shared.queue.exec_async(move || {
            if let Some(Session(session, _)) = lock(&shared.session).take() {
                let _: () = unsafe { msg_send![&*session, stopRunning] };
            }
        });
    }
}

/// Whether the person lets Oriel use the camera.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Permission {
    Unasked,
    Granted,
    Denied,
}

impl Shared {
    /// Turns the camera on, after asking the person the first time.
    fn open(this: &Arc<Self>) {
        let Some(kit) = Kit::get() else {
            this.task.say(Sight::Broken);
            return;
        };
        match kit.permission() {
            Permission::Granted => this.run(kit),
            Permission::Denied => this.task.say(Sight::Denied),
            Permission::Unasked => {
                this.task.say(Sight::Asked);
                let shared = this.clone();
                kit.ask(move |granted| {
                    let this = shared.clone();
                    shared.queue.exec_async(move || {
                        if granted {
                            this.run(kit);
                        } else {
                            this.task.say(Sight::Denied);
                        }
                    });
                });
            }
        }
    }

    fn run(self: &Arc<Self>, kit: &'static Kit) {
        if !self.task.is_wanted() {
            return;
        }
        autoreleasepool(|_| {
            let lens = self.task.lens();
            let cameras = kit.cameras();
            let names: Vec<String> = cameras.iter().map(|(name, _)| name.clone()).collect();
            let Some(used) = kit.choose(&cameras, &lens.camera) else {
                self.task.say(Sight::Missing);
                return;
            };
            let eye = Eye::new(self.task.clone());
            let Some(session) = kit.session(&cameras[used].1, &eye, lens.size.0) else {
                self.task.say(Sight::Broken);
                return;
            };
            self.task.say(Sight::On {
                used: names[used].clone(),
                names,
            });
            let _: () = unsafe { msg_send![&*session, startRunning] };
            // Whoever drops the camera waits behind this, and then turns it off.
            *lock(&self.session) = Some(Session(session, eye));
        });
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OrielEye"]
    #[ivars = Arc<Task>]
    /// Gets the pictures.
    struct Eye;

    impl Eye {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn sees(&self, _output: &AnyObject, buffer: *const c_void, _connection: &AnyObject) {
            let task = self.ivars();
            if let Some(kit) = Kit::get().filter(|_| task.needs_more()) {
                kit.show(buffer, task);
            }
        }
    }
);

impl Eye {
    fn new(task: Arc<Task>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(task);
        unsafe { msg_send![super(this), init] }
    }
}

type Buffer = *mut c_void;

/// What the system has for cameras.
struct Kit {
    library: *mut c_void,
    device: &'static AnyClass,
    image: unsafe extern "C" fn(*const c_void) -> Buffer,
    lock: unsafe extern "C" fn(Buffer, u64) -> i32,
    unlock: unsafe extern "C" fn(Buffer, u64) -> i32,
    bytes: unsafe extern "C" fn(Buffer) -> *const u8,
    stride: unsafe extern "C" fn(Buffer) -> usize,
    width: unsafe extern "C" fn(Buffer) -> usize,
    height: unsafe extern "C" fn(Buffer) -> usize,
}

// These are addresses of what stays loaded.
unsafe impl Send for Kit {}
unsafe impl Sync for Kit {}

impl Kit {
    /// Loads it, the first time.
    fn get() -> Option<&'static Self> {
        static KIT: OnceLock<Option<Kit>> = OnceLock::new();
        KIT.get_or_init(Self::load).as_ref()
    }

    fn load() -> Option<Self> {
        let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_LAZY) };
        if library.is_null() {
            return None;
        }
        // Every function is called with the types that its declaration has.
        unsafe {
            Some(Self {
                library,
                device: AnyClass::get(c"AVCaptureDevice")?,
                image: function(library, c"CMSampleBufferGetImageBuffer")?,
                lock: function(library, c"CVPixelBufferLockBaseAddress")?,
                unlock: function(library, c"CVPixelBufferUnlockBaseAddress")?,
                bytes: function(library, c"CVPixelBufferGetBaseAddress")?,
                stride: function(library, c"CVPixelBufferGetBytesPerRow")?,
                width: function(library, c"CVPixelBufferGetWidth")?,
                height: function(library, c"CVPixelBufferGetHeight")?,
            })
        }
    }

    /// A name that the system gave to something.
    fn name(&self, symbol: &CStr) -> Option<&'static NSString> {
        let place = unsafe { libc::dlsym(self.library, symbol.as_ptr()) };
        let place = place.cast::<*const NSString>();
        unsafe { place.as_ref().and_then(|name| name.as_ref()) }
    }

    fn video(&self) -> Option<&'static NSString> {
        self.name(c"AVMediaTypeVideo")
    }

    fn permission(&self) -> Permission {
        let Some(video) = self.video() else {
            return Permission::Denied;
        };
        let status: isize =
            unsafe { msg_send![self.device, authorizationStatusForMediaType: video] };
        // The system ends programs that ask without giving a reason. It is in the
        // bundle, which a program that was only just built does not have.
        let reason = ns_string!("NSCameraUsageDescription");
        let can_ask = || NSBundle::mainBundle().objectForInfoDictionaryKey(reason);
        match status {
            0 if can_ask().is_some() => Permission::Unasked,
            3 => Permission::Granted,
            _ => Permission::Denied,
        }
    }

    fn ask(&self, answer: impl Fn(bool) + 'static) {
        let Some(video) = self.video() else {
            return answer(false);
        };
        let done = RcBlock::new(move |granted: Bool| answer(granted.as_bool()));
        let _: () = unsafe {
            msg_send![self.device, requestAccessForMediaType: video, completionHandler: &*done]
        };
    }

    /// All cameras, with their names.
    fn cameras(&self) -> Vec<(String, Retained<AnyObject>)> {
        let kinds = [
            c"AVCaptureDeviceTypeBuiltInWideAngleCamera",
            c"AVCaptureDeviceTypeExternal",
            c"AVCaptureDeviceTypeContinuityCamera",
        ];
        let kinds: Vec<_> = kinds.iter().filter_map(|kind| self.name(kind)).collect();
        let (Some(search), Some(video)) = (
            AnyClass::get(c"AVCaptureDeviceDiscoverySession"),
            self.video(),
        ) else {
            return Vec::new();
        };
        let found: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                search,
                discoverySessionWithDeviceTypes: &*NSArray::from_slice(&kinds),
                mediaType: video,
                position: 0_isize,
            ]
        };
        let devices: Option<Retained<NSArray<AnyObject>>> =
            found.and_then(|found| unsafe { msg_send![&*found, devices] });
        let named = |device: Retained<AnyObject>| {
            let name: Retained<NSString> = unsafe { msg_send![&*device, localizedName] };
            (name.to_string(), device)
        };
        devices.map_or_else(Vec::new, |devices| devices.iter().map(named).collect())
    }

    /// The place of the camera with a name, or else of the one the system prefers.
    fn choose(&self, cameras: &[(String, Retained<AnyObject>)], name: &str) -> Option<usize> {
        let usual: Option<Retained<AnyObject>> =
            unsafe { msg_send![self.device, defaultDeviceWithMediaType: self.video()?] };
        let is_usual = |device: &AnyObject| {
            let usual = usual.as_deref();
            usual.is_some_and(|usual| unsafe { msg_send![device, isEqual: usual] })
        };
        let names = cameras.iter().map(|(name, _)| name.as_str());
        called(names, name)
            .or_else(|| cameras.iter().position(|(_, device)| is_usual(device)))
            .or((!cameras.is_empty()).then_some(0))
    }

    /// Connects a camera with what gets its pictures.
    fn session(&self, camera: &AnyObject, eye: &Eye, width: usize) -> Option<Retained<AnyObject>> {
        let new = |name: &CStr| -> Option<Retained<AnyObject>> {
            unsafe { msg_send![AnyClass::get(name)?, new] }
        };
        let session = new(c"AVCaptureSession")?;
        let output = new(c"AVCaptureVideoDataOutput")?;
        let input: Result<Retained<AnyObject>, Retained<NSError>> = unsafe {
            let class = AnyClass::get(c"AVCaptureDeviceInput")?;
            msg_send![class, deviceInputWithDevice: camera, error: _]
        };
        let input = input.ok()?;
        let format = NSNumber::new_u32(BGRA);
        let settings = NSDictionary::from_slices(&[ns_string!("PixelFormatType")], &[&*format]);
        let size = if width > SMALL {
            c"AVCaptureSessionPreset1280x720"
        } else {
            c"AVCaptureSessionPreset640x480"
        };
        let pictures = DispatchQueue::new("oriel.camera.pictures", None);
        unsafe {
            let fits: bool = msg_send![&*session, canAddInput: &*input];
            let gives: bool = msg_send![&*session, canAddOutput: &*output];
            if !fits || !gives {
                return None;
            }
            let _: () = msg_send![&*session, addInput: &*input];
            let _: () = msg_send![&*session, addOutput: &*output];
            if let Some(size) = self.name(size) {
                let can: bool = msg_send![&*session, canSetSessionPreset: size];
                if can {
                    let _: () = msg_send![&*session, setSessionPreset: size];
                }
            }
            let _: () = msg_send![&*output, setVideoSettings: &*settings];
            let _: () = msg_send![&*output, setAlwaysDiscardsLateVideoFrames: true];
            let _: () = msg_send![&*output, setSampleBufferDelegate: eye, queue: &*pictures];
        }
        Some(session)
    }

    /// Shows the picture that a camera left.
    fn show(&self, buffer: *const c_void, task: &Task) {
        unsafe {
            let image = (self.image)(buffer);
            if image.is_null() || (self.lock)(image, READ_ONLY) != 0 {
                return;
            }
            let (stride, bytes) = ((self.stride)(image), (self.bytes)(image));
            let height = (self.height)(image);
            if !bytes.is_null() {
                task.show(&Raw {
                    width: (self.width)(image),
                    height,
                    stride,
                    format: Format::Bgrx,
                    upside_down: false,
                    bytes: std::slice::from_raw_parts(bytes, stride * height),
                });
            }
            (self.unlock)(image, READ_ONLY);
        }
    }
}

/// Finds a function by its name.
///
/// # Safety
///
/// `F` has to be the type of that function.
unsafe fn function<F>(library: *mut c_void, name: &CStr) -> Option<F> {
    let place = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!place.is_null()).then(|| unsafe { transmute_copy(&place) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;

    type Out = *mut *mut c_void;

    /// A picture as the system hands it over, with a number in the blue of each pixel.
    fn sample(kit: &Kit, width: usize, height: usize) -> *mut c_void {
        /// When a picture is shown. All of it can be nothing.
        type Times = [u64; 9];
        let nothing = std::ptr::null_mut::<c_void>();
        let (mut image, mut format, mut sample) = (nothing, nothing, nothing);
        unsafe {
            let make: unsafe extern "C" fn(Buffer, usize, usize, u32, Buffer, Out) -> i32 =
                function(kit.library, c"CVPixelBufferCreate").unwrap();
            assert_eq!(make(nothing, width, height, BGRA, nothing, &mut image), 0);
            assert_eq!((kit.lock)(image, 0), 0);
            let (bytes, stride) = ((kit.bytes)(image).cast_mut(), (kit.stride)(image));
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                let pixel = [(y * width + x) as u8, 0, 0, 255];
                bytes.add(y * stride + x * 4).cast::<[u8; 4]>().write(pixel);
            }
            (kit.unlock)(image, 0);
            let describe: unsafe extern "C" fn(Buffer, Buffer, Out) -> i32 =
                function(kit.library, c"CMVideoFormatDescriptionCreateForImageBuffer").unwrap();
            assert_eq!(describe(nothing, image, &mut format), 0);
            let wrap: unsafe extern "C" fn(Buffer, Buffer, Buffer, *const Times, Out) -> i32 =
                function(kit.library, c"CMSampleBufferCreateReadyWithImageBuffer").unwrap();
            assert_eq!(wrap(nothing, image, format, &[0; 9], &mut sample), 0);
        }
        sample
    }

    #[test]
    fn a_picture_of_the_system_becomes_one_of_the_mirror() {
        let kit = Kit::get().unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = told.clone();
        let proxy = Proxy::new(move |message| hears.lock().unwrap().push(message));
        let lens = Lens {
            size: (4, 3),
            flipped: true,
            zoom: 1.0,
            ..Lens::default()
        };
        let eye = Eye::new(Task::new(&lens, proxy));
        let sample = sample(kit, 4, 3);
        let nobody = NSObject::new();
        let _: () = unsafe {
            msg_send![
                &eye,
                captureOutput: &*nobody,
                didOutputSampleBuffer: sample.cast_const(),
                fromConnection: &*nobody,
            ]
        };
        let picture = match told.lock().unwrap().as_slice() {
            [Message::Camera(Sight::Picture(film))] => film.take().unwrap(),
            other => panic!("there is no picture: {other:?}"),
        };
        let row = |y: usize| {
            let blues = picture.pixels().row(y).iter().map(|pixel| pixel & 0xFF);
            blues.collect::<Vec<_>>()
        };
        assert_eq!([row(0), row(2)], [[3, 2, 1, 0], [11, 10, 9, 8]]);
    }

    #[test]
    fn the_system_can_be_asked_for_cameras() {
        let kit = Kit::get().unwrap();
        for (name, _) in kit.cameras() {
            assert!(!name.is_empty());
        }
        // Whoever runs this is not asked: a test has no reason to give.
        assert!(kit.permission() != Permission::Unasked);
    }
}
