//! The parts that pages are made of.

mod buttons;
mod field;
mod graph;
mod meters;
mod scroll;
mod segments;
mod slider;
mod switch;

pub use buttons::Tone;
pub(crate) use field::Editing;
pub use field::Field;
pub(crate) use scroll::Scroll;
