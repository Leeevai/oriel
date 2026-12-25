//! Memory that goes back to the system as soon as nobody needs it any more.
//!
//! The allocators of macOS and Linux keep large blocks for whoever wants one next, and
//! what they keep counts as used. After somebody had copied a large picture on macOS,
//! that was 200 MB. Windows gives them back.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr,
};

/// Blocks of so many bytes and more come from the system, each on its own.
const LARGE: usize = 1 << 20;
/// They begin at a multiple of this, whatever the processor.
const PAGE: usize = 4096;

/// The allocator of the program.
pub struct Allocator;

/// Whether a block comes from the system. This is the same for all of its life.
fn is_large(layout: Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

/// A new block from the system, full of zeros, or null if there is none.
fn map(size: usize) -> *mut u8 {
    let access = libc::PROT_READ | libc::PROT_WRITE;
    let kind = libc::MAP_PRIVATE | libc::MAP_ANON;
    // SAFETY: this maps new memory, and changes none that is in use.
    let block = unsafe { libc::mmap(ptr::null_mut(), size, access, kind, -1, 0) };
    if block == libc::MAP_FAILED {
        return ptr::null_mut();
    }
    block.cast()
}

// SAFETY: every block goes back to where it came from, since only its layout decides that.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_large(layout) {
            return map(layout.size());
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_large(layout) {
            return map(layout.size());
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if is_large(layout) {
            unsafe { libc::munmap(block.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(block, layout) };
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: whoever asks makes sure that this is a size a block can have.
        let wanted = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        if !is_large(layout) && !is_large(wanted) {
            return unsafe { System.realloc(block, layout, size) };
        }
        let new = unsafe { self.alloc(wanted) };
        if !new.is_null() {
            unsafe {
                ptr::copy_nonoverlapping(block, new, size.min(layout.size()));
                self.dealloc(block, layout);
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::slice;

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).unwrap()
    }

    #[test]
    fn new_blocks_can_be_full_of_zeros() {
        for size in [100, LARGE - 1, LARGE, LARGE * 3 + 5] {
            unsafe {
                let block = Allocator.alloc_zeroed(layout(size));
                let bytes = slice::from_raw_parts_mut(block, size);
                assert!(bytes.iter().all(|&byte| byte == 0), "{size}");
                bytes.fill(7);
                Allocator.dealloc(block, layout(size));
            }
        }
    }

    #[test]
    fn what_is_in_a_block_stays_when_its_size_changes() {
        let sizes = [1000, 5000, LARGE, LARGE * 4 + 1, LARGE + 9, 3000, 10];
        unsafe {
            let mut block = Allocator.alloc(layout(sizes[0]));
            for at in 0..sizes[0] {
                block.add(at).write(at as u8);
            }
            for pair in sizes.windows(2) {
                block = Allocator.realloc(block, layout(pair[0]), pair[1]);
                let kept = pair[0].min(pair[1]).min(1000);
                let bytes = slice::from_raw_parts(block, kept);
                let same = bytes.iter().enumerate().all(|(at, &byte)| byte == at as u8);
                assert!(same, "from {} to {}", pair[0], pair[1]);
            }
            Allocator.dealloc(block, layout(10));
        }
    }

    #[test]
    fn blocks_begin_where_they_have_to() {
        for align in [1, 64, PAGE, PAGE * 16] {
            let layout = Layout::from_size_align(LARGE, align).unwrap();
            unsafe {
                let block = Allocator.alloc(layout);
                assert_eq!(block.addr() % align, 0);
                block.add(LARGE - 1).write(1);
                Allocator.dealloc(block, layout);
            }
        }
    }
}
