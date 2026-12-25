//! The row at the top of the open panel.

use crate::{Pointer, State, Ui, View};
use oriel_draw::Rect;

/// Width of an icon with the space around it.
const TAB: f32 = 31.0;

/// Draws the row around the real notch, if there is one. Returns what to show
/// instead of `current`.
pub(crate) fn draw(
    ui: &mut Ui,
    area: Rect,
    notch: Option<Rect>,
    state: &State,
    current: View,
) -> Option<View> {
    let (left, right) = sides(area, notch);
    let mut right = right;
    let views = View::all(state);
    let (settings, pages) = views.split_last()?;
    let mut picked = None;
    // The settings are apart, at the other end.
    if tab(ui, right.cut_right(TAB - 7.0), *settings, current) {
        // The same icon leads back.
        picked = Some(if current == *settings {
            views[0]
        } else {
            *settings
        });
    }
    let mut left = Rect {
        x: left.x - 7.0,
        ..left
    };
    for view in pages {
        if tab(ui, left.cut_left(TAB), *view, current) {
            picked = Some(*view);
        }
    }
    picked
}

/// The parts of the row that nothing hides.
fn sides(area: Rect, notch: Option<Rect>) -> (Rect, Rect) {
    let (left, right) = match notch {
        Some(notch) => (notch.x - 6.0, notch.right() + 6.0),
        None => (area.center().x, area.center().x),
    };
    let mut one = area;
    let mut other = area;
    one.w = (left - area.x).max(0.0);
    other.x = right;
    other.w = (area.right() - right).max(0.0);
    (one, other)
}

/// Draws the icon of a view. Returns whether it was clicked.
fn tab(ui: &mut Ui, area: Rect, view: View, current: View) -> bool {
    let place = area.centered(area.w, 26.0);
    let response = ui.icon_button(("tab", view), place, view.icon(), 16.0, view == current);
    ui.point_with(&response, Pointer::Hand);
    ui.tip(&response, place, view.name());
    response.clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::settings::{Page, Settings};
    use oriel_draw::Size;

    const ROW: Rect = Rect::new(20.0, 0.0, 400.0, 36.0);

    fn state() -> State {
        let size = Size { w: 440.0, h: 300.0 };
        State::new(
            Settings::default(),
            Screen {
                size,
                scale: 1.0,
                notch: None,
            },
        )
    }

    #[test]
    fn icons_lead_to_their_pages() {
        let (state, mut bench) = (state(), Bench::new(440, 60));
        let home = View::Page(Page::Home);
        let mut click =
            |x: f32, current| bench.click(x, 18.0, |ui| draw(ui, ROW, None, &state, current));
        assert_eq!(click(22.0 + TAB, home), Some(View::Page(Page::Shelf)));
        assert_eq!(click(ROW.right() - 8.0, home), Some(View::Settings));
        assert_eq!(
            click(ROW.right() - 8.0, View::Settings),
            Some(home),
            "and back"
        );
        assert_eq!(click(180.0, home), None);
    }

    #[test]
    fn nothing_is_behind_the_notch() {
        let notch = Rect::new(120.0, 0.0, 200.0, 32.0);
        let (left, right) = sides(ROW, Some(notch));
        assert!(left.right() < notch.x && right.x > notch.right());
        assert_eq!(right.right(), ROW.right());
    }
}
