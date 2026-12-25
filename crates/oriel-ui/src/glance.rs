//! Small things that people can put on the closed shape: the time, a measurement.

use crate::{Look, State, Ui, header, pages::idle, pages::readings};
use oriel_core::{
    calendar::{day_name, month_name},
    settings::{Glance, Metric},
};
use oriel_draw::{Align, Color, Fonts, Icon, Rect, TextStyle};

/// Space between two of them.
const GAP: f32 = 9.0;
/// Width of an icon, and the space behind it.
const ICON: f32 = 13.0;
const BEHIND: f32 = 4.0;
const BATTERY: f32 = 27.0;

/// One of them, as it is shown now.
#[derive(Debug, PartialEq)]
struct Item {
    what: Glance,
    icon: Option<(Icon, Color)>,
    text: String,
    width: f32,
}

/// What there is at both sides of the closed shape.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Glances {
    left: Vec<Item>,
    right: Vec<Item>,
}

impl Glances {
    /// Reads what the settings ask for.
    pub fn new(state: &State, look: &Look, fonts: &mut Fonts) -> Self {
        let panel = &state.settings.panel;
        let mut side = |chosen: &[Glance]| {
            let items = chosen.iter();
            items
                .filter_map(|what| item(*what, state, look, fonts))
                .collect()
        };
        Self {
            left: side(&panel.closed_left),
            right: side(&panel.closed_right),
        }
    }

    /// Whether they say no more than any clock does.
    pub fn is_clock(&self) -> bool {
        let mut items = self.left.iter().chain(&self.right);
        items.all(|item| matches!(item.what, Glance::Time | Glance::Date))
    }

    /// The width of what is at the left and at the right, with a space behind each.
    pub fn sides(&self) -> (f32, f32) {
        let width = |items: &[Item]| items.iter().map(|item| item.width + GAP).sum();
        (width(&self.left), width(&self.right))
    }

    /// Draws what is at the left, and takes its room away from `row`.
    pub fn draw_left(&self, ui: &mut Ui, row: &mut Rect, state: &State) {
        for item in &self.left {
            draw(ui, row.cut_left(item.width), item, state, Align::Left);
            row.cut_left(GAP);
        }
    }

    /// Draws what is at the right. The last one is at the end.
    pub fn draw_right(&self, ui: &mut Ui, row: &mut Rect, state: &State) {
        for item in self.right.iter().rev() {
            draw(ui, row.cut_right(item.width), item, state, Align::Right);
            row.cut_right(GAP);
        }
    }

    /// When something else is to be shown, as far as that depends on the time.
    pub fn due(&self, state: &State, now: f64) -> Option<f64> {
        let mut items = self.left.iter().chain(&self.right);
        let by_time = |what| matches!(what, Glance::Time | Glance::Date | Glance::Event);
        let left = 60.0 - f64::from(state.time.second());
        let left = left - f64::from(state.time.subsec_nanosecond()) / 1e9;
        items
            .any(|item| by_time(item.what))
            .then_some(now + left + 0.001)
    }
}

fn style(look: &Look, what: Glance) -> TextStyle {
    match what {
        Glance::Date => look.dim(11.5),
        _ => look.bold(11.5).digits(),
    }
}

/// Reads one of them. There is none if there is nothing to say.
fn item(what: Glance, state: &State, look: &Look, fonts: &mut Fonts) -> Option<Item> {
    let mut widest = "";
    let (icon, text) = match what {
        Glance::Time => (None, state.clock()),
        Glance::Date => {
            let day = state.time.date();
            let weekday = &day_name(day.weekday())[..3];
            let month = &month_name(day.month())[..3];
            let day = state.region().day(day.day(), month);
            (None, format!("{weekday} {day}"))
        }
        Glance::Event => {
            let events = idle::coming(state);
            let next = events.iter().find(|event| event.start > state.time)?;
            let color = next.color.map(|[r, g, b]| Color::rgb(r, g, b));
            let color = color.map_or(look.accent, |color| look.visible(color));
            let minutes = (next.start.duration_since(state.time).as_secs() + 59) / 60;
            let text = if minutes > 60 {
                state.clock_at(next.start)
            } else {
                format!("{minutes} min")
            };
            (Some((Icon::CalendarBlank, color)), text)
        }
        Glance::Battery => {
            state.battery.as_ref()?;
            return Some(Item {
                what,
                icon: None,
                text: String::new(),
                width: BATTERY,
            });
        }
        _ => {
            let stats = &state.settings.stats;
            let metric = what.metric().filter(|_| stats.enabled)?;
            let reading = readings::read(metric, state, look)?;
            // The shape should not change its size with every measurement.
            widest = match metric {
                Metric::Network | Metric::DiskSpeed => "999 KB/s",
                Metric::Load => "9.99",
                Metric::Power => "99.9 W",
                _ => "99%",
            };
            // There is only room for one of both ways, and the icon says what it is about.
            let value = reading.value.trim_start_matches("↓ ");
            let value = value.trim_start_matches("R ").to_owned();
            (Some((reading.icon, reading.color)), value)
        }
    };
    let style = style(look, what);
    let mut width = |text: &str| fonts.measure(text, &style, 200.0, 2.0).w.ceil();
    let width = width(&text).max(width(widest));
    let width = width + icon.map_or(0.0, |_| ICON + BEHIND);
    Some(Item {
        what,
        icon,
        text,
        width,
    })
}

fn draw(ui: &mut Ui, mut area: Rect, item: &Item, state: &State, align: Align) {
    let look = ui.look;
    if item.what == Glance::Battery {
        if let Some(battery) = &state.battery {
            header::battery(ui, area.centered(BATTERY, 13.0), battery);
        }
        return;
    }
    if let Some((icon, color)) = item.icon {
        let place = area.cut_left(ICON).centered(ICON, ICON);
        ui.canvas.icon(place, icon, look.icons, color);
        area.cut_left(BEHIND);
    }
    let style = style(look, item.what).align(align);
    let place = area.shifted(0.0, -0.25);
    let words = || match item.what.metric() {
        Some(metric) => format!("{} {}", metric.label(), item.text),
        None if item.what == Glance::Event => format!("Next event: {}", item.text),
        None => item.text.clone(),
    };
    ui.says(place, words, |ui| ui.text(place, &item.text, &style));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Screen;
    use jiff::civil::date;
    use oriel_core::{
        settings::{Clock, Settings},
        stats::{BatteryInfo, Flow, StatsSnapshot},
    };
    use oriel_draw::Size;

    fn state(left: &[Glance]) -> State {
        let screen = Screen {
            size: Size { w: 900.0, h: 600.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.settings.general.clock = Clock::TwentyFour;
        state.settings.panel.closed_left = left.to_vec();
        state.time = date(2026, 9, 4).at(9, 5, 40, 0);
        state
    }

    fn read(state: &State) -> Glances {
        let look = Look::new(&state.settings.appearance, None, state.wishes);
        Glances::new(state, &look, &mut Fonts::default())
    }

    fn texts(state: &State) -> Vec<String> {
        let items = read(state).left.into_iter();
        items.map(|item| item.text).collect()
    }

    #[test]
    fn the_time_is_right_until_the_minute_is_over() {
        let clock = state(&[Glance::Time, Glance::Date]);
        assert_eq!(texts(&clock), ["9:05", "Fri 4 Sep"]);
        let due = read(&clock).due(&clock, 100.0).unwrap();
        assert!((120.0..120.1).contains(&due), "{due}");
        let mut american = clock;
        american.system_region.month_first = true;
        assert_eq!(texts(&american)[1], "Fri Sep 4");
        let processor = state(&[Glance::Cpu]);
        assert_eq!(read(&processor).due(&processor, 100.0), None);
    }

    #[test]
    fn a_clock_is_no_reason_to_be_there() {
        let mut state = state(&[Glance::Time, Glance::Date]);
        assert!(read(&state).is_clock());
        state.battery = Some(BatteryInfo::default());
        state.settings.panel.closed_right = vec![Glance::Battery];
        assert!(!read(&state).is_clock());
    }

    #[test]
    fn what_is_not_there_takes_no_room() {
        let mut state = state(&[Glance::Battery, Glance::Event, Glance::Gpu]);
        state.stats = Some(StatsSnapshot::default());
        assert_eq!(read(&state).sides(), (0.0, 0.0));
        state.battery = Some(BatteryInfo::default());
        assert_eq!(read(&state).sides().0, BATTERY + GAP);
    }

    #[test]
    fn a_measurement_does_not_change_the_width() {
        let mut state = state(&[Glance::Cpu]);
        let mut width = |total| {
            let mut stats = StatsSnapshot::default();
            stats.cpu.total = total;
            state.stats = Some(stats);
            read(&state).sides().0
        };
        assert_eq!(width(3.0), width(47.0));
        state.stats.as_mut().unwrap().drives = Some(Flow::default());
        state.settings.panel.closed_left = vec![Glance::DiskSpeed];
        assert_eq!(texts(&state), ["0 B/s"]);
        state.settings.stats.enabled = false;
        assert_eq!(read(&state).sides(), (0.0, 0.0));
    }
}
