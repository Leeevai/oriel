//! Pictures of the window that the compositor reads.

use super::{Globals, State};
use crate::linux::memory::Memory;
use oriel_draw::{Pixmap, PxRect};
use std::{
    os::fd::AsFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_shm::Format,
    },
};

/// More than this are never needed at once, unless the compositor hangs.
const MOST: usize = 4;

pub(super) struct Buffer {
    pub buffer: WlBuffer,
    memory: Memory,
    /// Whether the compositor may still read it.
    busy: Arc<AtomicBool>,
    /// Where it is not up to date.
    stale: PxRect,
}

impl Buffer {
    /// A picture in which everything can be seen through.
    pub fn new(
        globals: &Globals,
        queue: &QueueHandle<State>,
        columns: usize,
        rows: usize,
    ) -> Option<Self> {
        let (memory, file) = Memory::new(columns * rows)?;
        let (width, height, stride) = (columns as i32, rows as i32, columns as i32 * 4);
        let pool = globals
            .shm
            .create_pool(file.as_fd(), stride * height, queue, ());
        let busy = Arc::new(AtomicBool::new(false));
        let format = Format::Argb8888;
        let buffer = pool.create_buffer(0, width, height, stride, format, queue, busy.clone());
        // The buffer keeps what it needs of it.
        pool.destroy();
        Some(Self {
            buffer,
            memory,
            busy,
            stale: PxRect::new(0, 0, width, height),
        })
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        self.memory.pixels()
    }

    /// The compositor reads it from now on, until it says that it is done.
    pub fn lend(&self) {
        self.busy.store(true, Ordering::Release);
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

/// The pictures of one size that take turns.
#[derive(Default)]
pub(super) struct Buffers {
    size: (usize, usize),
    all: Vec<Buffer>,
    /// The one that was drawn last.
    last: usize,
    /// Where the window was in the picture that was drawn last. There is nothing
    /// around it.
    content: PxRect,
}

impl Buffers {
    pub fn new(size: (usize, usize)) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    /// Draws the window at a place in a picture that nobody reads. The answer is
    /// where it looks different from the picture before.
    pub fn draw(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        pixels: &Pixmap,
        at: (i32, i32),
        changed: &[PxRect],
    ) -> Option<Vec<PxRect>> {
        let shift = |area: &PxRect| {
            PxRect::new(
                area.x0 + at.0,
                area.y0 + at.1,
                area.x1 + at.0,
                area.y1 + at.1,
            )
        };
        let whole = PxRect::new(0, 0, self.size.0 as i32, self.size.1 as i32);
        let content = shift(&pixels.bounds()).intersect(whole);
        let mut fresh: Vec<_> = if self.all.is_empty() {
            vec![whole]
        } else if content != self.content {
            vec![content.union(self.content)]
        } else {
            changed.iter().map(shift).collect()
        };
        fresh.retain(|area| !area.intersect(whole).is_empty());
        self.content = content;
        for buffer in &mut self.all {
            for area in &fresh {
                buffer.stale = buffer.stale.union(*area);
            }
        }
        let is_free = |buffer: &Buffer| !buffer.busy.load(Ordering::Acquire);
        // The last one needs the least to be up to date.
        let last = self.all.get(self.last).is_some_and(is_free);
        let free = last
            .then_some(self.last)
            .or_else(|| self.all.iter().position(is_free));
        let place = match free {
            Some(place) => place,
            None if self.all.len() < MOST => {
                let buffer = Buffer::new(globals, queue, self.size.0, self.size.1)?;
                self.all.push(buffer);
                self.all.len() - 1
            }
            None => (self.last + 1) % self.all.len(),
        };
        self.last = place;
        let buffer = &mut self.all[place];
        let stale = std::mem::take(&mut buffer.stale).intersect(whole);
        let memory = buffer.pixels();
        let (left, right) = (stale.x0 as usize, stale.x1 as usize);
        for y in stale.y0..stale.y1 {
            let row = &mut memory[y as usize * self.size.0..][..self.size.0];
            if !(content.y0..content.y1).contains(&y) {
                row[left..right].fill(0);
                continue;
            }
            let from = (content.x0 as usize).clamp(left, right);
            let to = (content.x1 as usize).clamp(from, right);
            row[left..from].fill(0);
            row[to..right].fill(0);
            let source = pixels.row((y - at.1) as usize);
            let column = |x: usize| (x as i32 - at.0) as usize;
            if from < to {
                row[from..to].copy_from_slice(&source[column(from)..column(to)]);
            }
        }
        Some(fresh)
    }

    /// Where the window is in the picture that was drawn last.
    pub fn area(&self) -> PxRect {
        self.content
    }

    /// The picture that was drawn last.
    pub fn last(&self) -> Option<&Buffer> {
        self.all.get(self.last)
    }

    /// The window in the picture that was drawn last, and where it is there.
    pub fn content(&mut self) -> Option<(Pixmap, PxRect)> {
        let area = self.content;
        let columns = self.size.0;
        let memory = self.all.get_mut(self.last)?.pixels();
        let mut copy = Vec::with_capacity(area.width() * area.height());
        for y in area.y0 as usize..area.y1 as usize {
            copy.extend(&memory[y * columns..][area.x0 as usize..area.x1 as usize]);
        }
        let copy = Pixmap::from_pixels(area.width(), area.height(), copy);
        Some((copy, area))
    }
}

impl Dispatch<WlBuffer, Arc<AtomicBool>> for State {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        busy: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            busy.store(false, Ordering::Release);
        }
    }
}
