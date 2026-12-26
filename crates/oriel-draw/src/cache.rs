//! What is kept between frames.

use crate::{Fonts, Icon, IconStyle, Picture, Pixmap, path::Stencil, shape::Corner};
use std::{collections::HashMap, rc::Rc};

/// Pictures scaled for the screen are dropped after this many unused frames.
const PICTURE_FRAMES: u32 = 30;

/// So many pictures are scaled in one frame as long as they are hardly visible.
const PICTURES_AT_ONCE: u32 = 5;

/// Everything that is too expensive to make again for every frame.
///
/// Keep one on the thread that draws and pass it to every
/// [`Canvas`](crate::Canvas).
#[derive(Default)]
pub struct Cache {
    /// Fonts, and the text already laid out with them.
    pub fonts: Fonts,
    corners: HashMap<[u32; 2], Rc<Corner>>,
    pictures: HashMap<(u64, usize, usize), Scaled>,
    /// How many pictures were scaled for this frame.
    scaled: u32,
    frame: u32,
    icons: HashMap<(Icon, IconStyle, usize), Rc<Stencil>>,
    /// Spare memory for the coverage of a row.
    pub(crate) cover: Vec<u8>,
    /// The same for a second shape.
    pub(crate) cut: Vec<u8>,
    /// Spare memory for the pixels of a row.
    pub(crate) row: Vec<u32>,
    /// Spare memory for the coverage of a path.
    pub(crate) mask: Vec<u8>,
    /// Spare memory for coverage that is being faded.
    pub(crate) faded: Vec<u8>,
    /// Pixels for what is set apart. They stay for the next frame if it is likely to need
    /// them, too.
    pub(crate) apart: Pixmap,
    pub(crate) sets_apart: bool,
}

struct Scaled {
    picture: Picture,
    used: u32,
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

    /// `picture` cropped and scaled to fill `width` by `height` pixels.
    pub(crate) fn scaled(&mut self, picture: &Picture, width: usize, height: usize) -> Picture {
        let count = &mut self.scaled;
        let make = || {
            *count += 1;
            Scaled {
                picture: Picture::new(picture.filling(width, height)),
                used: 0,
            }
        };
        let scaled = self
            .pictures
            .entry((picture.id(), width, height))
            .or_insert_with(make);
        scaled.used = self.frame;
        scaled.picture.clone()
    }

    /// Whether scaling `picture` as well would take this frame too long.
    pub(crate) fn is_busy(&self, picture: &Picture, width: usize, height: usize) -> bool {
        let is_new = || !self.pictures.contains_key(&(picture.id(), width, height));
        self.scaled >= PICTURES_AT_ONCE && is_new()
    }

    /// The coverage of an icon that is `size` pixels wide and high.
    pub(crate) fn icon(&mut self, icon: Icon, style: IconStyle, size: usize) -> Rc<Stencil> {
        if self.icons.len() > 512 {
            self.icons.clear();
        }
        let make = || Rc::new(Stencil::svg(icon.outline(style), size as f32 / Icon::UNITS));
        self.icons
            .entry((icon, style, size))
            .or_insert_with(make)
            .clone()
    }

    /// Call this after every frame. It drops what has not been drawn lately.
    pub fn end_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.scaled = 0;
        let frame = self.frame;
        self.pictures
            .retain(|_, scaled| frame.wrapping_sub(scaled.used) <= PICTURE_FRAMES);
        self.fonts.end_frame();
        if !std::mem::take(&mut self.sets_apart) {
            self.apart = Pixmap::default();
        }
    }

    /// Drops everything that can be made again, to give memory back.
    pub fn trim(&mut self) {
        let mut fonts = std::mem::take(&mut self.fonts);
        fonts.trim();
        *self = Self {
            fonts,
            ..Self::default()
        };
    }
}
