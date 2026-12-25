//! Every measurement, with its recent past.

use super::readings::{self, Reading};
use crate::{State, Ui};
use oriel_core::{format, stats::DiskInfo};
use oriel_draw::{Align, Color, Rect};

const DISK_ROW: f32 = 22.0;
const PROCESS_ROW: f32 = 20.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State) {
    let settings = &state.settings.stats;
    let readings: Vec<Reading> = settings
        .page
        .iter()
        .filter_map(|metric| readings::read(*metric, state, ui.look))
        .collect();
    if settings.processes
        && state
            .stats
            .as_ref()
            .is_some_and(|stats| !stats.top_processes.is_empty())
    {
        let side = area.cut_right((area.w * 0.3).clamp(120.0, 170.0));
        area.cut_right(16.0);
        processes(ui, side, state);
    }
    if let Some(stats) = &state.stats
        && !stats.disks.is_empty()
    {
        let rows = stats.disks.len().min(3);
        let place = area.cut_bottom(rows as f32 * DISK_ROW);
        area.cut_bottom(8.0);
        disks(ui, place, &stats.disks[..rows]);
    }
    if readings.is_empty() {
        let look = ui.look;
        ui.text(
            area,
            "Nothing is measured",
            &look.dim(13.0).align(Align::Center),
        );
        return;
    }
    let columns = if area.w > 300.0 { 2 } else { 1 };
    let rows = readings.len().div_ceil(columns);
    let height = (area.h / rows as f32).clamp(34.0, 64.0);
    let mut cells = Vec::new();
    for (index, row) in area.rows(rows, 6.0).enumerate() {
        let row = Rect::new(row.x, row.y, row.w, height.min(row.h));
        cells.extend(
            row.columns(columns, 16.0)
                .take(readings.len() - index * columns),
        );
    }
    for (cell, reading) in cells.into_iter().zip(&readings) {
        graph(ui, cell, reading, state);
    }
}

/// A name, the value, and the recent past under them.
fn graph(ui: &mut Ui, mut area: Rect, reading: &Reading, state: &State) {
    let look = ui.look;
    let top = area.cut_top(15.0);
    ui.text(top, reading.name, &look.dim(11.0));
    ui.text(
        top,
        &reading.value,
        &look.bold(11.5).digits().align(Align::Right),
    );
    area.cut_top(2.0);
    let settings = &state.settings.stats;
    if reading.history.is_empty() {
        let bar = area.centered(area.w, 5.0);
        ui.meter(bar, reading.share.unwrap_or(0.0), reading.color);
    } else {
        let count = settings.history as usize;
        ui.graph(
            area,
            &reading.history,
            count,
            1.0,
            settings.graph,
            reading.color,
        );
    }
}

/// Every disk: its name, how full it is, and what is left.
fn disks(ui: &mut Ui, area: Rect, disks: &[DiskInfo]) {
    let look = ui.look;
    let color = Color::from_hex("#bf5af2").unwrap_or(look.accent);
    for (row, disk) in area.rows(disks.len(), 0.0).zip(disks) {
        let mut row = row.inset_xy(0.0, 2.0);
        let name = if disk.name.is_empty() {
            disk.mount.as_str()
        } else {
            disk.name.as_str()
        };
        let label = row.cut_left((row.w * 0.3).min(120.0));
        ui.text(label, name, &look.text(11.5));
        let free = format!(
            "{} free of {}",
            format::file_size(disk.available),
            format::file_size(disk.total)
        );
        let style = look.dim(10.5).digits().align(Align::Right);
        let width = ui.canvas.measure(&free, &style, 220.0).w + 4.0;
        let value = row.cut_right(width);
        ui.text(value, &free, &style);
        row.cut_right(8.0);
        row.cut_left(8.0);
        ui.meter(row.centered(row.w, 5.0), disk.percent() / 100.0, color);
    }
}

/// The apps that use the processor most.
fn processes(ui: &mut Ui, mut area: Rect, state: &State) {
    let look = ui.look;
    let Some(stats) = &state.stats else {
        return;
    };
    ui.text(area.cut_top(15.0), "Busiest", &look.dim(11.0));
    area.cut_top(2.0);
    let count = ((area.h / PROCESS_ROW) as usize).min(stats.top_processes.len());
    for (row, process) in area.rows(count.max(1), 0.0).zip(&stats.top_processes) {
        let row = Rect::new(row.x, row.y, row.w, PROCESS_ROW.min(row.h));
        let mut inside = row;
        let value = format::percent(f64::from(process.cpu));
        let style = look.text(11.0).digits().align(Align::Right);
        let width = ui.canvas.measure(&value, &style, 80.0).w + 2.0;
        ui.text(inside.cut_right(width), &value, &style);
        inside.cut_right(6.0);
        ui.text(inside, &process.name, &look.text(11.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::{
        settings::Settings,
        stats::{CpuSample, StatsSnapshot},
    };
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 180.0);

    fn measured() -> State {
        let screen = Screen {
            size: Size { w: 500.0, h: 300.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        let mut snapshot = StatsSnapshot {
            cpu: CpuSample {
                total: 42.0,
                ..CpuSample::default()
            },
            ..StatsSnapshot::default()
        };
        snapshot.disks.push(DiskInfo {
            name: "Macintosh HD".into(),
            mount: "/".into(),
            total: 1000,
            available: 400,
            ..DiskInfo::default()
        });
        snapshot.top_processes.push(oriel_core::stats::ProcessInfo {
            pid: 1,
            name: "Oriel".into(),
            cpu: 0.1,
            memory: 10,
        });
        state.history.push(&snapshot);
        state.stats = Some(snapshot);
        state
    }

    fn painted(bench: &Bench, area: Rect) -> bool {
        let pixels = bench.target.pixels();
        let width = bench.target.width();
        (area.y as usize..area.bottom() as usize)
            .flat_map(|y| (area.x as usize..area.right() as usize).map(move |x| (x, y)))
            .any(|(x, y)| pixels[y * width + x] != 0)
    }

    #[test]
    fn every_measurement_gets_a_graph() {
        let state = measured();
        let mut bench = Bench::new(500, 180);
        bench.paint(|ui| draw(ui, AREA, &state));
        assert!(
            painted(&bench, Rect::new(0.0, 0.0, 240.0, 30.0)),
            "the first caption"
        );
        assert!(
            painted(&bench, Rect::new(260.0, 0.0, 100.0, 30.0)),
            "the second column"
        );
    }

    #[test]
    fn disks_are_listed_at_the_bottom() {
        let state = measured();
        let mut bench = Bench::new(500, 180);
        bench.paint(|ui| draw(ui, AREA, &state));
        assert!(painted(
            &bench,
            Rect::new(0.0, 180.0 - DISK_ROW, 100.0, DISK_ROW)
        ));
    }
}
