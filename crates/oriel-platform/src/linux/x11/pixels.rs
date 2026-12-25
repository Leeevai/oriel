//! The way of pixels to the X server.

use super::{super::memory::Memory, link::Link};
use oriel_draw::{Pixmap, PxRect};
use x11rb::{
    connection::RequestConnection,
    protocol::{
        shm::{self, ConnectionExt as _},
        xproto::{ConnectionExt as _, Gcontext, ImageFormat, Rectangle, Window},
    },
    wrapper::ConnectionExt as _,
};

/// Bits in a pixel.
const DEPTH: u8 = 32;

/// The last frame, where the server can read it.
pub(crate) struct Pixels {
    /// Columns and rows.
    size: (usize, usize),
    held: Held,
    /// Whether the server can read memory of this program.
    shares: bool,
    /// How many frames the server was told of, and how many it has read.
    sent: u64,
    read: u64,
}

enum Held {
    /// The server reads it by itself.
    Shared(shm::Seg, Memory),
    /// It has to be sent to the server.
    Own(Vec<u32>),
}

impl Pixels {
    pub fn new(link: &Link) -> Self {
        let version = link.conn.shm_query_version().ok();
        let version = version.and_then(|cookie| cookie.reply().ok());
        let version = version.map(|reply| (reply.major_version, reply.minor_version));
        Self {
            size: (0, 0),
            held: Held::Own(Vec::new()),
            // Since then, memory is handed over and not looked up by a number.
            shares: version.is_some_and(|version| version >= (1, 2)),
            sent: 0,
            read: 0,
        }
    }

    /// Takes over the pixels that changed. The answer is what has to be shown. It is
    /// one area with everything in it, since some compositors leave holes between
    /// several.
    pub fn fill(&mut self, link: &Link, pixels: &Pixmap, changed: &[PxRect]) -> PxRect {
        // The server may still be reading the frame before.
        if self.read < self.sent {
            link.conn.sync().ok();
            self.read = self.sent;
        }
        let size = (pixels.width(), pixels.height());
        let makes_room = self.make_room(link, size.0 * size.1);
        let area = if makes_room || size != self.size {
            pixels.bounds()
        } else {
            let all = changed.iter().copied().reduce(PxRect::union);
            all.unwrap_or_default().intersect(pixels.bounds())
        };
        self.size = size;
        let memory = match &mut self.held {
            Held::Own(memory) => memory.as_mut_slice(),
            Held::Shared(_, memory) => memory.pixels(),
        };
        if !area.is_empty() {
            let columns = area.x0 as usize..area.x1 as usize;
            for y in area.y0 as usize..area.y1 as usize {
                let row = &mut memory[y * size.0..][..size.0];
                row[columns.clone()].copy_from_slice(&pixels.row(y)[columns.clone()]);
            }
        }
        area
    }

    /// Makes sure that this many pixels fit. Says whether what was there is gone.
    fn make_room(&mut self, link: &Link, length: usize) -> bool {
        if !self.shares {
            if let Held::Own(memory) = &mut self.held
                && memory.len() != length
            {
                *memory = vec![0; length];
                return true;
            }
            return false;
        }
        let room = match &self.held {
            Held::Shared(_, memory) => memory.room,
            Held::Own(_) => 0,
        };
        // A closed panel does not keep the memory of an open one.
        if length <= room && room <= length.max(4096) * 8 {
            return false;
        }
        let shared = share(link, length.next_power_of_two().max(4096));
        self.release(link);
        // Or the server is on another computer, or in a box of its own.
        self.shares = shared.is_some();
        self.held = shared.unwrap_or_else(|| Held::Own(vec![0; length]));
        true
    }

    fn release(&mut self, link: &Link) {
        if let Held::Shared(segment, _) = &self.held {
            link.conn.shm_detach(*segment).ok();
        }
        self.held = Held::Own(Vec::new());
    }

    /// Tells the server to show an area in a window.
    pub fn show(&mut self, link: &Link, window: Window, context: Gcontext, area: PxRect) {
        let (columns, rows) = self.size;
        let area = area.intersect(PxRect::new(0, 0, columns as i32, rows as i32));
        if area.is_empty() {
            return;
        }
        match &self.held {
            Held::Shared(segment, _) => {
                let (x, y) = (area.x0 as u16, area.y0 as u16);
                link.conn
                    .shm_put_image(
                        window,
                        context,
                        columns as u16,
                        rows as u16,
                        x,
                        y,
                        area.width() as u16,
                        area.height() as u16,
                        x as i16,
                        y as i16,
                        DEPTH,
                        ImageFormat::Z_PIXMAP.into(),
                        true,
                        *segment,
                        0,
                    )
                    .ok();
                self.sent += 1;
            }
            Held::Own(memory) => send(link, window, context, memory, columns, area),
        }
    }

    /// The server has read a frame.
    pub fn done(&mut self) {
        self.read = (self.read + 1).min(self.sent);
    }
}

/// Sends an area through the connection, in as many parts as it takes.
fn send(
    link: &Link,
    window: Window,
    context: Gcontext,
    memory: &[u32],
    columns: usize,
    area: PxRect,
) {
    let most = link.conn.maximum_request_bytes().saturating_sub(64);
    let rows = (most / (area.width() * 4)).max(1);
    let mut top = area.y0 as usize;
    while top < area.y1 as usize {
        let end = (top + rows).min(area.y1 as usize);
        let mut bytes = Vec::with_capacity((end - top) * area.width() * 4);
        for y in top..end {
            let row = &memory[y * columns..][area.x0 as usize..area.x1 as usize];
            bytes.extend(row.iter().flat_map(|pixel| pixel.to_ne_bytes()));
        }
        let (width, height) = (area.width() as u16, (end - top) as u16);
        let (x, y) = (area.x0 as i16, top as i16);
        let format = ImageFormat::Z_PIXMAP;
        link.conn
            .put_image(
                format, window, context, width, height, x, y, 0, DEPTH, &bytes,
            )
            .ok();
        top = end;
    }
}

/// Memory for some pixels that the server can read by itself.
fn share(link: &Link, room: usize) -> Option<Held> {
    let (memory, file) = Memory::new(room)?;
    let segment = link.id();
    let attached = link.conn.shm_attach_fd(segment, file, true);
    attached.ok()?.check().ok()?;
    Some(Held::Shared(segment, memory))
}

/// The parts of a picture that are more solid than not, as rectangles. It is
/// what remains of a window where nothing can be seen through.
pub(crate) fn solid(pixels: &Pixmap) -> Vec<Rectangle> {
    let mut areas: Vec<Rectangle> = Vec::new();
    let mut above = 0..0;
    for y in 0..pixels.height() {
        let start = areas.len();
        let mut row = pixels.row(y).iter().map(|pixel| pixel >> 24 >= 0x80);
        let mut x = 0;
        while let Some(skipped) = row.by_ref().position(|solid| solid) {
            let left = x + skipped;
            let more = row.by_ref().take_while(|solid| *solid).count();
            x = left + more + 2;
            areas.push(Rectangle {
                x: left as i16,
                y: y as i16,
                width: more as u16 + 1,
                height: 1,
            });
        }
        // The same again makes the rectangles above longer.
        let same = areas[start..]
            .iter()
            .map(|area| (area.x, area.width))
            .eq(areas[above.clone()].iter().map(|area| (area.x, area.width)));
        if same && !above.is_empty() {
            areas.truncate(start);
            for area in &mut areas[above.clone()] {
                area.height += 1;
            }
        } else {
            above = start..areas.len();
        }
    }
    areas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_parts_are_found() {
        let (o, x, half) = (0, 0xFF00_0000, 0x4000_0000);
        #[rustfmt::skip]
        let pixels = vec![
            x, x, x, x, x,
            o, x, x, x, o,
            o, x, x, x, half,
            x, o, x, o, x,
            o, o, o, o, o,
            o, o, o, o, x,
        ];
        let areas = solid(&Pixmap::from_pixels(5, 6, pixels));
        let areas: Vec<_> = areas
            .iter()
            .map(|area| (area.x, area.y, area.width, area.height))
            .collect();
        let expected = [
            (0, 0, 5, 1),
            (1, 1, 3, 2),
            (0, 3, 1, 1),
            (2, 3, 1, 1),
            (4, 3, 1, 1),
            (4, 5, 1, 1),
        ];
        assert_eq!(areas, expected);
        assert!(solid(&Pixmap::new(3, 3)).is_empty());
    }
}
