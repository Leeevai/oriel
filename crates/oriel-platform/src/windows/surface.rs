//! The pixels of the window, in memory that the system shows them from.

use oriel_draw::{Pixmap, PxRect};
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
    Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
        SelectObject,
    },
    UI::WindowsAndMessaging::{
        ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindow, UpdateLayeredWindowIndirect,
    },
};

/// Describes pixels that are blue, green, red and alpha, a byte each, from the
/// top row down.
pub(crate) fn layout(width: usize, height: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Below zero, the first row is the one at the top.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A copy of the pixels that the system can read.
pub(crate) struct Surface {
    context: HDC,
    bitmap: Option<HBITMAP>,
    /// The first pixel. There is room for as many as `size` says.
    bits: *mut u32,
    size: (usize, usize),
}

impl Surface {
    pub fn new() -> Self {
        Self {
            context: unsafe { CreateCompatibleDC(None) },
            bitmap: None,
            bits: std::ptr::null_mut(),
            size: (0, 0),
        }
    }

    /// Makes room for this many pixels. Says whether there is new room, which has
    /// nothing in it yet.
    fn fit(&mut self, (width, height): (usize, usize)) -> Option<bool> {
        if self.size == (width, height) && self.bitmap.is_some() {
            return Some(false);
        }
        let mut bits = std::ptr::null_mut();
        let layout = layout(width, height);
        let bitmap = unsafe {
            CreateDIBSection(
                Some(self.context),
                &layout,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            )
        }
        .ok()?;
        unsafe { SelectObject(self.context, bitmap.into()) };
        self.release();
        self.bitmap = Some(bitmap);
        self.bits = bits.cast();
        self.size = (width, height);
        Some(true)
    }

    fn release(&mut self) {
        if let Some(bitmap) = self.bitmap.take() {
            unsafe { DeleteObject(bitmap.into()) }.ok().ok();
        }
    }

    /// Copies what changed. Says around which pixels that was, or that all of them
    /// are new.
    fn fill(&mut self, pixels: &Pixmap, changed: &[PxRect]) -> Option<PxRect> {
        let size = (pixels.width(), pixels.height());
        if size.0 == 0 || size.1 == 0 {
            return None;
        }
        let all = pixels.bounds();
        let around = if self.fit(size)? {
            all
        } else {
            changed
                .iter()
                .fold(PxRect::default(), |around, &area| around.union(area))
                .intersect(all)
        };
        let columns = around.x0 as usize..around.x1 as usize;
        for y in around.y0 as usize..around.y1 as usize {
            let row = &pixels.row(y)[columns.clone()];
            // There is a row for every `y`, with room for all columns.
            unsafe {
                let to = self.bits.add(y * size.0 + columns.start);
                to.copy_from_nonoverlapping(row.as_ptr(), row.len());
            }
        }
        Some(around)
    }

    /// Shows pixels in a window and puts it at a place, both at the same moment.
    /// Those in `changed` are different from the last time.
    pub fn show(&mut self, window: HWND, at: POINT, pixels: &Pixmap, changed: &[PxRect]) {
        let Some(around) = self.fill(pixels, changed) else {
            return;
        };
        let size = SIZE {
            cx: self.size.0 as i32,
            cy: self.size.1 as i32,
        };
        let from = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dirty = RECT {
            left: around.x0,
            top: around.y0,
            right: around.x1,
            bottom: around.y1,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: HDC::default(),
            pptDst: &at,
            psize: &size,
            hdcSrc: self.context,
            pptSrc: &from,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: if around == pixels.bounds() {
                std::ptr::null()
            } else {
                &dirty
            },
        };
        unsafe { UpdateLayeredWindowIndirect(window, &info) }
            .ok()
            .ok();
    }

    /// Puts a window somewhere else, with the pixels it has.
    pub fn place(window: HWND, at: POINT) {
        let place = Some(&raw const at);
        unsafe {
            UpdateLayeredWindow(
                window,
                None,
                place,
                None,
                None,
                None,
                COLORREF(0),
                None,
                ULW_ALPHA,
            )
        }
        .ok();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // A bitmap can only be deleted once no context has it.
        unsafe { DeleteDC(self.context) }.ok().ok();
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(surface: &Surface, x: usize, y: usize) -> u32 {
        assert!(x < surface.size.0 && y < surface.size.1);
        unsafe { surface.bits.add(y * surface.size.0 + x).read() }
    }

    #[test]
    fn only_what_changed_is_copied() {
        let mut surface = Surface::new();
        let mut pixels = Pixmap::from_pixels(5, 3, vec![0xFF00_0000; 15]);
        assert_eq!(surface.fill(&pixels, &[]), Some(pixels.bounds()));
        assert_eq!(pixel(&surface, 4, 2), 0xFF00_0000);
        pixels.row_mut(1)[2] = 0xFF11_2233;
        pixels.row_mut(0)[0] = 0xFF44_5566;
        let changed = PxRect::new(2, 1, 3, 2);
        assert_eq!(surface.fill(&pixels, &[changed]), Some(changed));
        assert_eq!(pixel(&surface, 2, 1), 0xFF11_2233);
        assert_eq!(pixel(&surface, 0, 0), 0xFF00_0000, "nobody said so");
    }

    #[test]
    fn another_size_starts_over_and_nothing_cannot_be_shown() {
        let mut surface = Surface::new();
        surface.fill(&Pixmap::new(4, 4), &[]).unwrap();
        let larger = Pixmap::from_pixels(8, 2, vec![7; 16]);
        assert_eq!(surface.fill(&larger, &[]), Some(larger.bounds()));
        assert_eq!(pixel(&surface, 7, 1), 7);
        assert_eq!(surface.fill(&Pixmap::new(0, 0), &[]), None);
    }
}
