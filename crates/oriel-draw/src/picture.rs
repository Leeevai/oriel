//! Pictures: reading, scaling and the colours in them.

use crate::{Color, Pixmap, Rect, pixel, resample::resample, rows::read_png};
use image::{DynamicImage, ImageDecoder as _, ImageReader, Limits};
use std::{
    fmt, fs,
    io::{BufReader, Cursor},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// The most memory that a picture may take while it is read, in bytes. It is enough for a
/// photo with 89 megapixels.
const MOST: u64 = 256 << 20;

/// A picture that is ready to draw. Copies share its pixels.
#[derive(Clone)]
pub struct Picture(Arc<Inner>);

struct Inner {
    id: u64,
    pixels: Pixmap,
}

impl PartialEq for Picture {
    /// Whether both share their pixels. They are not looked at.
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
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

    /// A picture whose colours are worked out one by one. `color` gets the
    /// place of the pixel's middle, from 0 to 1 across and down.
    pub fn from_fn(width: usize, height: usize, color: impl Fn(f32, f32) -> Color) -> Self {
        let place = |at: usize, length: usize| (at as f32 + 0.5) / length as f32;
        let pixels = (0..width * height).map(|i| {
            let (x, y) = (place(i % width, width), place(i / width, height));
            pixel::pack(color(x, y))
        });
        Self::new(Pixmap::from_pixels(width, height, pixels.collect()))
    }

    /// The colour at a place, from 0 to 1 across and down.
    pub fn color_at(&self, across: f32, down: f32) -> Color {
        let pixels = self.pixels();
        let place = |share: f32, length: usize| {
            ((share * length as f32) as usize).min(length.saturating_sub(1))
        };
        let row = pixels.row(place(down, pixels.height()));
        pixel::unpack(row[place(across, pixels.width())])
    }

    /// Reads a BMP, GIF, JPEG, PNG, TIFF or WebP file. A picture that is wider
    /// or higher than `longest` is scaled down to it. Returns nothing when the
    /// data is damaged, unknown or unreasonably large.
    pub fn decode(bytes: &[u8], longest: usize) -> Option<Self> {
        if let Some(pixels) = read_png(Cursor::new(bytes), longest) {
            return Some(Self::new(shrink(pixels, longest)));
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(20_000);
        limits.max_image_height = Some(20_000);
        limits.max_alloc = Some(MOST);
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        if decoder.total_bytes() > MOST {
            // The limits are only for what it needs besides the picture.
            return None;
        }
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

    /// Reads a file in the same way. If it is a PNG file, not even the file itself has to
    /// fit into memory.
    pub fn open(path: &Path, longest: usize) -> Option<Self> {
        let file = BufReader::new(fs::File::open(path).ok()?);
        match read_png(file, longest) {
            Some(pixels) => Some(Self::new(shrink(pixels, longest))),
            None => Self::decode(&fs::read(path).ok()?, longest),
        }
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

    /// Whether there is something in all four corners. Icons, and pages with a shadow,
    /// have nothing there.
    pub fn has_corners(&self) -> bool {
        let (pixels, width) = (self.pixels().pixels(), self.pixels().width());
        let ends = [width, pixels.len()].map(|end| end.checked_sub(1));
        let corners = [Some(0), ends[0], pixels.len().checked_sub(width), ends[1]];
        corners.into_iter().all(|at| {
            let pixel = at.and_then(|at| pixels.get(at));
            pixel.is_some_and(|pixel| pixel >> 24 > 0xF0)
        })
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

    /// The colours that stand out, the strongest first, and at most as many as
    /// asked for. They differ clearly in hue. A picture without real colours,
    /// such as a black and white photo, has none.
    pub fn accents(&self, most: usize) -> Vec<Color> {
        const HUES: usize = 24;
        let small = self.filling(48, 48);
        let mut sums = [[0.0_f32; 4]; HUES];
        for &pixel in small.pixels() {
            let color = pixel::unpack(pixel);
            let [r, g, b] = [color.r, color.g, color.b].map(f32::from);
            let spread = (r.max(g).max(b) - r.min(g).min(b)) / 255.0;
            // Vivid pixels count far more than pale and dark ones.
            let weight = spread * spread * f32::from(color.a) / 255.0;
            let hue = (color.to_hsl()[0] / 360.0 * HUES as f32) as usize % HUES;
            for (sum, value) in sums[hue].iter_mut().zip([r, g, b, 1.0]) {
                *sum += value * weight;
            }
        }
        // A colour is often spread over two or three neighbouring hues.
        let around = |i: usize| {
            let parts = [sums[(i + HUES - 1) % HUES], sums[i], sums[(i + 1) % HUES]];
            [0, 1, 2, 3].map(|c| parts[0][c] + parts[1][c] + parts[2][c])
        };
        // How strong each one is, with the hues that are taken left out.
        let mut free: [_; HUES] = std::array::from_fn(around);
        let mut least = 0.004 * small.pixels().len() as f32;
        let mut accents = Vec::new();
        while accents.len() < most {
            let strongest = (0..HUES).max_by(|&a, &b| free[a][3].total_cmp(&free[b][3]));
            let Some((at, total)) = strongest.map(|at| (at, free[at][3])) else {
                break;
            };
            if total < least {
                break;
            }
            let [r, g, b, _] = free[at].map(|sum| (sum / total).round() as u8);
            accents.push(Color::rgb(r, g, b));
            // The others have to matter beside the first, and look different.
            least = least.max(total * 0.08);
            for step in 0..5 {
                free[(at + HUES - 2 + step) % HUES] = [0.0; 4];
            }
        }
        accents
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
    fn icons_have_nothing_in_the_corners() {
        assert!(plain(3, 2, 0xFF10_2030).has_corners());
        for corner in [(0, 0), (2, 0), (0, 1), (2, 1)] {
            let mut pixels = Pixmap::from_pixels(3, 2, vec![0xFF10_2030; 6]);
            pixels.row_mut(corner.1)[corner.0] = 0;
            assert!(!Picture::new(pixels).has_corners(), "{corner:?}");
        }
        assert!(!plain(0, 0, 0).has_corners());
    }

    #[test]
    fn a_small_file_can_be_too_large_a_picture() {
        // All black, which takes two bytes at any size.
        let black = |width: u32, height: u32| {
            let start = 14 + 40 + 1024;
            // One plane with 8 bits for each pixel, and a palette.
            let depth = 1 | 8 << 16;
            let words = [
                start + 2,
                0,
                start,
                40,
                width,
                height,
                depth,
                1,
                2,
                0,
                0,
                256,
            ];
            let mut file = b"BM".to_vec();
            file.extend(words.into_iter().flat_map(u32::to_le_bytes));
            file.resize(start as usize, 0);
            file.extend([0, 1]);
            file
        };
        let small = Picture::decode(&black(64, 48), 100).unwrap();
        assert_eq!((small.pixels().width(), small.pixels().height()), (64, 48));
        assert!(Picture::decode(&black(16_000, 12_000), 100).is_none());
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
    fn files_are_read_like_their_bytes() {
        let path = std::env::temp_dir().join(format!("oriel-open-{}.png", std::process::id()));
        let png = Pixmap::from_pixels(30, 9, vec![0xFFAA_BBCC; 270]).to_png();
        fs::write(&path, &png).unwrap();
        let opened = Picture::open(&path, 20).unwrap();
        assert_eq!(opened.pixels(), Picture::decode(&png, 20).unwrap().pixels());
        assert_eq!((opened.pixels().width(), opened.pixels().height()), (20, 6));
        fs::remove_file(&path).unwrap();
        assert!(Picture::open(&path, 20).is_none());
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

    #[test]
    fn pictures_can_be_worked_out_and_looked_up() {
        let color =
            |across: f32, down: f32| Color::rgb((across * 255.0) as u8, (down * 255.0) as u8, 0);
        let picture = Picture::from_fn(4, 2, color);
        assert_eq!(
            (picture.pixels().width(), picture.pixels().height()),
            (4, 2)
        );
        assert_eq!(picture.color_at(0.99, 0.0), color(0.875, 0.25));
        assert_eq!(picture.color_at(0.0, 1.0), color(0.125, 0.75));
    }

    #[test]
    fn finds_the_colour_that_stands_out() {
        // Mostly grey, with a little vivid orange.
        let mut pixels = vec![0xFF60_6060; 100 * 100];
        pixels[..1200].fill(0xFFFF_7A00);
        let colors = Picture::new(Pixmap::from_pixels(100, 100, pixels)).accents(3);
        let [hue, saturation, _] = colors[0].to_hsl();
        assert!(
            (20.0..40.0).contains(&hue) && saturation > 0.8,
            "{colors:?}"
        );
        assert_eq!(colors.len(), 1, "the grey is no colour: {colors:?}");
    }

    #[test]
    fn several_colours_come_with_the_strongest_first() {
        let mut pixels = vec![0xFF10_20E0; 100 * 100];
        pixels[..3000].fill(0xFFE0_2010);
        pixels[3000..3040].fill(0xFF20_E010);
        let picture = Picture::new(Pixmap::from_pixels(100, 100, pixels));
        let hues: Vec<f32> = picture.accents(3).iter().map(|c| c.to_hsl()[0]).collect();
        assert_eq!(hues.len(), 2, "a trace of green does not count: {hues:?}");
        assert!((220.0..250.0).contains(&hues[0]), "{hues:?}");
        assert!(!(20.0..340.0).contains(&hues[1]), "{hues:?}");
        assert_eq!(picture.accents(1).len(), 1);
    }

    #[test]
    fn a_grey_picture_has_no_accent() {
        assert!(plain(10, 10, 0xFF80_8080).accents(2).is_empty());
        assert!(plain(10, 10, 0).accents(2).is_empty());
    }
}
