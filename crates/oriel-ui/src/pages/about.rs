//! Which Oriel this is, where people find out more about it, and how it ends.

use crate::{Action, Ui, panel::Panel, widgets::Tone};
use oriel_draw::Rect;

/// How high it is.
pub(super) const HEIGHT: f32 = 41.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PLACE: &str = env!("CARGO_PKG_REPOSITORY");

/// Whether that is what somebody looks for in the settings.
pub(super) fn is_meant(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let names = ["quit", "exit", "version", "problem"];
    text.len() > 1 && names.iter().any(|name| name.starts_with(&text))
}

pub(super) fn draw(ui: &mut Ui, area: Rect, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, 12.0, look.card);
    let mut line = area.inset_xy(12.0, 0.0);
    let name = format!("Oriel {VERSION}");
    let style = look.text(12.5);
    let width = ui.canvas.measure(&name, &style, f32::MAX).w.ceil();
    ui.text(line.cut_left(width.min(line.w)), &name, &style);
    line.cut_left(10.0);
    let news = format!("{PLACE}/releases/tag/v{VERSION}");
    let complain = format!("{PLACE}/issues/new/choose");
    let buttons = [
        ("News", Action::OpenLink(news)),
        ("Report a problem", Action::OpenLink(complain)),
        // Most computers show no icon with a menu, so this is the place for it.
        ("Quit", Action::Quit),
    ];
    // Where there is little room, the last ones matter most.
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, _)| ui.button_width(label) + 6.0)
        .collect();
    let mut from = buttons.len() - 1;
    while from > 0 && widths[from - 1..].iter().sum::<f32>() - 6.0 <= line.w {
        from -= 1;
    }
    line.cut_left(line.w + 6.0 - widths[from..].iter().sum::<f32>());
    for ((label, action), width) in buttons.into_iter().zip(widths).skip(from) {
        let place = line.cut_left(width - 6.0);
        line.cut_left(6.0);
        let place = place.centered(place.w, 25.0);
        if ui.button(("about", label), place, label, Tone::Plain) {
            panel.actions.push(action);
        }
    }
}
