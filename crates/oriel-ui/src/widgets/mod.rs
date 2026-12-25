//! The parts that pages are made of.

mod buttons;
mod changing;
mod draft;
mod field;
mod graph;
mod links;
mod marked;
mod menu;
mod meters;
mod picker;
mod running;
mod scroll;
mod segments;
mod shortcut;
mod shortened;
mod signs;
mod slider;
mod switch;
mod tip;
mod visualizer;

pub use buttons::Tone;
pub(crate) use changing::Changing;
pub(crate) use draft::{Draft, Meaning};
pub(crate) use field::Editing;
pub use field::Field;
pub use graph::Series;
pub(crate) use marked::Marked;
pub(crate) use menu::Menu;
pub(crate) use picker::{Picker, Start};
pub(crate) use scroll::{Offer, Scroll, each};
pub(crate) use shortcut::Recording;
pub(crate) use tip::Tip;
