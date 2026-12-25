//! Pixels as an image that the layer system can show.

use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use oriel_draw::Pixmap;

/// Copies the pixels into an image.
pub(crate) fn image(pixels: &Pixmap) -> Option<CFRetained<CGImage>> {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 {
        return None;
    }
    let words = pixels.pixels();
    // Every pixel is four bytes: blue, green, red, alpha, in memory order.
    let bytes = unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), words.len() * 4) };
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = CGBitmapInfo(
        CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0,
    );
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(&space),
            info,
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_has_the_size_of_the_pixels() {
        let made = image(&Pixmap::new(7, 3)).unwrap();
        assert_eq!(CGImage::width(Some(&made)), 7);
        assert_eq!(CGImage::height(Some(&made)), 3);
        assert!(image(&Pixmap::new(0, 0)).is_none());
    }
}
