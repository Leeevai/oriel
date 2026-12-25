//! The battery, as the system reports it.

use oriel_core::stats::{BatteryInfo, BatteryState};
use starship_battery::State;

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
        let seconds =
            |time: Option<starship_battery::units::Time>| time.map(|time| time.value as u64);
        Some(BatteryInfo {
            percent: charge(battery)?,
            state: match battery.state() {
                State::Charging => BatteryState::Charging,
                State::Discharging => BatteryState::Discharging,
                State::Full | State::Paused => BatteryState::Full,
                State::Empty => BatteryState::Empty,
                _ => BatteryState::Unknown,
            },
            time_to_full: seconds(battery.time_to_full()),
            time_to_empty: seconds(battery.time_to_empty()),
            health: known(battery.state_of_health().value * 100.0),
            cycles: battery.cycle_count(),
            power: known(battery.energy_rate().value),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_knows_is_not_zero() {
        assert_eq!(known(12.5), Some(12.5));
        for value in [0.0, f32::NAN, f32::INFINITY] {
            assert_eq!(known(value), None);
        }
    }
}
