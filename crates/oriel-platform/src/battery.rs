//! The battery, as the system reports it.

use oriel_core::stats::{BatteryInfo, BatteryState};
use starship_battery::{State, units::Time};

/// No battery lasts longer than ten days, or takes longer to charge, in seconds.
const LONGEST: f32 = 864_000.0;
/// A battery that does not charge any more is full from here on, in percent.
const FULL: f32 = 95.0;

/// The charge in percent. Computers without a battery may have a place for one, which is
/// neither full nor empty.
fn charge(battery: &starship_battery::Battery) -> Option<f32> {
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
    let seconds = time?.value;
    (seconds > 0.0 && seconds < LONGEST).then_some(seconds as u64)
}

/// The battery, as the system reports it.
pub(crate) struct Cells {
    manager: starship_battery::Manager,
    battery: Option<starship_battery::Battery>,
}

impl Cells {
    pub fn new() -> Option<Self> {
        let manager = starship_battery::Manager::new().ok()?;
        Some(Self {
            manager,
            battery: None,
        })
    }

    /// Reads the first battery. `None` when there is none.
    pub fn read(&mut self) -> Option<BatteryInfo> {
        if self.battery.is_none() {
            let mut all = self.manager.batteries().ok()?.flatten();
            self.battery = all.find(|battery| charge(battery).is_some());
        }
        let battery = self.battery.as_mut()?;
        if self.manager.refresh(battery).is_err() {
            self.battery = None;
            return None;
        }
        let percent = charge(battery)?;
        Some(BatteryInfo {
            percent,
            state: state(battery.state(), percent),
            time_to_full: span(battery.time_to_full()),
            time_to_empty: span(battery.time_to_empty()),
            health: known(battery.state_of_health().value * 100.0),
            cycles: battery.cycle_count(),
            power: known(battery.energy_rate().value),
        })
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
