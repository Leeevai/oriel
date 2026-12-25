//! Where the panel is on the screen.

use oriel_core::settings::{self, Settings};
use oriel_draw::{Point, Rect, Size};

/// A screen, in logical units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub size: Size,
    /// Pixels in one logical unit.
    pub scale: f32,
    /// The part of the top edge that the camera covers, if there is one.
    pub notch: Option<Rect>,
}

/// The size of the shape on screens that have no notch, but should seem to.
const NOTCH_RADIUS: f32 = 10.0;

/// Where the panel is, worked out from the screen and the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Whether it hangs from the edge of the screen. Otherwise it floats below.
    pub hangs: bool,
    /// The real notch behind it.
    pub notch: Option<Rect>,
    /// The closed shape while there is nothing to show in it.
    pub idle: Rect,
    /// How far the curves at the top reach to both sides when it is open.
    pub flare: f32,
    /// Radius of the bottom corners when it is open.
    pub radius: f32,
    pub(crate) screen: Size,
}

impl Place {
    pub fn new(screen: &Screen, settings: &Settings) -> Self {
        let panel = &settings.panel;
        let island = match panel.shape {
            settings::Shape::Island => true,
            settings::Shape::Auto | settings::Shape::Notch => false,
        };
        let notch = screen.notch.filter(|_| !island);
        let idle = match notch {
            Some(notch) => Rect {
                x: notch.x - panel.extra_width,
                y: 0.0,
                w: notch.w + 2.0 * panel.extra_width,
                h: notch.h + panel.extra_height,
            },
            None => {
                let (w, h) = (panel.idle_width, panel.idle_height);
                let middle = screen.size.w * panel.position / 100.0;
                Rect::new(middle - w / 2.0, if island { panel.gap } else { 0.0 }, w, h)
            }
        };
        let mut place = Self {
            hangs: !island,
            notch,
            idle,
            flare: if island {
                0.0
            } else {
                settings.appearance.flare
            },
            radius: settings.appearance.corner_radius,
            screen: screen.size,
        };
        place.idle = place.body(Size {
            w: idle.w,
            h: idle.h,
        });
        place
    }

    /// Where the middle of its upper edge is.
    pub fn anchor(&self) -> Point {
        Point::new(self.idle.center().x, self.idle.y)
    }

    /// Where a panel of some size is, without the curves at its top. It is centred
    /// around a notch or like the closed shape, but always inside the screen.
    pub fn body(&self, size: Size) -> Rect {
        self.beside((size, 0.0))
    }

    /// The same with its middle that far to the right, or to the left if it is less than 0.
    pub fn beside(&self, extent: (Size, f32)) -> Rect {
        self.body_at(self.anchor(), extent)
    }

    /// The same while it is on its way there from somewhere else.
    pub fn body_at(&self, anchor: Point, (size, aside): (Size, f32)) -> Rect {
        let w = size.w.min(self.screen.w - 2.0 * self.flare);
        let h = size.h.min(self.screen.h - anchor.y);
        let (least, most) = (self.flare, self.screen.w - w - self.flare);
        let x = (anchor.x + aside - w / 2.0).max(least).min(most);
        Rect::new(x, anchor.y, w, h)
    }

    /// Whether there is a way from `before` to here that somebody can follow. There is
    /// none to another screen, and none from an island to the edge.
    pub fn follows(&self, before: &Self) -> bool {
        let kind = |place: &Self| (place.screen, place.notch, place.hangs);
        kind(self) == kind(before)
    }

    /// The outline of a body that is open to some extent, from 0 to 1.
    pub fn shape(&self, body: Rect, open: f32) -> oriel_draw::Shape {
        let mix = |closed: f32, wide: f32| closed + (wide - closed) * open;
        if self.hangs {
            let closed = NOTCH_RADIUS
                .min(self.idle.h / 2.5)
                .min(self.radius.max(4.0));
            oriel_draw::Shape::Notch {
                body,
                flare: mix(self.flare.min(6.0), self.flare),
                radius: mix(closed, self.radius).min(body.h / 2.0),
            }
        } else {
            let radius = mix(self.idle.h / 2.0, self.radius).min(body.h / 2.0);
            oriel_draw::Shape::Rounded(body, radius.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::settings::Settings;

    fn screen(notch: Option<Rect>) -> Screen {
        Screen {
            size: Size {
                w: 1512.0,
                h: 982.0,
            },
            scale: 2.0,
            notch,
        }
    }

    const NOTCH: Rect = Rect::new(663.5, 0.0, 185.0, 32.0);

    #[test]
    fn a_real_notch_is_covered_exactly() {
        let place = Place::new(&screen(Some(NOTCH)), &Settings::default());
        assert!(place.hangs);
        assert_eq!(place.idle, NOTCH);
        let open = place.body(Size { w: 540.0, h: 200.0 });
        assert_eq!(open.center().x, NOTCH.center().x);
    }

    #[test]
    fn without_a_notch_the_size_comes_from_the_settings() {
        let mut settings = Settings::default();
        let place = Place::new(&screen(None), &settings);
        assert_eq!(place.idle, Rect::new(756.0 - 95.0, 0.0, 190.0, 30.0));
        settings.panel.shape = settings::Shape::Island;
        let place = Place::new(&screen(Some(NOTCH)), &settings);
        assert!(!place.hangs && place.notch.is_none());
        assert_eq!(place.idle.y, settings.panel.gap);
    }

    #[test]
    fn the_panel_stays_on_the_screen() {
        let mut settings = Settings::default();
        for (position, side) in [(0.0, 0.0), (100.0, 1512.0)] {
            settings.panel.position = position;
            let place = Place::new(&screen(None), &settings);
            let open = place.body(Size { w: 540.0, h: 200.0 });
            let edge = if position == 0.0 {
                open.x - place.flare
            } else {
                open.right() + place.flare
            };
            assert!((edge - side).abs() < 0.01, "{open:?}");
        }
        let place = Place::new(&screen(None), &settings);
        assert!(place.body(Size { w: 9e3, h: 9e3 }).h <= 982.0);
    }
}
