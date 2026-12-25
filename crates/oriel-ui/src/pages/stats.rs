//! Every measurement, with its recent past.

use super::readings::{self, Reading};
use crate::{State, Ui};
use oriel_draw::{Align, Rect};

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State) {
    let settings = &state.settings.stats;
    let readings: Vec<Reading> = settings
        .page
        .iter()
        .filter_map(|metric| readings::read(*metric, state, ui.look))
        .collect();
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
        let snapshot = StatsSnapshot {
            cpu: CpuSample {
                total: 42.0,
                ..CpuSample::default()
            },
            ..StatsSnapshot::default()
        };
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
}
