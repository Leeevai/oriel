//! Which Oriel this is, and where people find out more about it.

use crate::{Action, Ui, panel::Panel, widgets::Tone};
use oriel_draw::Rect;

/// How high it is.
pub(super) const HEIGHT: f32 = 41.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PLACE: &str = env!("CARGO_PKG_REPOSITORY");

pub(super) fn draw(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, 12.0, look.card);
    let mut line = area.inset_xy(12.0, 0.0);
    let name = format!("Oriel {VERSION}");
    let style = look.text(12.5);
    let width = ui.canvas.measure(&name, &style, f32::MAX).w.ceil();
    ui.text(line.cut_left(width.min(line.w)), &name, &style);
    line.cut_left(10.0);
    let links = [
        ("Report a problem", format!("{PLACE}/issues/new/choose")),
        ("What is new", format!("{PLACE}/releases/tag/v{VERSION}")),
    ];
    for (label, link) in links {
        let width = ui.button_width(label);
        if width > line.w {
            break;
        }
        let place = line.cut_right(width).centered(width, 25.0);
        line.cut_right(6.0);
        if ui.button(("about", label), place, label, Tone::Plain) {
            panel.actions.push(Action::OpenLink(link));
        }
    }
}
