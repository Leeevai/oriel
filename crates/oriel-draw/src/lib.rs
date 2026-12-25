//! A small software renderer for Oriel.
//!
//! Everything the app shows is drawn by this crate into a buffer of pixels that
//! the window system can show as it is. There is no GPU context to keep alive
//! and no framework: a frame costs a few milliseconds when something changes,
//! and nothing at all otherwise.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cache;
mod canvas;
mod color;
mod geom;
mod icon;
mod icons;
mod paint;
mod path;
mod picture;
pub mod pixel;
mod pixmap;
mod resample;
mod rows;
mod shape;
mod text;

pub use cache::Cache;
pub use canvas::{Apart, Canvas, Edges, State};
pub use color::Color;
pub use geom::{Point, PxRect, Rect, Size};
pub use icon::IconStyle;
pub use icons::Icon;
pub use paint::{Paint, Ramp};
pub use path::Path;
pub use picture::Picture;
pub use pixmap::Pixmap;
pub use shape::{Radii, Shape};
pub use text::{Align, Face, Fonts, Paragraph, TextStyle};
