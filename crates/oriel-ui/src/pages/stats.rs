//! Every measurement on a card of its own, with its recent past.

use super::{
    nothing,
    readings::{self, Reading},
};
use crate::{Id, State, Ui, widgets::each};
use oriel_core::{
    region::Region,
    stats::{ProcessInfo, StatsSnapshot},
};
use oriel_draw::{Align, Color, Icon, Rect};

const GAP: f32 = 6.0;
const RADIUS: f32 = 11.0;
/// The least width of a card, and its height.
const WIDTH: f32 = 140.0;
const HEIGHT: (f32, f32) = (46.0, 96.0);
/// The least width in which its recent past says something.
const PAST: f32 = 20.0;
/// The distance from one app to the next.
const ROW: f32 = 21.0;
/// The distance from one core to the next.
const CORE: f32 = 4.0;

pub(crate) fn draw(ui: &mut Ui, mut area: Rect, state: &State) {
    let settings = &state.settings.stats;
    let readings = readings::all(&settings.page, state, ui.look);
    let stats = state.stats.as_ref();
    let stats = stats.filter(|stats| settings.processes && !stats.top_processes.is_empty());
    if let Some(stats) = stats {
        let width = if readings.is_empty() {
            area.w
        } else {
            (area.w * 0.32).clamp(120.0, 180.0)
        };
        processes(ui, area.cut_right(width), stats, state.region());
        area.cut_right(GAP);
    } else if readings.is_empty() {
        let hint = "Choose what to show in the settings.";
        nothing(ui, area, Icon::ChartBar, "Nothing is measured", hint);
    }
    if readings.is_empty() {
        return;
    }
    let columns = ((area.w / WIDTH) as usize).clamp(1, 3).min(readings.len());
    let rows = readings.len().div_ceil(columns);
    let least = HEIGHT.0 * ui.look.room;
    let height = each(rows, area.h, GAP, (least, HEIGHT.1.max(least)));
    let all = (height + GAP) * rows as f32 - GAP;
    ui.scroll("stats", area, all, |ui, area| {
        for (row, cards) in readings.chunks(columns).enumerate() {
            let line = Rect {
                y: area.y + (height + GAP) * row as f32,
                h: height,
                ..area
            };
            for (place, reading) in line.columns(cards.len(), GAP).zip(cards) {
                if ui.sees(place) {
                    ui.together(place, |ui| card(ui, place, reading, state));
                }
            }
        }
    });
}

/// The name, what there is to say about it, the value, and its recent past.
fn card(ui: &mut Ui, area: Rect, reading: &Reading, state: &State) {
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut inside = area.inset_xy(10.0, 7.0);
    let mut rest = title(ui, &mut inside, reading.icon, &reading.name, reading.color);
    if reading.parts.is_empty() || CORE * reading.parts.len() as f32 > rest.w {
        note(ui, rest, &reading.detail);
    } else {
        rest = rest.inset_xy(0.0, 1.5);
        cores(ui, rest, &reading.parts, reading.color);
    }
    let style = look.bold(15.0).digits();
    let width = ui.canvas.measure(&reading.value, &style, inside.w).w + 10.0;
    let value = inside.cut_left(width.max(inside.w * 0.36));
    ui.text(value, &reading.value, &style);
    inside.cut_top(3.0);
    if inside.w >= PAST {
        readings::past(ui, inside, reading, state);
    }
}

/// Draws the first line of a card, and returns what is left of it.
fn title(ui: &mut Ui, inside: &mut Rect, icon: Icon, name: &str, color: Color) -> Rect {
    let look = ui.look;
    let mut line = inside.cut_top(13.0 * look.room);
    let mark = line.cut_left(12.0).centered(12.0, 12.0);
    ui.canvas.icon(mark, icon, look.icons, color);
    line.cut_left(5.0);
    let style = look.dim(10.5);
    let width = ui.canvas.measure(name, &style, line.w).w + 2.0;
    ui.text(line.cut_left(width), name, &style);
    line.cut_left(6.0);
    line
}

/// Writes a few words at the end of a line if there is room for all of them.
fn note(ui: &mut Ui, area: Rect, words: &str) {
    let style = ui.look.dim(9.5).digits().align(Align::Right);
    if !words.is_empty() && ui.canvas.measure(words, &style, 400.0).w <= area.w {
        ui.text(area, words, &style);
    }
}

/// A little bar for every core of the processor.
fn cores(ui: &mut Ui, area: Rect, parts: &[f32], color: Color) {
    let left = area.right() - CORE * parts.len() as f32 + 1.0;
    for (index, share) in parts.iter().enumerate() {
        let share = readings::settle(ui, ("core", index), *share, area, area.h);
        let width = CORE - 1.0;
        let place = Rect::new(left + CORE * index as f32, area.y, width, area.h);
        let height = (area.h * share).clamp(width, area.h);
        let filled = Rect {
            y: place.bottom() - height,
            h: height,
            ..place
        };
        ui.canvas.rounded(place, width / 2.0, color.faded(0.2));
        ui.exactly(|ui| ui.canvas.rounded(filled, width / 2.0, color));
    }
}

/// The apps that use the processor most. They change places without jumping.
fn processes(ui: &mut Ui, area: Rect, stats: &StatsSnapshot, region: Region) {
    let look = ui.look;
    ui.canvas.rounded(area, RADIUS, look.card);
    let mut inside = area.inset_xy(10.0, 7.0);
    let rest = title(ui, &mut inside, Icon::Pulse, "Busiest", look.accent);
    if stats.process_count > 0 {
        note(ui, rest, &format!("{} running", stats.process_count));
    }
    inside.cut_top(6.0);
    let height = ROW * look.room;
    let shown = ((inside.h + 3.0) / height) as usize;
    let most = stats.top_processes[0].cpu.max(1.0);
    for (index, process) in stats.top_processes.iter().take(shown).enumerate() {
        let id = Id::new(("busy", process.pid));
        let place = index as f32;
        let place = ui.ease_from(id, place, place, 0.3, inside);
        let row = Rect::new(inside.x, inside.y + height * place, inside.w, height - 3.0);
        let used = region.plain(&format!("{:.1}%", process.cpu));
        ui.exactly(|ui| ui.together(row, |ui| busy(ui, row, process, &used, most)));
    }
}

fn busy(ui: &mut Ui, row: Rect, process: &ProcessInfo, used: &str, most: f32) {
    let look = ui.look;
    let share = process.cpu / most;
    let share = readings::settle(ui, ("share", process.pid), share, row, row.w);
    // Next to nothing is a line in front of the name, not a spot behind it.
    let filled = Rect {
        w: (row.w * share.clamp(0.0, 1.0)).max(2.5),
        ..row
    };
    ui.canvas.rounded(filled, 5.0, look.accent.faded(0.24));
    let mut inside = row.inset_xy(7.0, 0.0);
    let style = look.bold(10.5).digits().align(Align::Right);
    let width = ui.canvas.measure(used, &style, 80.0).w + 2.0;
    let place = inside.cut_right(width);
    ui.later(|ui| ui.text(place, used, &style));
    inside.cut_right(4.0);
    ui.text(inside, &process.name, &look.text(11.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, bench::Bench};
    use oriel_core::{
        settings::{Metric, Settings},
        stats::{CpuSample, DiskInfo},
    };
    use oriel_draw::Size;

    const AREA: Rect = Rect::new(0.0, 0.0, 500.0, 210.0);

    fn process(pid: u32, cpu: f32) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: format!("App {pid}"),
            cpu,
        }
    }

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
                per_core: vec![90.0, 10.0, 20.0, 5.0],
            },
            ..StatsSnapshot::default()
        };
        snapshot.disks.push(DiskInfo {
            name: "Macintosh HD".into(),
            mount: "/".into(),
            total: 1000,
            available: 400,
        });
        snapshot.top_processes = vec![process(1, 20.0), process(2, 10.0)];
        state.history.push(&snapshot);
        state.stats = Some(snapshot);
        state
    }

    /// How many pixels in an area are neither empty nor the plain card.
    fn drawn(bench: &Bench, area: Rect) -> usize {
        let plain = bench.target.row(3)[area.x as usize + 30];
        (area.y as usize..area.bottom() as usize)
            .flat_map(|y| &bench.target.row(y)[area.x as usize..area.right() as usize])
            .filter(|pixel| **pixel != 0 && **pixel != plain)
            .count()
    }

    #[test]
    fn every_measurement_has_a_card() {
        let mut state = measured();
        state.settings.stats.processes = false;
        state.settings.stats.page = vec![Metric::Cpu, Metric::Memory, Metric::Disk];
        let mut bench = Bench::new(500, 210);
        bench.paint(|ui| draw(ui, AREA, &state));
        for x in [0.0, 170.0, 340.0] {
            let card = Rect::new(x, 5.0, 150.0, 60.0);
            assert!(drawn(&bench, card) > 100, "the card at {x}");
        }
    }

    #[test]
    fn apps_glide_to_their_new_places() {
        let mut state = measured();
        state.settings.stats.page.clear();
        let mut bench = Bench::new(500, 210);
        bench.paint(|ui| draw(ui, AREA, &state));
        assert!(bench.memory.wakes.is_empty(), "nothing moves");
        if let Some(stats) = &mut state.stats {
            stats.top_processes = vec![process(2, 30.0), process(1, 10.0)];
        }
        bench.paint(|ui| draw(ui, AREA, &state));
        assert!(!bench.memory.wakes.is_empty(), "they are on their way");
        bench.now += 1.0;
        bench.paint(|ui| draw(ui, AREA, &state));
        assert!(bench.memory.wakes.is_empty(), "they have arrived");
    }

    #[test]
    fn many_measurements_can_be_scrolled() {
        let mut state = measured();
        let disk = |name: usize| DiskInfo {
            name: format!("Disk {name}"),
            total: 1000,
            ..DiskInfo::default()
        };
        if let Some(stats) = &mut state.stats {
            stats.disks = (0..12).map(disk).collect();
        }
        let mut bench = Bench::new(300, 210);
        bench.paint(|ui| draw(ui, Rect { w: 300.0, ..AREA }, &state));
        assert!(!bench.memory.scrolls.is_empty());
    }
}
