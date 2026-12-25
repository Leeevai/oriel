//! What shapes are filled with.

use crate::{Color, pixel};

/// What a shape is filled with.
#[derive(Clone, Debug)]
pub enum Paint {
    /// One colour.
    Solid(Color),
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

/// A paint ready to produce rows of pixels.
pub(crate) enum Shader {
    Solid(u32),
}

impl Shader {
    pub fn new(paint: Paint) -> Self {
        match paint {
            Paint::Solid(color) => Self::Solid(pixel::pack(color)),
        }
    }
}
