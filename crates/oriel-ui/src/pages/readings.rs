//! Measurements in the form people read them.

use crate::{Id, Look, State, Ui, widgets::Series};
use oriel_core::{
    format,
    settings::{Gauge, Metric, Temperature},
    stats::{BatteryState, DiskInfo},
};
use oriel_draw::{Align, Color, Rect, TextStyle};

/// A measurement, ready to be drawn.
pub(crate) struct Reading {
    pub name: &'static str,
    pub value: String,
    /// How much of the whole it is, if there is a whole.
    pub share: Option<f32>,
    pub color: Color,
    /// Earlier values.
    pub history: Vec<f32>,
    /// The highest value that a graph of them shows.
    pub top: f32,
}

/// Reads one measurement. There is none if the computer does not have what it is about.
pub(crate) fn read(metric: Metric, state: &State, look: &Look) -> Option<Reading> {
    let settings = &state.settings.stats;
    let color = |hex: &str| Color::from_hex(hex).unwrap_or(look.accent);
    let stats = state.stats.as_ref();
    let percent = |value: f32| (format::percent(value.into()), Some(value / 100.0));
    // Before the first measurement there is a dash.
    let waiting = || (String::from("–"), Some(0.0));
    let (value, share) = match metric {
        Metric::Cpu => stats.map_or_else(waiting, |stats| percent(stats.cpu.total)),
        Metric::Memory => stats.map_or_else(waiting, |stats| percent(stats.memory.percent())),
        Metric::Disk => match stats {
            Some(stats) => percent(main_disk(&stats.disks)?.percent()),
            None => waiting(),
        },
        Metric::Network => match stats {
            Some(stats) => (
                format::rate(stats.network.rx_bps + stats.network.tx_bps),
                None,
            ),
            None => (waiting().0, None),
        },
        Metric::Gpu => match stats {
            Some(stats) => percent(stats.gpus.iter().find_map(|gpu| gpu.utilization)?),
            None => waiting(),
        },
        Metric::Battery => percent(state.battery.as_ref()?.percent),
        Metric::Temperature => match stats {
            Some(stats) => {
                let hottest = stats.temperatures.iter().map(|part| part.celsius);
                let celsius = hottest.max_by(f32::total_cmp)?;
                (
                    degrees(celsius, settings.temperature),
                    Some(celsius / 100.0),
                )
            }
            None => waiting(),
        },
        Metric::Swap => match stats {
            Some(stats) if stats.memory.swap_total == 0 => return None,
            Some(stats) => percent(stats.memory.swap_percent()),
            None => waiting(),
        },
    };
    let color = match metric {
        Metric::Cpu => color(&settings.cpu_color),
        Metric::Memory | Metric::Swap => color(&settings.memory_color),
        Metric::Disk => color(&settings.disk_color),
        Metric::Network => color(&settings.network_color),
        Metric::Gpu => color(&settings.gpu_color),
        Metric::Temperature => look.warning,
        Metric::Battery => look.good,
    };
    let share = share.map(|share: f32| share.clamp(0.0, 1.0));
    let alarming = match (metric, share) {
        (Metric::Battery, Some(share)) => {
            let charging = state.battery.as_ref().map(|battery| battery.state);
            share < 0.2 && charging != Some(BatteryState::Charging)
        }
        (_, Some(share)) => share * 100.0 > settings.warn_above,
        _ => false,
    };
    let view = state.history.view();
    let history = match metric {
        Metric::Cpu => view.cpu,
        Metric::Memory => view.memory,
        Metric::Gpu => view.gpu,
        Metric::Network => {
            let sums = view.net_rx.iter().zip(&view.net_tx);
            sums.map(|(rx, tx)| rx + tx).collect()
        }
        _ => Vec::new(),
    };
    let highest = history.iter().copied().fold(0.0, f32::max);
    let top = if metric == Metric::Network {
        // There is no whole, so the highest value takes its place.
        highest.max(10_000.0)
    } else {
        // Small shares get a closer look.
        let steps = [25.0, 50.0];
        let fits = |top: &f32| highest < top * 0.95;
        steps.into_iter().find(fits).unwrap_or(100.0)
    };
    Some(Reading {
        name: metric.label(),
        value,
        share,
        color: if alarming { look.bad } else { color },
        history,
        top,
    })
}

/// The disk that people mean by "the disk".
pub(crate) fn main_disk(disks: &[DiskInfo]) -> Option<&DiskInfo> {
    let system = disks
        .iter()
        .find(|disk| matches!(disk.mount.as_str(), "/System/Volumes/Data" | "C:\\"));
    let root = || disks.iter().find(|disk| disk.mount == "/");
    system
        .or_else(root)
        .or_else(|| disks.iter().max_by_key(|disk| disk.total))
}

/// A temperature such as `54 °C`.
pub(crate) fn degrees(celsius: f32, unit: Temperature) -> String {
    match unit {
        Temperature::Celsius => format!("{celsius:.0} °C"),
        Temperature::Fahrenheit => format!("{:.0} °F", celsius * 1.8 + 32.0),
    }
}

/// Moves to a new measurement without a hurry.
fn settle(ui: &mut Ui, id: (&str, &str), share: f32, area: Rect) -> f32 {
    ui.ease_from(Id::new(id), share, share, 0.6, area)
}

/// Draws the recent past of a measurement, or how much of the whole it is.
pub(crate) fn past(ui: &mut Ui, area: Rect, reading: &Reading, state: &State) {
    let settings = &state.settings.stats;
    if reading.history.is_empty() {
        let share = reading.share.unwrap_or(0.0);
        let share = settle(ui, ("past", reading.name), share, area);
        ui.meter(area.centered(area.w, 5.0), share, reading.color);
        return;
    }
    let id = Id::new(("top", reading.name));
    let top = ui.ease_from(id, reading.top, reading.top, 0.4, area);
    let series = Series {
        values: &reading.history,
        count: settings.history as usize,
        top,
        since: state.measured,
        style: settings.graph,
        color: reading.color,
    };
    ui.graph(area, &series);
}

/// Draws a few measurements in a narrow column.
pub(crate) fn column(ui: &mut Ui, area: Rect, metrics: &[Metric], state: &State) {
    let read = |metric: &Metric| read(*metric, state, ui.look);
    let readings: Vec<_> = metrics.iter().filter_map(read).collect();
    if readings.is_empty() {
        return;
    }
    match state.settings.stats.home_style {
        Gauge::Bars => bars(ui, area, &readings),
        Gauge::Rings => cells(ui, area, &readings, ring),
        Gauge::Numbers => cells(ui, area, &readings, number),
        Gauge::Graphs => graphs(ui, area, &readings, state),
    }
}

/// As many rows as fit, in the middle of an area.
fn rows(area: Rect, count: usize, least: f32, most: f32) -> impl Iterator<Item = Rect> {
    let count = count.min((area.h / least) as usize).max(1);
    let height = (area.h / count as f32).min(most);
    area.centered(area.w, height * count as f32)
        .rows(count, 0.0)
}

/// The name at the left and the value at the right.
fn caption(ui: &mut Ui, area: Rect, reading: &Reading) {
    let look = ui.look;
    ui.text(
        area,
        &reading.value,
        &look.bold(11.5).digits().align(Align::Right),
    );
    ui.text(area, reading.name, &look.dim(11.5));
}

fn bars(ui: &mut Ui, area: Rect, readings: &[Reading]) {
    for (row, reading) in rows(area, readings.len(), 24.0, 37.0).zip(readings) {
        let mut row = row.centered(row.w, 24.0);
        caption(ui, row.cut_top(16.0), reading);
        row.cut_top(3.0);
        if let Some(share) = reading.share {
            let share = settle(ui, ("bar", reading.name), share, row);
            ui.meter(row.cut_top(5.0), share, reading.color);
        }
    }
}

/// Puts readings side by side, two in a row if there are several.
fn cells(ui: &mut Ui, area: Rect, readings: &[Reading], draw: fn(&mut Ui, Rect, &Reading)) {
    let columns = if readings.len() > 1 { 2 } else { 1 };
    let lines = rows(area, readings.len().div_ceil(columns), 40.0, 60.0);
    for (line, pair) in lines.zip(readings.chunks(columns)) {
        for (cell, reading) in line.columns(pair.len(), 6.0).zip(pair) {
            draw(ui, cell, reading);
        }
    }
}

fn ring(ui: &mut Ui, area: Rect, reading: &Reading) {
    let look = ui.look;
    let side = area.w.min(area.h - 4.0);
    let place = area.centered(side, side);
    if let Some(share) = reading.share {
        let share = settle(ui, ("ring", reading.name), share, place);
        ui.ring(place, 4.5, share, reading.color);
    }
    let middle = place.center();
    let line = |y: f32, h: f32| Rect::new(place.x + 5.0, middle.y + y, side - 10.0, h);
    let value = reading.value.replace(' ', "");
    ui.text(
        line(-10.0, 12.0),
        &value,
        &look.bold(10.5).digits().align(Align::Center),
    );
    ui.text(
        line(1.0, 9.0),
        reading.name,
        &look.dim(7.5).align(Align::Center),
    );
}

fn number(ui: &mut Ui, area: Rect, reading: &Reading) {
    let look = ui.look;
    let mut area = area.centered(area.w, 38.0);
    let style = TextStyle {
        color: reading.color,
        ..look.bold(18.0)
    };
    ui.text(area.cut_top(24.0), &reading.value, &style.digits());
    ui.text(area, reading.name, &look.dim(10.5));
}

fn graphs(ui: &mut Ui, area: Rect, readings: &[Reading], state: &State) {
    for (row, reading) in rows(area, readings.len(), 26.0, 48.0).zip(readings) {
        let mut row = row.inset_xy(0.0, 2.0);
        caption(ui, row.cut_top(15.0), reading);
        row.cut_top(1.0);
        past(ui, row, reading, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::{
        settings::{Appearance, Settings},
        stats::{BatteryInfo, CpuSample, StatsSnapshot},
    };
    use oriel_draw::Size;

    fn state() -> State {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        State::new(Settings::default(), screen)
    }

    fn look() -> Look {
        Look::new(&Appearance::default(), None, false)
    }

    fn disk(mount: &str, total: u64) -> DiskInfo {
        DiskInfo {
            mount: mount.into(),
            total,
            available: total / 4,
            ..DiskInfo::default()
        }
    }

    #[test]
    fn a_dash_is_shown_until_something_is_measured() {
        let reading = read(Metric::Cpu, &state(), &look()).unwrap();
        assert_eq!((reading.value.as_str(), reading.share), ("–", Some(0.0)));
        assert!(
            read(Metric::Battery, &state(), &look()).is_none(),
            "there is no battery"
        );
    }

    #[test]
    fn high_values_are_alarming_and_low_batteries_too() {
        let (mut state, look) = (state(), look());
        let cpu = |total| StatsSnapshot {
            cpu: CpuSample {
                total,
                ..CpuSample::default()
            },
            ..StatsSnapshot::default()
        };
        state.stats = Some(cpu(30.0));
        assert_eq!(
            read(Metric::Cpu, &state, &look).unwrap().color.to_hex(),
            "#ff9f0a"
        );
        state.stats = Some(cpu(97.0));
        assert_eq!(read(Metric::Cpu, &state, &look).unwrap().color, look.bad);
        let battery = |percent, state| BatteryInfo {
            percent,
            state,
            ..BatteryInfo::default()
        };
        state.battery = Some(battery(12.0, BatteryState::Discharging));
        assert_eq!(
            read(Metric::Battery, &state, &look).unwrap().color,
            look.bad
        );
        state.battery = Some(battery(12.0, BatteryState::Charging));
        assert_eq!(
            read(Metric::Battery, &state, &look).unwrap().color,
            look.good
        );
    }

    #[test]
    fn graphs_look_closer_at_small_shares() {
        let (mut state, look) = (state(), look());
        for (total, top) in [(12.0, 25.0), (40.0, 50.0), (49.0, 100.0), (3.0, 100.0)] {
            let mut stats = StatsSnapshot::default();
            stats.cpu.total = total;
            state.history.push(&stats);
            assert_eq!(read(Metric::Cpu, &state, &look).unwrap().top, top);
        }
    }

    #[test]
    fn the_disk_is_the_one_with_the_system() {
        let mac = [
            disk("/", 10),
            disk("/System/Volumes/Data", 900),
            disk("/Volumes/Big", 9000),
        ];
        assert_eq!(main_disk(&mac).unwrap().total, 900);
        let linux = [disk("/boot", 1), disk("/", 500), disk("/home", 800)];
        assert_eq!(main_disk(&linux).unwrap().total, 500);
        assert_eq!(
            main_disk(&[disk("D:\\", 5), disk("E:\\", 7)])
                .unwrap()
                .total,
            7
        );
        assert!(main_disk(&[]).is_none());
    }

    #[test]
    fn temperatures_are_in_the_unit_people_chose() {
        assert_eq!(degrees(54.4, Temperature::Celsius), "54 °C");
        assert_eq!(degrees(100.0, Temperature::Fahrenheit), "212 °F");
    }

    #[test]
    fn every_style_draws_something() {
        let mut state = state();
        state.stats = Some(StatsSnapshot::default());
        for style in Gauge::ALL {
            state.settings.stats.home_style = *style;
            let mut bench = Bench::new(116, 112);
            let area = Rect::new(0.0, 0.0, 116.0, 112.0);
            bench.paint(|ui| column(ui, area, Metric::ALL, &state));
            let drawn = bench
                .target
                .pixels()
                .iter()
                .filter(|pixel| **pixel != 0)
                .count();
            assert!(drawn > 300, "{style:?} covers {drawn} pixels");
        }
    }
}
