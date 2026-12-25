//! Window geometry: where the notch window sits and how big it is.
//!
//! All values are logical points with the origin at the top-left corner of
//! the screen, which is what the window layer works in.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.width / 2.0
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Grows the rectangle by `amount` on the left, right and bottom, never above the top.
    pub fn padded_below(&self, amount: f64) -> Rect {
        Rect::new(
            self.x - amount,
            self.y,
            self.width + 2.0 * amount,
            self.height + amount,
        )
    }

    /// Rounds the position down and the size up so the content always fits whole pixels.
    pub fn snapped(&self) -> Rect {
        let x = self.x.floor();
        let y = self.y.floor();
        Rect::new(x, y, (self.right() - x).ceil(), (self.bottom() - y).ceil())
    }
}

/// Size of the physical notch of a display.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct NotchSize {
    pub width: f64,
    pub height: f64,
}

/// What the layout needs to know about the display.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// The physical notch, when the display has one.
    pub notch: Option<NotchSize>,
}

/// Whether to follow the physical notch or draw an island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotchMode {
    /// Use the physical notch when there is one, otherwise an island.
    #[default]
    Auto,
    /// Always use the physical notch size, even on displays without one.
    Notch,
    /// Always draw a free-floating island.
    Island,
}

/// The tunable parts of the layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayoutOptions {
    pub mode: NotchMode,
    /// Extra width added to each side of the collapsed shape.
    pub extra_width: f64,
    /// Extra height added below the collapsed shape.
    pub extra_height: f64,
    pub expanded_width: f64,
    pub expanded_height: f64,
    /// Size of the island on displays without a notch.
    pub island_width: f64,
    pub island_height: f64,
    /// Distance from the top of the screen to the island.
    pub island_top: f64,
    /// Transparent margin kept around the collapsed shape so the cursor is
    /// noticed slightly before it reaches the visible edge.
    pub hover_margin: f64,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            mode: NotchMode::Auto,
            extra_width: 0.0,
            extra_height: 0.0,
            expanded_width: 620.0,
            expanded_height: 260.0,
            island_width: 200.0,
            island_height: 32.0,
            island_top: 0.0,
            hover_margin: 4.0,
        }
    }
}

/// Where everything goes.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    /// Whether the shape sits in a physical notch.
    pub has_notch: bool,
    /// The visible collapsed shape.
    pub shape: Rect,
    /// The window while collapsed: the shape plus its hover margin.
    pub collapsed: Rect,
    /// The window while expanded.
    pub expanded: Rect,
}

/// Size of a standard macOS notch, used when a notch is requested on a
/// display that has none.
pub const DEFAULT_NOTCH: NotchSize = NotchSize {
    width: 180.0,
    height: 32.0,
};

/// Computes the layout for `screen` under `options`.
pub fn layout(screen: &Screen, options: &LayoutOptions) -> Layout {
    let (has_notch, base, top) = match (options.mode, screen.notch) {
        (NotchMode::Island, _) | (NotchMode::Auto, None) => (
            false,
            NotchSize {
                width: options.island_width,
                height: options.island_height,
            },
            options.island_top,
        ),
        (NotchMode::Notch, None) => (true, DEFAULT_NOTCH, 0.0),
        (_, Some(notch)) => (true, notch, 0.0),
    };

    let shape_width = (base.width + 2.0 * options.extra_width)
        .min(screen.width)
        .max(1.0);
    let shape_height = (base.height + options.extra_height)
        .min(screen.height)
        .max(1.0);
    let top = top.clamp(0.0, (screen.height - shape_height).max(0.0));
    let center_x = screen.width / 2.0;
    let shape = Rect::new(center_x - shape_width / 2.0, top, shape_width, shape_height);

    let margin = options.hover_margin.max(0.0);
    let mut collapsed = shape.padded_below(margin);
    collapsed = clamp_to_screen(collapsed, screen);

    let expanded_width = options.expanded_width.max(shape_width).min(screen.width);
    let expanded_height = options
        .expanded_height
        .max(shape_height + margin)
        .min(screen.height);
    let expanded = clamp_to_screen(
        Rect::new(
            center_x - expanded_width / 2.0,
            top,
            expanded_width,
            expanded_height,
        ),
        screen,
    );

    Layout {
        has_notch,
        shape: shape.snapped(),
        collapsed: collapsed.snapped(),
        expanded: expanded.snapped(),
    }
}

fn clamp_to_screen(rect: Rect, screen: &Screen) -> Rect {
    let width = rect.width.min(screen.width);
    let height = rect.height.min(screen.height);
    let x = rect.x.clamp(0.0, screen.width - width);
    let y = rect.y.clamp(0.0, screen.height - height);
    Rect::new(x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notch_screen() -> Screen {
        Screen {
            width: 1512.0,
            height: 982.0,
            scale: 2.0,
            notch: Some(NotchSize {
                width: 200.0,
                height: 37.0,
            }),
        }
    }

    fn plain_screen() -> Screen {
        Screen {
            width: 1920.0,
            height: 1080.0,
            scale: 1.0,
            notch: None,
        }
    }

    #[test]
    fn notch_shape_matches_the_physical_notch() {
        let layout = layout(&notch_screen(), &LayoutOptions::default());
        assert!(layout.has_notch);
        assert_eq!(layout.shape, Rect::new(656.0, 0.0, 200.0, 37.0));
        assert_eq!(layout.collapsed, Rect::new(652.0, 0.0, 208.0, 41.0));
        assert_eq!(layout.expanded, Rect::new(446.0, 0.0, 620.0, 260.0));
    }

    #[test]
    fn island_is_used_without_a_notch() {
        let layout = layout(&plain_screen(), &LayoutOptions::default());
        assert!(!layout.has_notch);
        assert_eq!(layout.shape, Rect::new(860.0, 0.0, 200.0, 32.0));
        assert_eq!(layout.shape.center_x(), 960.0);
    }

    #[test]
    fn island_can_be_forced_on_a_notch_display() {
        let options = LayoutOptions {
            mode: NotchMode::Island,
            island_top: 10.0,
            ..Default::default()
        };
        let layout = layout(&notch_screen(), &options);
        assert!(!layout.has_notch);
        assert_eq!(layout.shape.y, 10.0);
        assert_eq!(layout.shape.width, 200.0);
    }

    #[test]
    fn notch_can_be_simulated_on_a_plain_display() {
        let options = LayoutOptions {
            mode: NotchMode::Notch,
            ..Default::default()
        };
        let layout = layout(&plain_screen(), &options);
        assert!(layout.has_notch);
        assert_eq!(layout.shape.width, DEFAULT_NOTCH.width);
        assert_eq!(layout.shape.height, DEFAULT_NOTCH.height);
    }

    #[test]
    fn extra_size_grows_the_shape_symmetrically() {
        let options = LayoutOptions {
            extra_width: 10.0,
            extra_height: 5.0,
            ..Default::default()
        };
        let layout = layout(&notch_screen(), &options);
        assert_eq!(layout.shape, Rect::new(646.0, 0.0, 220.0, 42.0));
        assert_eq!(layout.shape.center_x(), 756.0);
    }

    #[test]
    fn expanded_is_never_smaller_than_the_shape() {
        let options = LayoutOptions {
            expanded_width: 100.0,
            expanded_height: 10.0,
            ..Default::default()
        };
        let layout = layout(&notch_screen(), &options);
        assert!(layout.expanded.width >= layout.shape.width);
        assert!(layout.expanded.height >= layout.collapsed.height);
    }

    #[test]
    fn everything_stays_on_screen() {
        let tiny = Screen {
            width: 300.0,
            height: 100.0,
            scale: 1.0,
            notch: None,
        };
        let options = LayoutOptions {
            expanded_width: 5000.0,
            expanded_height: 5000.0,
            island_top: 500.0,
            ..Default::default()
        };
        let layout = layout(&tiny, &options);
        for rect in [layout.shape, layout.collapsed, layout.expanded] {
            assert!(rect.x >= 0.0 && rect.y >= 0.0, "{rect:?}");
            assert!(rect.right() <= 300.0 && rect.bottom() <= 100.0, "{rect:?}");
        }
        assert!(
            layout
                .collapsed
                .contains(layout.shape.center_x(), layout.shape.y)
        );
    }

    #[test]
    fn rect_helpers() {
        let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!(rect.right(), 40.0);
        assert_eq!(rect.bottom(), 60.0);
        assert_eq!(rect.center_x(), 25.0);
        assert!(rect.contains(10.0, 20.0));
        assert!(!rect.contains(40.0, 20.0));
        assert_eq!(rect.padded_below(2.0), Rect::new(8.0, 20.0, 34.0, 42.0));
        assert_eq!(
            Rect::new(1.5, 2.5, 3.2, 4.2).snapped(),
            Rect::new(1.0, 2.0, 4.0, 5.0)
        );
    }

    #[test]
    fn serializes_for_the_frontend() {
        let json =
            serde_json::to_string(&layout(&plain_screen(), &LayoutOptions::default())).unwrap();
        assert!(json.contains("\"hasNotch\":false"));
        assert!(json.contains("\"shape\":{\"x\":860.0"));
    }
}
