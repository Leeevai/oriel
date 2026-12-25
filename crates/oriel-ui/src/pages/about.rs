//! Which Oriel this is, whether there is a newer one, where people find out more about it,
//! and how it ends.

use crate::{Action, State, Ui, panel::Panel, widgets::Tone};
use oriel_core::versions::Search;
use oriel_draw::{Icon, Point, Rect};

/// Height of a row, and the space above the first and below the last.
const ROW: f32 = 31.0;
const AROUND: f32 = 5.0;
/// Height of a button, and the space between two.
const BUTTON: f32 = 25.0;
const GAP: f32 = 6.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PLACE: &str = env!("CARGO_PKG_REPOSITORY");

/// How high it is. When there is a newer version, it says how to get that.
pub(super) fn height(state: &State) -> f32 {
    let versions = &state.versions;
    let rows = match (&versions.newer, versions.command) {
        (None, _) => 1.0,
        (Some(_), None) => 2.0,
        (Some(_), Some(_)) => 3.0,
    };
    rows * ROW + 2.0 * AROUND
}

/// Whether that is what somebody looks for in the settings.
pub(super) fn is_meant(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let names = ["quit", "exit", "version", "problem", "update"];
    text.len() > 1 && names.iter().any(|name| name.starts_with(&text))
}

/// What there is to say about newer versions, if anything.
pub(super) fn explanation(state: &State) -> Option<String> {
    let versions = &state.versions;
    if versions.newer.is_some() && versions.command.is_some() {
        let how = "Run the command in a terminal to get it. Your settings stay.";
        return Some(how.into());
    }
    match &versions.search {
        Search::Failed(reason) => Some(format!("GitHub could not be asked. {reason}.")),
        _ => None,
    }
}

pub(super) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let look = ui.look;
    ui.canvas.rounded(area, 12.0, look.card);
    let mut rows = area.inset_xy(12.0, AROUND);
    let mut line = rows.cut_top(ROW);
    let name = format!("Oriel {VERSION}");
    let style = look.text(12.5);
    let width = ui.canvas.measure(&name, &style, f32::MAX).w.ceil();
    ui.text(line.cut_left(width.min(line.w)), &name, &style);
    line.cut_left(10.0);
    buttons(ui, line, state, panel);
    if let Some(newer) = &state.versions.newer {
        news(ui, rows, newer, state.versions.command, panel);
    }
}

/// A button that gets smaller where there is little room.
struct Item {
    label: &'static str,
    width: f32,
    icon: Icon,
    tip: &'static str,
    action: Action,
    /// From which step on it is an icon, and from which on it is gone.
    steps: (u32, u32),
}

/// So many times, something gets smaller. What matters most does so last.
const STEPS: u32 = 5;

impl Item {
    /// Its width after some steps, with the space behind it.
    fn room(&self, step: u32) -> f32 {
        match self.steps {
            (_, gone) if step >= gone => 0.0,
            (small, _) if step >= small => BUTTON + GAP,
            _ => self.width + GAP,
        }
    }
}

/// The buttons beside the name.
fn buttons(ui: &mut Ui, mut line: Rect, state: &State, panel: &mut Panel) {
    let mut items = Vec::new();
    // Otherwise, there is something better to do than to look once more.
    if state.versions.newer.is_none() {
        let link = format!("{PLACE}/releases/tag/v{VERSION}");
        items.push(Item {
            label: "News",
            width: ui.button_width("News"),
            icon: Icon::Info,
            tip: "What is new in this version",
            action: Action::OpenLink(link),
            steps: (2, 2),
        });
        let labels = ["Look now", "Looking…", "Up to date", "No answer"];
        let label = match state.versions.search {
            Search::Never => 0,
            Search::Running => 1,
            Search::Done => 2,
            Search::Failed(_) => 3,
        };
        // Nothing moves when it says something else.
        let widths = labels.map(|label| ui.button_width(label));
        items.push(Item {
            label: labels[label],
            width: widths.into_iter().fold(0.0, f32::max),
            icon: Icon::ArrowClockwise,
            tip: ["Look for a new version", labels[1], labels[2], labels[3]][label],
            action: Action::LookForUpdates,
            steps: (3, 5),
        });
    }
    let complain = "Report a problem";
    items.push(Item {
        label: complain,
        width: ui.button_width(complain),
        icon: Icon::ChatCircle,
        tip: complain,
        action: Action::OpenLink(format!("{PLACE}/issues/new/choose")),
        steps: (1, 4),
    });
    // Most computers show no icon with a menu, so this is the place for it.
    items.push(Item {
        label: "Quit",
        width: ui.button_width("Quit"),
        icon: Icon::Power,
        tip: "Quit",
        action: Action::Quit,
        steps: (STEPS + 1, STEPS + 1),
    });
    let all = |step: u32| items.iter().map(|item| item.room(step)).sum::<f32>() - GAP;
    let step = (0..STEPS).find(|step| all(*step) <= line.w);
    let step = step.unwrap_or(STEPS);
    line.cut_left(line.w - all(step));
    for item in items {
        let room = item.room(step);
        if room == 0.0 {
            continue;
        }
        let place = line.cut_left(room - GAP);
        line.cut_left(GAP);
        let place = place.centered(place.w, BUTTON);
        let id = ("about", item.icon);
        let clicked = if step < item.steps.0 {
            ui.button(id, place, item.label, Tone::Plain)
        } else {
            let response = ui.icon_button(id, place, item.icon, 15.0, false);
            ui.tip(&response, place, item.tip);
            response.clicked
        };
        if clicked {
            panel.act(item.action);
        }
    }
}

/// Says that there is a newer version, and how to get it.
fn news(ui: &mut Ui, mut rows: Rect, newer: &str, command: Option<&str>, panel: &mut Panel) {
    let look = ui.look;
    let mut line = rows.cut_top(ROW);
    let (label, tone) = match command {
        Some(_) => ("News", Tone::Plain),
        None => ("Get it", Tone::Accent),
    };
    let width = ui.button_width(label);
    let place = line.cut_right(width).centered(width, BUTTON);
    if ui.button("newer version", place, label, tone) {
        let link = format!("{PLACE}/releases/tag/v{newer}");
        panel.act(Action::OpenLink(link));
    }
    line.cut_right(GAP);
    // The same one is on the icon that leads here.
    let dot = line.cut_left(13.0);
    let at = Point::new(dot.x + 4.0, dot.center().y);
    ui.canvas.circle(at, 2.75, look.accent);
    let style = look.bold(12.5);
    let words = [format!("Version {newer} is out"), format!("{newer} is out")];
    let fits = |words: &&String| ui.canvas.measure(words, &style, f32::MAX).w <= line.w;
    let words = words.iter().find(fits).map_or(newer, String::as_str);
    ui.text(line, words, &style);
    let Some(command) = command else {
        return;
    };
    let line = rows.cut_top(ROW);
    let place = line.centered(line.w, BUTTON);
    ui.canvas.rounded(place, 9.0, look.fill);
    let mut inside = place.inset_xy(9.0, 0.0);
    let copy = inside.cut_right(18.0).centered(BUTTON, BUTTON);
    if ui.copy_button("copy the command", copy, 14.0) {
        panel.actions.push(Action::Copy(command.into()));
    }
    inside.cut_right(GAP);
    let sign = inside.cut_left(14.0).centered(14.0, 14.0);
    ui.canvas
        .icon(sign, Icon::TerminalWindow, look.icons, look.dim);
    inside.cut_left(GAP);
    ui.text(inside, command, &look.dim(11.0));
}
