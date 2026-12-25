//! Reading PNG files row by row. They can have far more pixels than are shown of them.

use crate::{Pixmap, pixel};
use png::{ColorType, Decoder, Limits, Transformations};
use std::io::{BufRead, Seek};

/// The longest side that is not unreasonable, and the most pixels to keep.
const LONGEST: usize = 20_000;
const MOST: usize = 64 << 20;

/// The sums of the pixels that become one.
type Sums = [u32; 4];

/// Reads a picture whose longest side is `longest` pixels or more, but less than twice of
/// it, unless it has fewer itself. Only one row of the file is in memory at a time, however
/// large it is. Returns nothing for the rare files that cannot be read like that.
pub(crate) fn read_png(source: impl BufRead + Seek, longest: usize) -> Option<Pixmap> {
    let mut decoder = Decoder::new_with_limits(source, Limits::default());
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (width, height) = (info.width as usize, info.height as usize);
    // Those that are turned say so there.
    if info.interlaced || info.exif_metadata.is_some() || width.max(height) > LONGEST {
        return None;
    }
    let (kind, _) = reader.output_color_type();
    let block = (width.max(height) / longest.max(1)).max(1);
    let (across, down) = (width.div_ceil(block), height.div_ceil(block));
    if across * down > MOST {
        return None;
    }
    let mut pixels = Vec::with_capacity(across * down);
    let mut sums: Vec<Sums> = vec![[0; 4]; across];
    for y in 0..height {
        let row = reader.next_row().ok()??;
        add(row.data(), kind, block, &mut sums)?;
        let rows = y % block + 1;
        if rows == block || y + 1 == height {
            for (x, sum) in sums.iter_mut().enumerate() {
                let count = (rows * block.min(width - x * block)) as u32;
                let share = |sum: u32| ((sum + count / 2) / count) as u8;
                pixels.push(u32::from_be_bytes(sum.map(share)));
                *sum = [0; 4];
            }
        }
    }
    Some(Pixmap::from_pixels(across, down, pixels))
}

/// Adds every pixel of a row to the sum of its block.
fn add(row: &[u8], kind: ColorType, block: usize, sums: &mut [Sums]) -> Option<()> {
    let color: fn(&[u8]) -> [u8; 4] = match kind {
        ColorType::Rgba => |p| [p[3], p[0], p[1], p[2]],
        ColorType::Rgb => |p| [255, p[0], p[1], p[2]],
        ColorType::GrayscaleAlpha => |p| [p[1], p[0], p[0], p[0]],
        ColorType::Grayscale => |p| [255, p[0], p[0], p[0]],
        // They were turned into colours.
        ColorType::Indexed => return None,
    };
    let samples = kind.samples();
    for (sum, part) in sums.iter_mut().zip(row.chunks(block * samples)) {
        for color in part.chunks_exact(samples).map(color) {
            let [alpha, rest @ ..] = color;
            let mut pixel = [255, rest[0], rest[1], rest[2]];
            if alpha != 255 {
                pixel = pixel::scale(u32::from_be_bytes(pixel), u32::from(alpha)).to_be_bytes();
            }
            for (sum, value) in sum.iter_mut().zip(pixel) {
                *sum += u32::from(value);
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use png::{BitDepth, Encoder};
    use std::io::Cursor;

    fn file(kind: ColorType, depth: BitDepth, width: usize, height: usize, data: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, width as u32, height as u32);
        encoder.set_color(kind);
        encoder.set_depth(depth);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        file
    }

    fn pixels(file: &[u8], longest: usize) -> (usize, usize, Vec<u32>) {
        let picture = read_png(Cursor::new(file), longest).unwrap();
        let size = (picture.width(), picture.height());
        (size.0, size.1, picture.pixels().to_vec())
    }

    #[test]
    fn every_kind_of_file_has_the_same_colours() {
        for (kind, depth, data) in [
            (
                ColorType::Rgba,
                BitDepth::Eight,
                &[9, 9, 9, 255, 0, 0, 0, 128][..],
            ),
            (
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                &[9, 255, 0, 128],
            ),
            (
                ColorType::GrayscaleAlpha,
                BitDepth::Sixteen,
                &[9, 0, 255, 0, 0, 0, 128, 0],
            ),
        ] {
            let file = file(kind, depth, 2, 1, data);
            let expected = (2, 1, vec![0xFF09_0909, 0x8000_0000]);
            assert_eq!(pixels(&file, 100), expected, "{kind:?} {depth:?}");
        }
        for (kind, depth, data) in [
            (
                ColorType::Rgb,
                BitDepth::Eight,
                &[255, 255, 255, 0, 0, 0][..],
            ),
            (ColorType::Grayscale, BitDepth::Eight, &[255, 0]),
            (ColorType::Grayscale, BitDepth::One, &[0b1000_0000]),
        ] {
            let file = file(kind, depth, 2, 1, data);
            let expected = (2, 1, vec![0xFFFF_FFFF, 0xFF00_0000]);
            assert_eq!(pixels(&file, 100), expected, "{kind:?} {depth:?}");
        }
    }

    #[test]
    fn many_pixels_become_one() {
        // Five across make two and a half blocks.
        let row = [0, 100, 50, 50, 7];
        let data = [row, [100, 0, 50, 50, 7], row].concat();
        let file = file(ColorType::Grayscale, BitDepth::Eight, 5, 3, &data);
        let gray = |value: u32| 0xFF00_0000 | (value * 0x01_0101);
        let expected = [50, 50, 7, 50, 50, 7].map(gray).to_vec();
        assert_eq!(pixels(&file, 2), (3, 2, expected));
    }

    #[test]
    fn what_ends_too_early_is_no_picture() {
        let file = file(ColorType::Grayscale, BitDepth::Eight, 90, 90, &[7; 8100]);
        assert!(read_png(Cursor::new(&file), 10).is_some());
        for end in [0, 20, file.len() / 2] {
            assert!(read_png(Cursor::new(&file[..end]), 10).is_none(), "{end}");
        }
    }
}
