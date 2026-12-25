//! How hot the processor is.

use sysinfo::{Component, Components};

/// Every sensor is read once in so many seconds. That takes a millisecond each on a
/// Mac, which has dozens, and none of them changes quickly.
const EVERY: f64 = 10.0;

/// What sensors in processors have in their names. The first few are those of Macs.
const PROCESSOR: &[&str] = &[
    "tdie", "acc mtr", "soc mtr", "soc die", "cpu", "coretemp", "k10temp", "zenpower",
];

/// The sensors that tell.
pub(crate) struct Heat {
    all: Components,
    /// The ones that count.
    chosen: Vec<usize>,
    /// Which of them come next.
    turn: usize,
}

impl Heat {
    pub fn new() -> Option<Self> {
        let all = Components::new_with_refreshed_list().ok()?;
        let labels: Vec<_> = all.iter().map(Component::label).collect();
        let chosen = of_processor(&labels);
        Some(Self {
            all,
            chosen,
            turn: 0,
        })
    }

    /// The temperature of the hottest part in degrees Celsius, when it is read again
    /// after `interval` seconds.
    pub fn read(&mut self, interval: f64) -> Option<f32> {
        let turns = (EVERY / interval).ceil().max(1.0) as usize;
        for index in self.chosen.iter().skip(self.turn % turns).step_by(turns) {
            self.all[*index].refresh();
        }
        self.turn = (self.turn + 1) % turns;
        let sensors = self.chosen.iter().map(|index| &self.all[*index]);
        sensors
            .filter_map(Component::temperature)
            .max_by(f32::total_cmp)
    }
}

/// Which sensors are in the processor. If none of them says so, all count that measure
/// something.
fn of_processor(labels: &[&str]) -> Vec<usize> {
    let labels: Vec<_> = labels.iter().map(|label| label.to_lowercase()).collect();
    let those = |counts: &dyn Fn(&str) -> bool| -> Vec<usize> {
        let labels = labels.iter().enumerate();
        labels
            .filter_map(|(index, label)| counts(label).then_some(index))
            .collect()
    };
    let inside = those(&|label| PROCESSOR.iter().any(|name| label.contains(name)));
    if inside.is_empty() {
        // That one of Macs always says for which temperature the others were made.
        those(&|label| !label.contains("tcal"))
    } else {
        inside
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sensors_of_the_processor_count() {
        let mac = ["PMU tcal", "PMU tdie1", "NAND CH0 temp", "PMU2 tdie4"];
        assert_eq!(of_processor(&mac), [1, 3]);
        let first = ["gas gauge battery", "pACC MTR Temp Sensor1", "PMU tdev1"];
        assert_eq!(of_processor(&first), [1]);
        let intel = ["nvme Composite", "coretemp Package id 0", "iwlwifi_1 temp1"];
        assert_eq!(of_processor(&intel), [1]);
        assert_eq!(of_processor(&["acpitz temp1", "PMU tcal"]), [0]);
        assert_eq!(of_processor(&[]), [0; 0]);
    }

    #[test]
    fn it_is_neither_frozen_nor_on_fire() {
        // Many computers in data centres have no sensors.
        let mut heat = Heat::new().expect("they can be listed");
        for _ in 0..3 {
            if let Some(celsius) = heat.read(2.0) {
                assert!((5.0..120.0).contains(&celsius), "{celsius}");
            }
        }
    }
}
