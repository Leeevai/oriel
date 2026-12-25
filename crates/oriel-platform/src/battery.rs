//! The battery, as the system reports it. Some computers have two, which are one for the
//! person in front of them.

use oriel_core::stats::{BatteryInfo, BatteryState};
use starship_battery::{Battery, Manager, State, units::Time};

/// No battery lasts longer than ten days, or takes longer to charge, in seconds.
const LONGEST: f32 = 864_000.0;
/// A battery that does not charge any more is full from here on, in percent.
const FULL: f32 = 95.0;

/// The charge in percent. Computers without a battery may have a place for one, which is
/// neither full nor empty.
fn charge(battery: &Battery) -> Option<f32> {
    let share = battery.state_of_charge().value;
    share.is_finite().then_some(share * 100.0)
}

/// A number that says something. Some computers do not know all of them.
fn known(value: f32) -> Option<f32> {
    (value.is_finite() && value > 0.0).then_some(value)
}

/// What a battery does, from what the system calls that and its charge in percent.
fn state(called: State, percent: f32) -> BatteryState {
    match called {
        State::Charging => BatteryState::Charging,
        State::Discharging => BatteryState::Discharging,
        State::Full | State::Paused if percent >= FULL => BatteryState::Full,
        // Windows calls it full, too, when it stops at 80% to last for more years.
        State::Full | State::Paused => BatteryState::Waiting,
        // On a Mac, a charger is there then that has only just come.
        State::Unknown if cfg!(target_os = "macos") => BatteryState::Waiting,
        State::Unknown => BatteryState::Unknown,
        State::Empty => BatteryState::Empty,
    }
}

/// How long something takes, in seconds. Right after a charger comes or goes, nobody knows
/// that yet. A Mac says 65,535 minutes then, which would be weeks.
fn span(time: Option<Time>) -> Option<u64> {
    whole(time?.value)
}

fn whole(seconds: f32) -> Option<u64> {
    (seconds > 0.0 && seconds < LONGEST).then_some(seconds as u64)
}

/// One of the batteries.
#[derive(Clone)]
struct Cell {
    info: BatteryInfo,
    /// How much it holds when it is full, in joules.
    holds: f32,
}

impl Cell {
    fn read(battery: &Battery) -> Option<Self> {
        let percent = charge(battery)?;
        let info = BatteryInfo {
            percent,
            state: state(battery.state(), percent),
            time_to_full: span(battery.time_to_full()),
            time_to_empty: span(battery.time_to_empty()),
            health: known(battery.state_of_health().value * 100.0),
            cycles: battery.cycle_count(),
            power: known(battery.energy_rate().value),
        };
        let holds = battery.energy_full().value;
        Some(Self { info, holds })
    }

    /// How much is in it, in joules.
    fn has(&self) -> f32 {
        self.holds * self.info.percent / 100.0
    }
}

/// What all batteries are together. Most computers use up one after the other, so that
/// each of them alone says little.
fn together(cells: &[Cell]) -> Option<BatteryInfo> {
    let known_ones: Vec<&Cell> = cells.iter().filter(|cell| cell.holds > 0.0).collect();
    let (first, all) = match known_ones[..] {
        [] => return cells.first().map(|cell| cell.info.clone()),
        [only] => return Some(only.info.clone()),
        [first, ..] => (first, known_ones),
    };
    let sum = |value: fn(&Cell) -> f32| all.iter().map(|cell| value(cell)).sum::<f32>();
    let (has, holds) = (sum(Cell::has), sum(|cell| cell.holds));
    let any = |state| all.iter().any(|cell| cell.info.state == state);
    let state = if any(BatteryState::Discharging) {
        BatteryState::Discharging
    } else if any(BatteryState::Charging) {
        BatteryState::Charging
    } else if any(BatteryState::Waiting) {
        BatteryState::Waiting
    } else {
        first.info.state
    };
    let busy = all.iter().filter(|cell| cell.info.state == state);
    let power = known(busy.filter_map(|cell| cell.info.power).sum());
    let takes = |joules: f32, when| {
        let power = power.filter(|_| state == when)?;
        whole(joules / power)
    };
    Some(BatteryInfo {
        percent: has / holds * 100.0,
        state,
        time_to_full: takes(holds - has, BatteryState::Charging),
        time_to_empty: takes(has, BatteryState::Discharging),
        health: known(holds / sum(|cell| cell.holds / cell.info.health.unwrap_or(100.0))),
        cycles: all.iter().filter_map(|cell| cell.info.cycles).max(),
        power,
    })
}

/// The batteries of the computer.
pub(crate) struct Cells(Manager);

impl Cells {
    pub fn new() -> Option<Self> {
        Manager::new().ok().map(Self)
    }

    /// Reads them all. `None` when there is none. They can come and go while the computer
    /// is on.
    pub fn read(&self) -> Option<BatteryInfo> {
        let all = self.0.batteries().ok()?.flatten();
        together(
            &all.filter_map(|battery| Cell::read(&battery))
                .collect::<Vec<_>>(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starship_battery::units::time::minute;

    #[test]
    fn what_nobody_knows_is_not_zero() {
        assert_eq!(known(12.5), Some(12.5));
        for value in [0.0, f32::NAN, f32::INFINITY] {
            assert_eq!(known(value), None);
        }
    }

    #[test]
    fn a_battery_that_stops_early_is_not_full() {
        for called in [State::Full, State::Paused] {
            assert_eq!(state(called, 80.0), BatteryState::Waiting);
            assert_eq!(state(called, 97.0), BatteryState::Full);
        }
        assert_eq!(state(State::Charging, 97.0), BatteryState::Charging);
        assert_eq!(state(State::Discharging, 100.0), BatteryState::Discharging);
        let plugged_in = state(State::Unknown, 50.0).plugged_in();
        assert_eq!(plugged_in, cfg!(target_os = "macos").then_some(true));
    }

    fn cell(watt_hours: f32, percent: f32, state: BatteryState, power: Option<f32>) -> Cell {
        let info = BatteryInfo {
            percent,
            state,
            power,
            ..BatteryInfo::default()
        };
        let holds = watt_hours * 3600.0;
        Cell { info, holds }
    }

    #[test]
    fn two_batteries_are_one() {
        assert!(together(&[]).is_none());
        // One waits until the other is empty.
        let mut inside = cell(24.0, 100.0, BatteryState::Waiting, None);
        let outside = cell(48.0, 50.0, BatteryState::Discharging, Some(12.0));
        inside.info.cycles = Some(40);
        inside.info.health = Some(50.0);
        let both = together(&[inside.clone(), outside]).unwrap();
        assert!((both.percent - 66.7).abs() < 0.1, "{}", both.percent);
        assert_eq!(both.state, BatteryState::Discharging);
        assert_eq!(
            (both.time_to_empty, both.time_to_full),
            (Some(14_400), None)
        );
        assert_eq!((both.power, both.cycles), (Some(12.0), Some(40)));
        assert_eq!(both.health, Some(75.0));

        let outside = cell(48.0, 50.0, BatteryState::Charging, Some(24.0));
        let both = together(&[inside.clone(), outside]).unwrap();
        assert_eq!(both.state, BatteryState::Charging);
        assert_eq!((both.time_to_empty, both.time_to_full), (None, Some(3600)));

        // One that does not say how much it holds cannot be added.
        let odd = cell(f32::NAN, 10.0, BatteryState::Discharging, None);
        assert_eq!(together(&[odd.clone(), inside.clone()]), Some(inside.info));
        assert_eq!(together(&[odd]).unwrap().percent, 10.0);
    }

    #[test]
    fn a_time_that_nobody_knows_yet_is_not_weeks() {
        let minutes = |count| span(Some(Time::new::<minute>(count)));
        assert_eq!(minutes(265.0), Some(15_900));
        for unknown in [0.0, 65_535.0, f32::NAN] {
            assert_eq!(minutes(unknown), None);
        }
        assert_eq!(span(None), None);
    }
}
