//! Memory that the window system shows without copying it.

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_io_surface::{
    IOSurfaceLockOptions, IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace,
    kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use oriel_draw::{Pixmap, PxRect};

/// One is shown, one may still be on its way there, and one is free.
const MOST: usize = 3;
/// Blue, green, red and alpha, one byte each.
const BGRA: i32 = i32::from_be_bytes(*b"BGRA");

struct Buffer {
    surface: CFRetained<IOSurfaceRef>,
    /// Around everything that changed since it was filled.
    stale: PxRect,
}

/// Buffers of one size that take turns on the screen.
#[derive(Default)]
pub(crate) struct Buffers {
    size: (usize, usize),
    /// The one that was shown last is at the end.
    turns: Vec<Buffer>,
}

impl Buffers {
    /// Brings a buffer that nobody looks at up to date with `pixels`, of which
    /// the areas in `changed` are different from the last time.
    pub fn fill(&mut self, pixels: &Pixmap, changed: &[PxRect]) -> Option<&IOSurfaceRef> {
        let size = (pixels.width(), pixels.height());
        if size != self.size {
            self.turns.clear();
            self.size = size;
        }
        for buffer in &mut self.turns {
            buffer.stale = changed
                .iter()
                .fold(buffer.stale, |all, &area| all.union(area));
        }
        let free = self
            .turns
            .iter()
            .position(|buffer| !buffer.surface.is_in_use());
        let mut buffer = match free {
            Some(at) => self.turns.remove(at),
            None if self.turns.len() < MOST => Buffer {
                surface: surface(size)?,
                stale: pixels.bounds(),
            },
            // Better a little too early than not at all.
            None => self.turns.remove(0),
        };
        copy(pixels, buffer.stale, &buffer.surface);
        buffer.stale = PxRect::default();
        self.turns.push(buffer);
        self.turns.last().map(|buffer| &*buffer.surface)
    }
}

fn surface((width, height): (usize, usize)) -> Option<CFRetained<IOSurfaceRef>> {
    if width == 0 || height == 0 {
        return None;
    }
    let keys: [&CFString; 4] = unsafe {
        [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ]
    };
    let number = |number: usize| CFNumber::new_i32(i32::try_from(number).unwrap_or(i32::MAX));
    let values = [
        number(width),
        number(height),
        number(4),
        CFNumber::new_i32(BGRA),
    ];
    let values = values.each_ref().map(|value| &**value);
    let properties = CFDictionary::from_slices(&keys, &values);
    let surface = unsafe { IOSurfaceRef::new(properties.as_opaque()) }?;
    let space: &CFType = unsafe { kCGColorSpaceSRGB }.as_ref();
    unsafe { surface.set_value(kIOSurfaceColorSpace, space) };
    Some(surface)
}

/// Copies the pixels of an area to the same place in a surface of the same size.
fn copy(pixels: &Pixmap, area: PxRect, surface: &IOSurfaceRef) {
    let area = area.intersect(pixels.bounds());
    if area.is_empty()
        || unsafe { surface.lock(IOSurfaceLockOptions(0), std::ptr::null_mut()) } != 0
    {
        return;
    }
    let base = surface.base_address().cast::<u8>().as_ptr();
    let stride = surface.bytes_per_row();
    let columns = area.x0 as usize..area.x1 as usize;
    for y in area.y0 as usize..area.y1 as usize {
        let row = &pixels.row(y)[columns.clone()];
        // The surface has a row for every `y`, with room for all columns.
        unsafe {
            let to = base.add(y * stride + columns.start * 4).cast::<u32>();
            to.copy_from_nonoverlapping(row.as_ptr(), row.len());
        }
    }
    unsafe { surface.unlock(IOSurfaceLockOptions(0), std::ptr::null_mut()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::Type as _;

    fn pixel(surface: &IOSurfaceRef, x: usize, y: usize) -> u32 {
        let at = y * surface.bytes_per_row() + x * 4;
        unsafe {
            surface
                .base_address()
                .cast::<u8>()
                .add(at)
                .cast::<u32>()
                .read()
        }
    }

    #[test]
    fn every_buffer_catches_up_with_what_it_missed() {
        let mut buffers = Buffers::default();
        let mut pixels = Pixmap::from_pixels(5, 3, vec![0xFF00_0000; 15]);
        let first = buffers.fill(&pixels, &[]).unwrap().retain();
        assert_eq!((first.width(), first.height()), (5, 3));
        assert_eq!(pixel(&first, 4, 2), 0xFF00_0000);

        // While somebody looks at the first, others are used.
        first.increment_use_count();
        pixels.row_mut(1)[2] = 0xFF11_2233;
        let changed = PxRect::new(2, 1, 3, 2);
        let second = buffers.fill(&pixels, &[changed]).unwrap().retain();
        assert_ne!(first.id(), second.id());
        assert_eq!(pixel(&second, 2, 1), 0xFF11_2233);
        assert_eq!(pixel(&first, 2, 1), 0xFF00_0000, "it is left alone");

        first.decrement_use_count();
        pixels.row_mut(0)[0] = 0xFF44_5566;
        let third = buffers.fill(&pixels, &[PxRect::new(0, 0, 1, 1)]).unwrap();
        assert_eq!(third.id(), first.id(), "it is free again");
        assert_eq!(pixel(third, 0, 0), 0xFF44_5566);
        assert_eq!(pixel(third, 2, 1), 0xFF11_2233, "it missed this before");
    }

    #[test]
    fn a_new_size_starts_over_and_nothing_has_no_buffer() {
        let mut buffers = Buffers::default();
        buffers.fill(&Pixmap::new(4, 4), &[]).unwrap();
        let larger = buffers.fill(&Pixmap::new(8, 2), &[]).unwrap();
        assert_eq!((larger.width(), larger.height()), (8, 2));
        assert!(buffers.fill(&Pixmap::new(0, 0), &[]).is_none());
    }
}
