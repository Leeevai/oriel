//! Pictures: reading, scaling and the colours in them.

use crate::{Color, Pixmap, Rect, pixel, resample::resample};
use image::{DynamicImage, ImageDecoder as _, ImageReader, Limits};
use std::{
    fmt,
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// A picture that is ready to draw. Copies share its pixels.
#[derive(Clone)]
pub struct Picture(Arc<Inner>);

struct Inner {
    id: u64,
    pixels: Pixmap,
}

impl Picture {
    /// A picture made of `pixels`.
    pub fn new(pixels: Pixmap) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(Arc::new(Inner {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            pixels,
        }))
    }

    /// Reads a BMP, GIF, JPEG, PNG, TIFF or WebP file. A picture that is wider
    /// or higher than `longest` is scaled down to it. Returns nothing when the
    /// data is damaged, unknown or unreasonably large.
    pub fn decode(bytes: &[u8], longest: usize) -> Option<Self> {
        let mut limits = Limits::default();
        limits.max_image_width = Some(20_000);
        limits.max_image_height = Some(20_000);
        limits.max_alloc = Some(256 << 20);
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok()?;
        let mut image = DynamicImage::from_decoder(decoder).ok()?;
        image.apply_orientation(orientation);
        let image = image.into_rgba8();
        let (width, height) = (image.width() as usize, image.height() as usize);
        let pixels = image.pixels().map(|p| {
            let [r, g, b, a] = p.0;
            pixel::scale(u32::from_be_bytes([255, r, g, b]), u32::from(a))
        });
        let picture = Pixmap::from_pixels(width, height, pixels.collect());
        Some(Self::new(shrink(picture, longest)))
    }

    /// A number that no other picture has.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// Its pixels.
    pub fn pixels(&self) -> &Pixmap {
        &self.0.pixels
    }

    /// Whether it has no pixels at all.
    pub fn is_empty(&self) -> bool {
        self.pixels().pixels().is_empty()
    }

    /// The middle of the picture, scaled to fill `width` by `height` pixels.
    pub(crate) fn filling(&self, width: usize, height: usize) -> Pixmap {
        let (w, h) = (self.pixels().width() as f32, self.pixels().height() as f32);
        let ratio = (w / width as f32).min(h / height as f32);
        let area = Rect::new(0.0, 0.0, w, h).centered(width as f32 * ratio, height as f32 * ratio);
        resample(self.pixels(), area, width, height)
    }

    /// A tiny, blurred and more colourful version. Stretched over a large area
    /// it looks like light that falls through the picture.
    pub fn ambient(&self) -> Self {
        let mut small = self.filling(24, 24);
        for y in 0..small.height() {
            for pixel in small.row_mut(y) {
                *pixel = enrich(*pixel);
            }
        }
        for _ in 0..3 {
            small = blur(&small, 3);
        }
        Self::new(small)
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (width, height) = (self.pixels().width(), self.pixels().height());
        write!(f, "Picture {} ({width} by {height})", self.id())
    }
}

fn shrink(picture: Pixmap, longest: usize) -> Pixmap {
    let (width, height) = (picture.width(), picture.height());
    let side = width.max(height);
    if side <= longest {
        return picture;
    }
    let scaled = |length: usize| (length * longest).div_ceil(side).max(1);
    let area = Rect::new(0.0, 0.0, width as f32, height as f32);
    resample(&picture, area, scaled(width), scaled(height))
}

/// Makes a colour more saturated.
fn enrich(pixel: u32) -> u32 {
    let color = pixel::unpack(pixel);
    let [hue, saturation, lightness] = color.to_hsl();
    let richer = Color::from_hsl(hue, saturation * 1.35, lightness.min(0.72));
    pixel::pack(Color {
        a: color.a,
        ..richer
    })
}

/// Averages every pixel with those at most `radius` away. Near the edges, the
/// outermost pixels count more often.
fn blur(source: &Pixmap, radius: usize) -> Pixmap {
    let (width, height) = (source.width(), source.height());
    let around = |i: usize, count: usize| {
        (0..=2 * radius).map(move |step| (i + step).saturating_sub(radius).min(count - 1))
    };
    let average = |pixels: &mut dyn Iterator<Item = u32>| {
        let mut sums = [0_u32; 4];
        for pixel in pixels {
            for (sum, c) in sums.iter_mut().zip(pixel.to_be_bytes()) {
                *sum += u32::from(c);
            }
        }
        let count = 2 * radius as u32 + 1;
        u32::from_be_bytes(sums.map(|sum| ((sum + count / 2) / count) as u8))
    };
    let mut sideways = Pixmap::new(width, height);
    for y in 0..height {
        let row = source.row(y);
        for (x, out) in sideways.row_mut(y).iter_mut().enumerate() {
            *out = average(&mut around(x, width).map(|x| row[x]));
        }
    }
    let mut result = Pixmap::new(width, height);
    for y in 0..height {
        for (x, out) in result.row_mut(y).iter_mut().enumerate() {
            *out = average(&mut around(y, height).map(|y| sideways.row(y)[x]));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize, pixel: u32) -> Picture {
        Picture::new(Pixmap::from_pixels(
            width,
            height,
            vec![pixel; width * height],
        ))
    }

    #[test]
    fn every_picture_has_its_own_id() {
        let picture = plain(1, 1, 0);
        assert_ne!(picture.id(), plain(1, 1, 0).id());
        assert_eq!(picture.id(), picture.clone().id());
    }

    #[test]
    fn reads_what_it_wrote() {
        let pixels = Pixmap::from_pixels(2, 1, vec![0xFF10_2030, 0x8000_0080]);
        let picture = Picture::decode(&pixels.to_png(), 100).unwrap();
        assert_eq!(picture.pixels(), &pixels);
        assert_eq!(
            format!("{picture:?}"),
            format!("Picture {} (2 by 1)", picture.id())
        );
    }

    #[test]
    fn shrinks_large_pictures() {
        let png = Pixmap::from_pixels(40, 10, vec![0xFFAA_BBCC; 400]).to_png();
        let picture = Picture::decode(&png, 20).unwrap();
        assert_eq!(
            (picture.pixels().width(), picture.pixels().height()),
            (20, 5)
        );
        assert!(picture.pixels().pixels().iter().all(|&p| p == 0xFFAA_BBCC));
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        assert!(Picture::decode(b"", 10).is_none());
        assert!(Picture::decode(b"definitely not a picture", 10).is_none());
        let png = Pixmap::new(9, 9).to_png();
        assert!(Picture::decode(&png[..png.len() / 2], 10).is_none());
    }

    #[test]
    fn filling_keeps_the_middle() {
        let row = [[0xFFFF_0000; 10], [0xFF00_FF00; 10], [0xFF00_00FF; 10]].concat();
        let picture = Picture::new(Pixmap::from_pixels(30, 10, row.repeat(10)));
        let square = picture.filling(4, 4);
        assert_eq!((square.width(), square.height()), (4, 4));
        assert!((square.row(1)[1] >> 8 & 0xFF) > 250 && (square.row(2)[2] >> 8 & 0xFF) > 250);
    }

    #[test]
    fn ambient_light_is_tiny_and_smooth() {
        let row = [[0xFFFF_0000; 60], [0xFF00_00FF; 60]].concat();
        let light = Picture::new(Pixmap::from_pixels(120, 120, row.repeat(120))).ambient();
        let row = light.pixels().row(12);
        assert_eq!(row.len(), 24);
        assert!(row.iter().all(|p| p >> 24 == 255));
        let reds: Vec<_> = row.iter().map(|p| p >> 16 & 0xFF).collect();
        assert!(reds.is_sorted_by(|a, b| a >= b), "{reds:?}");
        assert!(
            reds.windows(2).all(|pair| pair[0] - pair[1] < 60),
            "{reds:?}"
        );
    }
}
