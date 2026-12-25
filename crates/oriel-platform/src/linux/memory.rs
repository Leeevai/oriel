//! Memory for pixels that another program can read too.

use rustix::{
    fs::{MemfdFlags, ftruncate, memfd_create},
    mm::{MapFlags, ProtFlags, mmap, munmap},
};
use std::{ffi::c_void, os::fd::OwnedFd, ptr, slice};

pub(crate) struct Memory {
    start: *mut u32,
    /// How many pixels fit.
    pub room: usize,
}

impl Memory {
    /// Memory for some pixels, all of them clear, and the file that other
    /// programs find it by.
    pub fn new(room: usize) -> Option<(Self, OwnedFd)> {
        let length = room * 4;
        let file = memfd_create("oriel", MemfdFlags::CLOEXEC).ok()?;
        ftruncate(&file, length as u64).ok()?;
        let start = unsafe {
            mmap(
                ptr::null_mut(),
                length,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &file,
                0,
            )
        };
        let start = start.ok()?.cast::<u32>();
        Some((Self { start, room }, file))
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // Others only read it, and never while it is written to.
        unsafe { slice::from_raw_parts_mut(self.start, self.room) }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // The other program has its own way to the memory.
        unsafe { munmap(self.start.cast::<c_void>(), self.room * 4).ok() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Read};

    #[test]
    fn others_see_what_is_written() {
        let (mut memory, file) = Memory::new(3).unwrap();
        assert_eq!(memory.pixels(), [0, 0, 0]);
        memory.pixels()[1] = 0xFF00_00FF;
        let mut bytes = Vec::new();
        File::from(file).read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), 12);
        assert_eq!(bytes[4..8], 0xFF00_00FF_u32.to_ne_bytes());
    }
}
