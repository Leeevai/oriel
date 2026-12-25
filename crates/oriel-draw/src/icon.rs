//! Icons.

use crate::icons::{DATA, Icon};

/// How an icon is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconStyle {
    /// As a solid shape.
    #[default]
    Filled,
    /// With thick lines.
    Outlined,
}

impl Icon {
    /// The width and height of the grid that outlines are drawn on.
    pub(crate) const UNITS: f32 = 256.0;

    /// Its shape in the notation of SVG paths.
    pub(crate) fn outline(self, style: IconStyle) -> &'static str {
        match style {
            IconStyle::Filled => DATA[self as usize][1],
            IconStyle::Outlined => DATA[self as usize][2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Stencil;

    #[test]
    fn every_outline_can_be_drawn() {
        for icon in Icon::ALL {
            for style in [IconStyle::Filled, IconStyle::Outlined] {
                let stencil = Stencil::svg(icon.outline(style), 32.0 / Icon::UNITS);
                let covered: usize = stencil
                    .rows()
                    .flatten()
                    .map(|&cover| usize::from(cover) / 255)
                    .sum();
                assert!(covered > 20, "{icon:?} {style:?} covers {covered} pixels");
                assert!(stencil.left >= 0 && stencil.top >= 0, "{icon:?} {style:?}");
            }
        }
    }
}
