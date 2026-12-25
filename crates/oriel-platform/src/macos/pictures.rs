//! Pictures of files, from where the Finder gets them.

use crate::{Message, Proxy};
use block2::RcBlock;
use objc2::AnyThread;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};
use oriel_draw::{Picture, Pixmap};

/// Asks for a picture of a file that is at most `side` pixels wide and high. It
/// comes as [`Message::FilePicture`], from another thread.
pub(crate) fn ask(path: &str, side: usize, proxy: Proxy) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    let request = unsafe {
        QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
            QLThumbnailGenerationRequest::alloc(),
            &url,
            CGSize::new(side as f64, side as f64),
            1.0,
            QLThumbnailGenerationRequestRepresentationTypes::All,
        )
    };
    // Documents are pages with an edge and a shadow then. Without that, they are white
    // squares, which nobody sees in front of something light.
    unsafe { request.setIconMode(true) };
    let path = path.to_owned();
    let done = RcBlock::new(
        move |made: *mut QLThumbnailRepresentation, _error: *mut NSError| {
            let picture = unsafe { made.as_ref() }.and_then(|made| {
                let image = unsafe { made.CGImage() };
                read(&image, side)
            });
            proxy.send(Message::FilePicture {
                path: path.clone(),
                picture,
            });
        },
    );
    unsafe {
        QLThumbnailGenerator::sharedGenerator()
            .generateBestRepresentationForRequest_completionHandler(&request, &done);
    }
}

/// Copies the pixels out of an image, and makes it smaller if it has to be. Icons
/// only come in a few sizes.
fn read(image: &CGImage, side: usize) -> Option<Picture> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if width == 0 || height == 0 {
        return None;
    }
    let longest = width.max(height).max(side);
    let fit = |length: usize| (length * side).div_ceil(longest);
    let (width, height) = (fit(width), fit(height));
    let mut pixels = vec![0_u32; width * height];
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // Every pixel is four bytes: blue, green, red, alpha, in memory order.
    let info = CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0;
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            info,
        )
    }?;
    let area = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(width as f64, height as f64),
    );
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&context), area, Some(image));
    // It writes into the pixels until it is gone.
    drop(context);
    Some(Picture::new(Pixmap::from_pixels(width, height, pixels)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, time::Duration};

    /// What the system makes of a file with these contents.
    fn picture_of(name: &str, contents: &[u8], side: usize) -> Option<Picture> {
        let folder = format!("oriel-pictures-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        fs::write(&path, contents).unwrap();
        let (send, receive) = mpsc::channel();
        let proxy = Proxy::new(move |message| drop(send.send(message)));
        ask(path.to_str().unwrap(), side, proxy);
        let message = receive.recv_timeout(Duration::from_secs(20));
        fs::remove_dir_all(&folder).ok();
        let Ok(Message::FilePicture { picture, .. }) = message else {
            panic!("{message:?}");
        };
        if let Some(picture) = &picture {
            let pixels = picture.pixels();
            assert!(pixels.width() <= side && pixels.height() <= side);
        }
        // A runner without a login session may have no thumbnails at all.
        picture
    }

    fn middle(picture: &Picture) -> u32 {
        let pixels = picture.pixels();
        pixels.row(pixels.height() / 2)[pixels.width() / 2]
    }

    #[test]
    fn a_picture_file_looks_like_itself() {
        let red = Pixmap::from_pixels(40, 20, vec![0xFFFF_0000; 800]);
        if let Some(picture) = picture_of("red.png", &red.to_png(), 10) {
            let middle = middle(&picture);
            assert!(middle >> 16 & 0xFF > 150, "{middle:08x}");
        }
    }

    #[test]
    fn a_document_has_an_edge() {
        if let Some(picture) = picture_of("note.txt", b"a few words", 46) {
            assert_eq!(middle(&picture) >> 24, 0xFF);
            let corner = picture.pixels().row(0)[0];
            assert_eq!(corner >> 24, 0, "there is nothing around the page");
        }
    }
}
