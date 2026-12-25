//! Measurements in the form people read them.

use crate::{Look, State, Ui};
use oriel_core::{
    format,
    settings::{Metric, Temperature},
    stats::{BatteryState, DiskInfo},
};
use oriel_draw::{Align, Color, Rect};

/// A measurement, ready to be drawn.
pub(crate) struct Reading {
    pub name: &'static str,
    pub value: String,
    /// How much of the whole it is, if there is a whole.
    pub share: Option<f32>,
    pub color: Color,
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
    Some(Reading {
        name: metric.label(),
        value,
        share,
        color: if alarming { look.bad } else { color },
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

/// Draws a few measurements in a narrow column.
pub(crate) fn column(ui: &mut Ui, area: Rect, metrics: &[Metric], state: &State) {
    let read = |metric: &Metric| read(*metric, state, ui.look);
    let readings: Vec<_> = metrics.iter().filter_map(read).collect();
    if readings.is_empty() {
        return;
    }
    bars(ui, area, &readings);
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
            let share = ui.ease(crate::Id::new(("bar", reading.name)), share, row);
            ui.meter(row.cut_top(5.0), share, reading.color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Screen;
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
}
