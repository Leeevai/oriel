//! The buffer everything is drawn into.

use image::ImageEncoder as _;

use crate::PxRect;

/// Premultiplied `0xAARRGGBB` pixels, row by row from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pixmap {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl Pixmap {
    /// A transparent buffer.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height],
        }
    }

    /// A buffer around existing pixels.
    ///
    /// # Panics
    ///
    /// If there are not exactly `width * height` pixels.
    pub fn from_pixels(width: usize, height: usize, pixels: Vec<u32>) -> Self {
        assert_eq!(pixels.len(), width * height, "a {width} by {height} buffer");
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Number of columns.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The whole buffer as a rectangle.
    pub fn bounds(&self) -> PxRect {
        PxRect::new(0, 0, self.width as i32, self.height as i32)
    }

    /// All pixels.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// The pixels of row `y`.
    pub fn row(&self, y: usize) -> &[u32] {
        &self.pixels[y * self.width..][..self.width]
    }

    /// The pixels of row `y`, to change them.
    pub fn row_mut(&mut self, y: usize) -> &mut [u32] {
        &mut self.pixels[y * self.width..][..self.width]
    }

    /// Makes the pixels in `area` transparent.
    pub fn clear(&mut self, area: PxRect) {
        let area = area.intersect(self.bounds());
        for y in area.y0..area.y1 {
            self.row_mut(y as usize)[area.x0 as usize..area.x1 as usize].fill(0);
        }
    }

    /// Changes the size and makes everything transparent.
    pub fn reset(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        let (length, room) = (width * height, self.pixels.capacity());
        if (length..=length * 2).contains(&room) {
            self.pixels.clear();
            self.pixels.resize(length, 0);
        } else {
            // The room of a much larger one goes back, before there is another.
            self.pixels = Vec::new();
            self.pixels = vec![0; length];
        }
    }

    /// Encodes the buffer as a PNG image.
    pub fn to_png(&self) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(self.pixels.len() * 4);
        for &pixel in &self.pixels {
            let color = crate::pixel::unpack(pixel);
            rgba.extend([color.r, color.g, color.b, color.a]);
        }
        let mut png = Vec::new();
        let (width, height) = (self.width as u32, self.height as u32);
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .expect("a vector accepts every write");
        png
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_transparent() {
        let map = Pixmap::new(3, 2);
        assert_eq!((map.width(), map.height()), (3, 2));
        assert_eq!(map.pixels(), [0; 6]);
    }

    #[test]
    fn clears_only_the_area() {
        let mut map = Pixmap::from_pixels(3, 2, vec![7; 6]);
        map.clear(PxRect::new(1, 1, 99, 99));
        assert_eq!(map.row(0), [7, 7, 7]);
        assert_eq!(map.row(1), [7, 0, 0]);
    }

    #[test]
    fn reset_changes_the_size() {
        let mut map = Pixmap::from_pixels(1, 1, vec![9]);
        map.reset(2, 2);
        assert_eq!(map, Pixmap::new(2, 2));
    }

    #[test]
    fn a_small_one_does_not_keep_the_room_of_a_large_one() {
        let mut map = Pixmap::from_pixels(100, 10, vec![9; 1000]);
        map.reset(90, 10);
        assert_eq!(map, Pixmap::new(90, 10));
        assert!(map.pixels.capacity() >= 1000, "about the same stays");
        map.reset(10, 10);
        assert_eq!(map, Pixmap::new(10, 10));
        assert!(map.pixels.capacity() < 200);
    }

    #[test]
    #[should_panic(expected = "a 2 by 2 buffer")]
    fn refuses_the_wrong_number_of_pixels() {
        Pixmap::from_pixels(2, 2, vec![0; 3]);
    }

    #[test]
    fn png_has_straight_alpha() {
        let map = Pixmap::from_pixels(2, 1, vec![0xFF01_0203, 0x8080_0000]);
        let decoded = image::load_from_memory(&map.to_png()).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 1));
        assert_eq!(decoded.into_raw(), [1, 2, 3, 255, 255, 0, 0, 128]);
    }
}
