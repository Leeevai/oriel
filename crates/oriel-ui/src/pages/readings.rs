//! Measurements in the form people read them.

use crate::{Id, Look, State, Ui, widgets::Series};
use jiff::SignedDuration;
use oriel_core::{
    calendar::month_name,
    format,
    settings::{Gauge, Graph, Metric, Temperature},
    stats::{BatteryState, DiskInfo},
};
use oriel_draw::{Align, Color, Icon, Rect, TextStyle};
use std::{f32::consts::PI, hash::Hash};

/// A measurement, ready to be drawn.
pub(crate) struct Reading<'a> {
    pub name: String,
    pub icon: Icon,
    pub value: String,
    /// What the value is about, in a few words. It may be empty.
    pub detail: String,
    /// The same for every part, such as the cores of a processor.
    pub parts: Vec<f32>,
    /// How much of the whole it is, if there is a whole.
    pub share: Option<f32>,
    pub color: Color,
    /// Earlier values.
    pub history: &'a [f32],
    /// What goes the other way, such as what is sent.
    pub opposite: &'a [f32],
    /// The highest value that a graph of them shows.
    pub top: f32,
}

/// Reads several measurements. Every disk is one of its own.
pub(crate) fn all<'a>(metrics: &[Metric], state: &'a State, look: &Look) -> Vec<Reading<'a>> {
    let disks = state.stats.as_ref().map_or(&[][..], |stats| &stats.disks);
    let mut found = Vec::new();
    for metric in metrics {
        let Some(reading) = read(*metric, state, look) else {
            continue;
        };
        if *metric != Metric::Disk || disks.len() < 2 {
            found.push(reading);
            continue;
        }
        found.extend(disks.iter().map(|disk| Reading {
            name: if disk.name.is_empty() {
                disk.mount.clone()
            } else {
                disk.name.clone()
            },
            icon: reading.icon,
            value: format::percent(disk.percent().into()),
            detail: free(disk, state),
            parts: Vec::new(),
            share: Some(disk.percent() / 100.0),
            color: reading.color,
            history: &[],
            opposite: &[],
            top: 1.0,
        }));
    }
    found
}

/// Reads one measurement. There is none if the computer does not have what it is about.
pub(crate) fn read<'a>(metric: Metric, state: &'a State, look: &Look) -> Option<Reading<'a>> {
    let settings = &state.settings.stats;
    let color = |hex: &str| Color::from_hex(hex).unwrap_or(look.accent);
    let stats = state.stats.as_ref();
    let percent = |value: f32| (format::percent(value.into()), Some(value / 100.0));
    let region = state.region();
    let rate = |rate: f64| format::rate(rate, region);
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
            Some(stats) => (format!("↓ {}", rate(stats.network.incoming)), None),
            None => (waiting().0, None),
        },
        Metric::Traffic => match stats {
            Some(stats) => {
                let incoming = format::file_size(stats.traffic.incoming as u64, region);
                (format!("↓ {incoming}"), None)
            }
            None => (waiting().0, None),
        },
        Metric::Address => match stats {
            Some(stats) => (stats.address.clone()?, None),
            None => (waiting().0, None),
        },
        Metric::Uptime => match stats {
            Some(stats) => (format::days(stats.uptime), None),
            None => (waiting().0, None),
        },
        Metric::DiskSpeed => match stats {
            Some(stats) => (format!("R {}", rate(stats.drives?.incoming)), None),
            None => (waiting().0, None),
        },
        Metric::Gpu => match stats {
            Some(stats) => percent(stats.gpus.first()?.utilization),
            None => waiting(),
        },
        Metric::Battery => percent(state.battery.as_ref()?.percent),
        Metric::Power => {
            let power = format!("{:.1} W", state.battery.as_ref()?.power?);
            (region.plain(&power), None)
        }
        Metric::Health => percent(state.battery.as_ref()?.health?),
        Metric::Temperature => match stats {
            Some(stats) => {
                let celsius = stats.temperature?;
                (
                    degrees(celsius, settings.temperature),
                    Some(celsius / 100.0),
                )
            }
            None => waiting(),
        },
        Metric::Load => match stats {
            Some(stats) => {
                let load = format!("{:.2}", stats.load?[0]);
                (region.plain(&load), stats.busy())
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
        Metric::Cpu | Metric::Load => color(&settings.cpu_color),
        Metric::Memory | Metric::Swap => color(&settings.memory_color),
        Metric::Disk | Metric::DiskSpeed => color(&settings.disk_color),
        Metric::Network | Metric::Traffic | Metric::Address => color(&settings.network_color),
        Metric::Gpu => color(&settings.gpu_color),
        Metric::Temperature => look.warning,
        Metric::Battery | Metric::Power | Metric::Health => look.good,
        Metric::Uptime => look.accent,
    };
    let share = share.map(|share: f32| share.clamp(0.0, 1.0));
    let alarming = match (metric, share) {
        (Metric::Battery, Some(share)) => {
            let battery = state.battery.as_ref();
            share < 0.2 && battery.and_then(|it| it.state.plugged_in()) != Some(true)
        }
        // Batteries are worn out when they hold so little.
        (Metric::Health, Some(share)) => share < 0.8,
        (_, Some(share)) => share * 100.0 > settings.warn_above,
        _ => false,
    };
    let track = state.history.of(metric);
    let (history, opposite) = (&track.values, &track.opposite);
    let highest = history.iter().chain(opposite).copied().fold(0.0, f32::max);
    let top = match metric {
        // There is no whole, so the highest value takes its place. Drives always do a little.
        Metric::Network => highest.max(10_000.0),
        Metric::DiskSpeed => highest.max(1_000_000.0),
        _ => {
            // Small shares get a closer look.
            let steps = [25.0, 50.0];
            let fits = |top: &f32| highest < top * 0.95;
            steps.into_iter().find(fits).unwrap_or(100.0)
        }
    };
    let parts = match (metric, stats) {
        (Metric::Cpu, Some(stats)) => stats.cpu.per_core.iter().map(|part| part / 100.0).collect(),
        _ => Vec::new(),
    };
    Some(Reading {
        name: metric.label().into(),
        icon: icon(metric),
        value,
        detail: detail(metric, state).unwrap_or_default(),
        parts,
        share,
        color: if alarming { look.bad } else { color },
        history,
        opposite,
        top,
    })
}

fn icon(metric: Metric) -> Icon {
    match metric {
        Metric::Cpu => Icon::Cpu,
        Metric::Memory => Icon::Memory,
        Metric::Disk => Icon::HardDrive,
        Metric::DiskSpeed => Icon::HardDrives,
        Metric::Network => Icon::ArrowsDownUp,
        Metric::Gpu => Icon::GraphicsCard,
        Metric::Battery => Icon::BatteryHigh,
        Metric::Power => Icon::Lightning,
        Metric::Health => Icon::Heartbeat,
        Metric::Temperature => Icon::ThermometerSimple,
        Metric::Load => Icon::Gauge,
        Metric::Swap => Icon::Swap,
        Metric::Traffic => Icon::Globe,
        Metric::Address => Icon::ShareNetwork,
        Metric::Uptime => Icon::Clock,
    }
}

/// What there is to say besides the value.
fn detail(metric: Metric, state: &State) -> Option<String> {
    let region = state.region();
    let of = |used, total| {
        let [used, total] = [used, total].map(|count| format::bytes(count, region));
        // One unit is enough if both have the same.
        let unit = total.rsplit(' ').next().unwrap_or_default();
        let used = used.strip_suffix(unit).map_or(used.as_str(), str::trim_end);
        format!("{used} of {total}")
    };
    if metric == Metric::Battery {
        let battery = state.battery.as_ref()?;
        let left = |time: Option<u64>| time.map(format::span);
        return Some(match battery.state {
            BatteryState::Full => String::from("Full"),
            BatteryState::Waiting => String::from("Plugged in"),
            BatteryState::Charging => match left(battery.time_to_full) {
                Some(left) => format!("Full in {left}"),
                None => String::from("Charging"),
            },
            BatteryState::Discharging | BatteryState::Empty => match left(battery.time_to_empty) {
                Some(left) => format!("{left} left"),
                None => String::from("On battery"),
            },
            BatteryState::Unknown => return None,
        });
    }
    match metric {
        Metric::Power => {
            let words = match state.battery.as_ref()?.state {
                BatteryState::Charging => "To the battery",
                BatteryState::Discharging => "From the battery",
                _ => return None,
            };
            return Some(words.into());
        }
        Metric::Health => {
            let cycles = state.battery.as_ref()?.cycles?;
            return Some(format!("{cycles} cycles"));
        }
        _ => {}
    }
    let stats = state.stats.as_ref()?;
    let memory = &stats.memory;
    Some(match metric {
        Metric::Cpu => match stats.cpu.per_core.len() {
            0 => return None,
            1 => String::from("1 core"),
            count => format!("{count} cores"),
        },
        Metric::Memory => of(memory.used, memory.total),
        Metric::Swap => of(memory.swap_used, memory.swap_total),
        Metric::Disk => free(main_disk(&stats.disks)?, state),
        Metric::Network => format!("↑ {}", format::rate(stats.network.outgoing, region)),
        Metric::DiskSpeed => format!("W {}", format::rate(stats.drives?.outgoing, region)),
        Metric::Traffic => {
            let outgoing = format::file_size(stats.traffic.outgoing as u64, region);
            format!("↑ {outgoing}")
        }
        Metric::Uptime => {
            let uptime = SignedDuration::from_secs(stats.uptime as i64);
            let start = state.time.saturating_sub(uptime);
            let day = start.date();
            if day == state.time.date() {
                format!("Since {}", state.clock_at(start))
            } else {
                let month = &month_name(day.month())[..3];
                format!("Since {}", region.day(day.day(), month))
            }
        }
        Metric::Gpu => {
            let gpu = stats.gpus.first()?;
            match gpu.memory_used {
                Some(used) => format!("{} in use", format::bytes(used, region)),
                None => gpu.name.clone(),
            }
        }
        Metric::Temperature => String::from("Hottest part"),
        Metric::Load => {
            let [_, five, fifteen] = stats.load?;
            region.plain(&format!("{five:.1} and {fifteen:.1} before"))
        }
        Metric::Address | Metric::Battery | Metric::Power | Metric::Health => return None,
    })
}

fn free(disk: &DiskInfo, state: &State) -> String {
    let left = format::file_size(disk.available, state.region());
    format!("{left} free")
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

/// Moves to a new measurement without a hurry. What shows it is `length` long.
pub(crate) fn settle(ui: &mut Ui, id: impl Hash, share: f32, area: Rect, length: f32) -> f32 {
    ui.ease_along(Id::new(id), share, share, 0.6, area, length)
}

/// Draws the recent past of a measurement, or how much of the whole it is.
pub(crate) fn past(ui: &mut Ui, area: Rect, reading: &Reading, state: &State) {
    let settings = &state.settings.stats;
    if reading.history.is_empty() {
        let Some(share) = reading.share else {
            return;
        };
        let share = settle(ui, ("past", &reading.name), share, area, area.w);
        ui.meter(area.centered(area.w, 5.0), share, reading.color);
        return;
    }
    let id = Id::new(("top", &reading.name));
    let top = ui.ease_from(id, reading.top, reading.top, 0.4, area);
    let series = Series {
        values: reading.history,
        count: settings.history as usize,
        top,
        since: state.measured,
        style: settings.graph,
        color: reading.color,
    };
    if matches!(settings.graph, Graph::Area | Graph::Line) {
        let opposite = Series {
            values: reading.opposite,
            style: Graph::Line,
            color: reading.color.faded(0.45),
            ..series
        };
        ui.graph(area, &opposite);
    }
    ui.graph(area, &series);
}

/// Draws a few measurements in a narrow column.
pub(crate) fn column(ui: &mut Ui, area: Rect, metrics: &[Metric], state: &State) {
    let read = |metric: &Metric| read(*metric, state, ui.look);
    let readings: Vec<_> = metrics.iter().filter_map(read).collect();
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
    let value = look.bold(11.5).digits().align(Align::Right);
    ui.together(area, |ui| {
        ui.later(|ui| ui.text(area, &reading.value, &value));
        ui.text(area, &reading.name, &look.dim(11.5));
    });
}

fn bars(ui: &mut Ui, area: Rect, readings: &[Reading]) {
    for (row, reading) in rows(area, readings.len(), 24.0, 37.0).zip(readings) {
        let mut row = row.centered(row.w, 24.0);
        caption(ui, row.cut_top(16.0), reading);
        row.cut_top(3.0);
        if let Some(share) = reading.share {
            let share = settle(ui, ("bar", &reading.name), share, row, row.w);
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
    let share = reading.share.unwrap_or(0.0);
    let share = settle(ui, ("ring", &reading.name), share, place, PI * side);
    ui.ring(place, 4.5, share, reading.color);
    let middle = place.center();
    let line = |y: f32, h: f32| Rect::new(place.x + 4.0, middle.y + y, side - 8.0, h);
    let (value, below) = in_ring(reading);
    ui.text(
        line(-10.0, 12.0),
        &value,
        &look.bold(10.5).digits().align(Align::Center),
    );
    ui.text(line(1.0, 9.0), &below, &look.dim(7.5).align(Align::Center));
}

/// What stands in the middle of a ring: the value, and what it is. A value without
/// a whole has a longer unit, which goes to the second line.
fn in_ring(reading: &Reading) -> (String, String) {
    let whole = || (reading.value.replace(' ', ""), reading.name.clone());
    if reading.share.is_some() {
        return whole();
    }
    match reading.value.rsplit_once(' ') {
        Some((number, unit)) => (number.replace(' ', ""), unit.into()),
        None => whole(),
    }
}

fn number(ui: &mut Ui, area: Rect, reading: &Reading) {
    let look = ui.look;
    let mut area = area.centered(area.w, 38.0);
    let style = TextStyle {
        color: ui.legible(reading.color, area, Color::TRANSPARENT),
        ..look.bold(18.0)
    };
    ui.text(area.cut_top(24.0), &reading.value, &style.digits());
    ui.text(area, &reading.name, &look.dim(10.5));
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
    use crate::{Screen, Wishes, bench::Bench};
    use oriel_core::{
        settings::{Appearance, Settings},
        stats::{BatteryInfo, CpuSample, Flow, GpuSample, StatsSnapshot},
    };
    use oriel_draw::Size;

    /// How much more a MB is than a KB, in the file manager and here.
    const STEP: f64 = if cfg!(windows) { 1024.0 } else { 1000.0 };

    fn state() -> State {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        State::new(Settings::default(), screen)
    }

    fn look() -> Look {
        Look::new(&Appearance::default(), None, Wishes::default())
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
        let (state, look) = (state(), look());
        let reading = read(Metric::Cpu, &state, &look).unwrap();
        assert_eq!((reading.value.as_str(), reading.share), ("–", Some(0.0)));
        let battery = read(Metric::Battery, &state, &look);
        assert!(battery.is_none(), "there is none");
    }

    #[test]
    fn details_say_what_a_value_is_about() {
        let (mut state, look) = (state(), look());
        assert_eq!(read(Metric::Memory, &state, &look).unwrap().detail, "");
        let mut stats = StatsSnapshot::default();
        stats.cpu.per_core = vec![1.0; 8];
        stats.load = Some([1.0, 2.25, 0.5]);
        stats.memory.used = 12 << 30;
        stats.memory.total = 16 << 30;
        stats.memory.swap_used = 512 << 20;
        stats.memory.swap_total = 2 << 30;
        state.stats = Some(stats);
        state.battery = Some(BatteryInfo {
            state: BatteryState::Discharging,
            time_to_empty: Some(5400),
            ..BatteryInfo::default()
        });
        let gpu = |memory_used| GpuSample {
            name: "Apple M4".into(),
            memory_used,
            ..GpuSample::default()
        };
        let detail = |state: &State| read(Metric::Gpu, state, &look).unwrap().detail;
        for (memory, text) in [(None, "Apple M4"), (Some(3 << 29), "1.5 GB in use")] {
            state.stats.as_mut().unwrap().gpus = vec![gpu(memory)];
            assert_eq!(detail(&state), text);
        }
        for (metric, detail) in [
            (Metric::Cpu, "8 cores"),
            (Metric::Memory, "12 of 16 GB"),
            (Metric::Swap, "512 MB of 2 GB"),
            (Metric::Battery, "1 h 30 min left"),
            (Metric::Load, "2.2 and 0.5 before"),
        ] {
            assert_eq!(read(metric, &state, &look).unwrap().detail, detail);
        }
        state.system_region.decimal = ',';
        let load = read(Metric::Load, &state, &look).unwrap();
        assert_eq!(
            (&*load.value, &*load.detail),
            ("1,00", "2,2 and 0,5 before")
        );
    }

    #[test]
    fn batteries_say_more_than_how_full_they_are() {
        let (mut state, look) = (state(), look());
        state.battery = Some(BatteryInfo::default());
        assert!(read(Metric::Power, &state, &look).is_none(), "nobody knows");
        assert!(read(Metric::Health, &state, &look).is_none());
        state.battery = Some(BatteryInfo {
            state: BatteryState::Discharging,
            health: Some(91.6),
            cycles: Some(312),
            power: Some(7.25),
            ..BatteryInfo::default()
        });
        let power = read(Metric::Power, &state, &look).unwrap();
        assert_eq!(
            (&*power.value, &*power.detail),
            ("7.2 W", "From the battery")
        );
        let health = read(Metric::Health, &state, &look).unwrap();
        assert_eq!((&*health.value, &*health.detail), ("92%", "312 cycles"));
        assert_eq!(health.color, look.good, "much of it is a good thing");
        state.battery.as_mut().unwrap().health = Some(71.0);
        let health = read(Metric::Health, &state, &look).unwrap();
        assert_eq!(health.color, look.bad);
    }

    #[test]
    fn traffic_is_counted_since_the_start() {
        let (mut state, look) = (state(), look());
        state.stats = Some(StatsSnapshot {
            traffic: Flow {
                incoming: 21.5 * STEP.powi(3),
                outgoing: 12.0 * STEP.powi(2),
            },
            ..StatsSnapshot::default()
        });
        let traffic = read(Metric::Traffic, &state, &look).unwrap();
        assert_eq!(
            (&*traffic.value, &*traffic.detail),
            ("↓ 21.5 GB", "↑ 12 MB")
        );
    }

    #[test]
    fn the_start_is_a_time_today_or_a_day() {
        let (mut state, look) = (state(), look());
        // 22 December 2026, 14:30.
        state.set_time(1_797_949_800_000, 0);
        for (uptime, value, detail) in [
            (3 * 3600, "3 h", "Since 11:30"),
            (15 * 3600, "15 h", "Since 21 Dec"),
            (24 * 24 * 3600 + 7200, "24 d 2 h", "Since 28 Nov"),
        ] {
            state.stats = Some(StatsSnapshot {
                uptime,
                ..StatsSnapshot::default()
            });
            let reading = read(Metric::Uptime, &state, &look).unwrap();
            assert_eq!((&*reading.value, &*reading.detail), (value, detail));
        }
    }

    #[test]
    fn drives_have_letters_for_reading_and_writing() {
        let (mut state, look) = (state(), look());
        state.stats = Some(StatsSnapshot::default());
        let drives = read(Metric::DiskSpeed, &state, &look);
        assert!(drives.is_none(), "nobody knows");
        state.stats = Some(StatsSnapshot {
            drives: Some(Flow {
                incoming: 2.5 * STEP.powi(2),
                outgoing: 300.0,
            }),
            ..StatsSnapshot::default()
        });
        let drives = read(Metric::DiskSpeed, &state, &look).unwrap();
        assert_eq!(
            (&*drives.value, &*drives.detail),
            ("R 2.5 MB/s", "W 300 B/s")
        );
        assert_eq!(drives.top, 1_000_000.0, "a few files are not much");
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
        let orange = Color::rgb(0xff, 0x9f, 0x0a);
        assert_eq!(read(Metric::Cpu, &state, &look).unwrap().color, orange);
        state.stats = Some(cpu(97.0));
        assert_eq!(read(Metric::Cpu, &state, &look).unwrap().color, look.bad);
        let battery = |percent, state| BatteryInfo {
            percent,
            state,
            ..BatteryInfo::default()
        };
        for (now, color, words) in [
            (BatteryState::Discharging, look.bad, "On battery"),
            (BatteryState::Charging, look.good, "Charging"),
            (BatteryState::Waiting, look.good, "Plugged in"),
        ] {
            state.battery = Some(battery(12.0, now));
            let reading = read(Metric::Battery, &state, &look).unwrap();
            assert_eq!((reading.color, &*reading.detail), (color, words));
        }
    }

    #[test]
    fn several_disks_are_told_apart_by_their_names() {
        let (mut state, look) = (state(), look());
        let mut stats = StatsSnapshot {
            disks: vec![disk("/", 1000)],
            ..StatsSnapshot::default()
        };
        state.stats = Some(stats.clone());
        let names = |state: &State| -> Vec<_> {
            let found = all(&[Metric::Disk, Metric::Cpu], state, &look);
            found.into_iter().map(|reading| reading.name).collect()
        };
        assert_eq!(names(&state), ["Disk", "CPU"]);
        let named = DiskInfo {
            name: "Backup".into(),
            ..disk("/Volumes/Backup", 4000)
        };
        stats.disks.push(named);
        state.stats = Some(stats);
        assert_eq!(names(&state), ["/", "Backup", "CPU"]);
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
    fn long_units_go_below_the_number_in_a_ring() {
        let (mut state, look) = (state(), look());
        let mut stats = StatsSnapshot::default();
        stats.network.incoming = 5.7 * STEP;
        state.stats = Some(stats);
        let network = read(Metric::Network, &state, &look).unwrap();
        assert_eq!(in_ring(&network), ("↓5.7".into(), "KB/s".into()));
        let cpu = read(Metric::Cpu, &state, &look).unwrap();
        assert_eq!(in_ring(&cpu), ("0%".into(), "CPU".into()));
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
