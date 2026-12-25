//! What is kept between frames.

use crate::shape::Corner;
use std::{collections::HashMap, rc::Rc};

/// Everything that is too expensive to make again for every frame.
///
/// Keep one on the thread that draws and pass it to every
/// [`Canvas`](crate::Canvas).
#[derive(Default)]
pub struct Cache {
    corners: HashMap<[u32; 2], Rc<Corner>>,
    /// Spare memory for the coverage of a row.
    pub(crate) cover: Vec<u8>,
    /// The same for a second shape.
    pub(crate) cut: Vec<u8>,
    /// Spare memory for the pixels of a row.
    pub(crate) row: Vec<u32>,
    /// Spare memory for the coverage of a path.
    pub(crate) mask: Vec<u8>,
}

impl Cache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// A corner of `radius` pixels. See [`Corner::new`].
    pub(crate) fn corner(&mut self, radius: f32, smooth: f32) -> Rc<Corner> {
        // Radii change with every frame of an animation. Keep only recent ones.
        if self.corners.len() > 64 {
            self.corners.clear();
        }
        let key = [
            (radius * 8.0).round() as u32,
            (smooth * 50.0).round() as u32,
        ];
        let make = || Rc::new(Corner::new(key[0] as f32 / 8.0, key[1] as f32 / 50.0));
        self.corners.entry(key).or_insert_with(make).clone()
    }
}
