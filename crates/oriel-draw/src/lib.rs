//! A small software renderer for Oriel.
//!
//! Everything the app shows is drawn by this crate into a buffer of pixels that
//! the window system can show as it is. There is no GPU context to keep alive
//! and no framework: a frame costs a few milliseconds when something changes,
//! and nothing at all otherwise.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod color;
mod geom;
pub mod pixel;
mod pixmap;

pub use color::Color;
pub use geom::{Point, PxRect, Rect, Size};
pub use pixmap::Pixmap;
