//! Pictures of files and applications, from where the Explorer gets them.

use super::{com::Com, surface};
use crate::{Message, Proxy};
use oriel_draw::{Picture, Pixmap, pixel};
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{BITMAP, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC},
        System::Com::COINIT_APARTMENTTHREADED,
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
            SIIGBF_THUMBNAILONLY,
        },
    },
    core::{HSTRING, Owned},
};

/// Looks for pictures on a thread of its own, one after the other. Some take a
/// while, such as those of films.
pub(crate) struct Pictures {
    proxy: Proxy,
    /// What the thread has yet to look for, once there was anything.
    wanted: Option<Sender<(String, usize)>>,
}

impl Pictures {
    pub fn new(proxy: Proxy) -> Self {
        Self {
            proxy,
            wanted: None,
        }
    }

    /// Asks for a picture of a file that is at most `side` pixels wide and high. It
    /// comes as [`Message::FilePicture`].
    pub fn ask(&mut self, path: &str, side: usize) {
        let proxy = self.proxy.clone();
        let wanted = self.wanted.get_or_insert_with(|| {
            let (send, wanted) = channel();
            let thread = thread::Builder::new().name("pictures".into());
            thread.spawn(move || work(&wanted, &proxy)).ok();
            send
        });
        wanted.send((path.to_owned(), side)).ok();
    }
}

fn work(wanted: &Receiver<(String, usize)>, proxy: &Proxy) {
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    while let Ok((path, side)) = wanted.recv() {
        let picture = find(&path, side);
        proxy.send(Message::FilePicture { path, picture });
    }
}

/// What is in a file, or else its icon. The Explorer can be set up to only show
/// icons, since it has to be fast with many files, but here there are only a few.
fn find(path: &str, side: usize) -> Option<Picture> {
    let size = SIZE {
        cx: side as i32,
        cy: side as i32,
    };
    let bitmap = unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let inside = item.GetImage(size, SIIGBF_THUMBNAILONLY);
        Owned::new(
            inside
                .or_else(|_| item.GetImage(size, SIIGBF_RESIZETOFIT))
                .ok()?,
        )
    };
    read(*bitmap)
}

/// Copies the pixels out of a picture of the system.
fn read(bitmap: HBITMAP) -> Option<Picture> {
    let mut about = BITMAP::default();
    let room = size_of::<BITMAP>() as i32;
    let known = unsafe { GetObjectW(bitmap.into(), room, Some((&raw mut about).cast())) };
    let (width, height) = (about.bmWidth as usize, about.bmHeight as usize);
    if known != room || width == 0 || height == 0 {
        return None;
    }
    let mut pixels = vec![0_u32; width * height];
    let mut layout = surface::layout(width, height);
    let rows = unsafe {
        let screen = GetDC(None);
        let to = Some(pixels.as_mut_ptr().cast());
        let rows = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            to,
            &mut layout,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        rows
    };
    if rows as usize != height {
        return None;
    }
    mend(&mut pixels);
    Some(Picture::new(Pixmap::from_pixels(width, height, pixels)))
}

/// Makes pixels the kind that Oriel draws, where colours are never brighter than the
/// pixel is opaque. Not everything that makes pictures for the system does that.
fn mend(pixels: &mut [u32]) {
    let too_bright = |pixel: &u32| {
        let [alpha, red, green, blue] = pixel.to_be_bytes();
        red.max(green).max(blue) > alpha
    };
    if !pixels.iter().any(too_bright) {
        return;
    }
    // Some have no transparency at all, and leave that part empty.
    let opaque = pixels.iter().all(|pixel| pixel >> 24 == 0);
    for pixel in pixels {
        let alpha = if opaque { 255 } else { *pixel >> 24 };
        *pixel = pixel::scale(*pixel | 0xFF00_0000, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_looks_like_what_is_in_the_file() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        // The upper half is red, the lower half is blue.
        let mut pixels = vec![0xFFFF_0000; 64 * 32];
        pixels.extend([0xFF00_00FF; 64 * 32]);
        let name = format!("oriel-picture-{}.png", std::process::id());
        let path = std::env::temp_dir().join(name);
        let file = Pixmap::from_pixels(64, 64, pixels).to_png();
        std::fs::write(&path, file).unwrap();
        let picture = find(path.to_str().unwrap(), 48);
        std::fs::remove_file(&path).unwrap();
        let picture = picture.unwrap();
        let pixels = picture.pixels();
        assert!(pixels.width() <= 48 && pixels.height() <= 48);
        let middle = pixels.width() / 2;
        assert_eq!(pixels.row(4)[middle], 0xFFFF_0000);
        assert_eq!(pixels.row(pixels.height() - 5)[middle], 0xFF00_00FF);
    }

    #[test]
    fn everything_that_exists_has_an_icon() {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        let icon = find(&std::env::var("SystemRoot").unwrap(), 32).unwrap();
        assert!(icon.pixels().pixels().iter().any(|pixel| *pixel != 0));
        assert!(find(r"C:\Nowhere\nothing.txt", 32).is_none());
    }

    #[test]
    fn colors_are_never_brighter_than_a_pixel_is_opaque() {
        // This is as it should be.
        let mut good = [0x8080_0000, 0xFFFF_FFFF, 0];
        mend(&mut good);
        assert_eq!(good, [0x8080_0000, 0xFFFF_FFFF, 0]);
        // Here, the background is not mixed in yet.
        let mut apart = [0x80FF_0000, 0xFFFF_FFFF, 0x00FF_FFFF];
        mend(&mut apart);
        assert_eq!(apart, [0x8080_0000, 0xFFFF_FFFF, 0]);
        // And here, nobody said anything about it.
        let mut without = [0x00FF_0000, 0x0012_3456, 0];
        mend(&mut without);
        assert_eq!(without, [0xFFFF_0000, 0xFF12_3456, 0xFF00_0000]);
    }
}
