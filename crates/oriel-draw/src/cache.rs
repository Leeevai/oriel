//! What is kept between frames.

use crate::shape::Corner;
use std::{collections::HashMap, rc::Rc};

/// Everything that is too expensive to make again for every frame.
///
/// Keep one on the thread that draws and pass it to every
/// [`Canvas`](crate::Canvas).
#[derive(Default)]
pub struct Cache {
    corners: HashMap<u32, Rc<Corner>>,
    /// Spare memory for the coverage of a row.
    pub(crate) cover: Vec<u8>,
}

impl Cache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// A corner of `radius` pixels.
    pub(crate) fn corner(&mut self, radius: f32) -> Rc<Corner> {
        // Radii change with every frame of an animation. Keep only recent ones.
        if self.corners.len() > 64 {
            self.corners.clear();
        }
        let eighths = (radius * 8.0).round() as u32;
        let make = || Rc::new(Corner::new(eighths as f32 / 8.0));
        self.corners.entry(eighths).or_insert_with(make).clone()
    }
}
