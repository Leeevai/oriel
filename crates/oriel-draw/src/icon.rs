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

    /// Its name in the Phosphor collection, such as `gear-six`.
    pub fn name(self) -> &'static str {
        DATA[self as usize][0]
    }

    /// Finds an icon by its name.
    pub fn from_name(name: &str) -> Option<Self> {
        DATA.binary_search_by_key(&name, |entry| entry[0])
            .ok()
            .map(|at| Self::ALL[at])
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
                let ink: usize = stencil.rows().flatten().map(|&c| usize::from(c)).sum();
                // The least is three small dots, which have about 21 pixels.
                let covered = ink / 255;
                assert!(covered > 15, "{icon:?} {style:?} covers {covered} pixels");
                // Some icons touch the edge of their grid.
                let (left, top) = (stencil.left, stencil.top);
                assert!(left >= -1 && top >= -1, "{icon:?} {style:?}: {left}, {top}");
            }
        }
    }

    #[test]
    fn names_lead_back_to_their_icon() {
        for icon in Icon::ALL {
            assert_eq!(Icon::from_name(icon.name()), Some(icon));
        }
        assert_eq!(Icon::GearSix.name(), "gear-six");
        assert_eq!(Icon::from_name("no such icon"), None);
    }
}
