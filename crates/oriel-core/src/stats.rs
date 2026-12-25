//! What is measured about the computer, and a short history of it.

use crate::settings::Metric;

/// Percentage of `part` in `whole`, `0.0` when `whole` is zero.
pub fn percent_of(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64 * 100.0) as f32
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CpuSample {
    /// Overall usage in percent.
    pub total: f32,
    /// Usage per logical core in percent.
    pub per_core: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MemorySample {
    pub used: u64,
    pub total: u64,
    pub available: u64,
    pub swap_used: u64,
    pub swap_total: u64,
}

impl MemorySample {
    pub fn percent(&self) -> f32 {
        percent_of(self.used, self.total)
    }

    pub fn swap_percent(&self) -> f32 {
        percent_of(self.swap_used, self.swap_total)
    }
}

/// Bytes that come in, and bytes that go out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flow {
    pub incoming: f64,
    pub outgoing: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

impl DiskInfo {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn percent(&self) -> f32 {
        percent_of(self.used(), self.total)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatteryState {
    #[default]
    Unknown,
    Charging,
    Discharging,
    /// Plugged in, but not charging: to last for more years, or because that only begins.
    Waiting,
    Full,
    Empty,
}

impl BatteryState {
    /// Whether the computer is plugged in, if the battery says so.
    pub fn plugged_in(self) -> Option<bool> {
        match self {
            Self::Charging | Self::Waiting | Self::Full => Some(true),
            Self::Discharging | Self::Empty => Some(false),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BatteryInfo {
    /// Charge in percent.
    pub percent: f32,
    pub state: BatteryState,
    /// Seconds until full, when charging and known.
    pub time_to_full: Option<u64>,
    /// Seconds until empty, when discharging and known.
    pub time_to_empty: Option<u64>,
    /// Health in percent of design capacity.
    pub health: Option<f32>,
    pub cycles: Option<u32>,
    /// What it gives or takes, in watts.
    pub power: Option<f32>,
}

/// How much a battery has to gain above a level until it is news again that it comes down
/// to it, in percent.
const GAIN: u32 = 5;

/// Notices when a battery runs low, once at every level, however often its charge goes back
/// and forth around that.
#[derive(Debug, Default)]
pub struct LowBattery {
    /// The levels it came down to, or 0.
    reached: [u32; 2],
}

impl LowBattery {
    /// Takes in the charge. Says whether that came down to one of the `levels`, of which 0
    /// is none. While the battery is not `used`, it does not.
    pub fn falls(&mut self, percent: f32, used: bool, levels: [u32; 2]) -> bool {
        // The number that people read counts.
        let percent = percent.round() as u32;
        let mut news = false;
        for (level, reached) in levels.into_iter().zip(&mut self.reached) {
            if percent >= level + GAIN {
                *reached = 0;
            } else if used && level > 0 && percent <= level {
                news |= std::mem::replace(reached, level) != level;
            }
        }
        news
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    /// Usage in percent of the whole processor.
    pub cpu: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GpuSample {
    pub name: String,
    /// Utilization in percent.
    pub utilization: f32,
    pub memory_used: Option<u64>,
}

/// One reading of everything the stats panel shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StatsSnapshot {
    pub cpu: CpuSample,
    pub memory: MemorySample,
    /// Per second, through all networks.
    pub network: Flow,
    /// The same since the computer was started.
    pub traffic: Flow,
    /// Where others in the network find this computer.
    pub address: Option<String>,
    pub disks: Vec<DiskInfo>,
    /// What is read from all drives and written to them, per second.
    pub drives: Option<Flow>,
    pub gpus: Vec<GpuSample>,
    /// Of the hottest part of the processor, in degrees Celsius.
    pub temperature: Option<f32>,
    /// How many processes ran or waited for their turn, on average over the last minute,
    /// five minutes and fifteen minutes. Windows does not say.
    pub load: Option<[f32; 3]>,
    /// Seconds since boot.
    pub uptime: u64,
    pub process_count: usize,
    pub top_processes: Vec<ProcessInfo>,
}

impl StatsSnapshot {
    /// The load of the last minute as a share of all cores. More than 1 have to wait.
    pub fn busy(&self) -> Option<f32> {
        Some(self.load?[0] / self.cpu.per_core.len().max(1) as f32)
    }

    /// What a graph of something shows: a value, and maybe one that goes the other way.
    /// Shares are in percent.
    fn point(&self, metric: Metric) -> Option<(f32, Option<f32>)> {
        let flow = |flow: Flow| (flow.incoming as f32, Some(flow.outgoing as f32));
        match metric {
            Metric::Cpu => Some((self.cpu.total, None)),
            Metric::Memory => Some((self.memory.percent(), None)),
            Metric::Gpu => Some((self.gpus.first()?.utilization, None)),
            Metric::Network => Some(flow(self.network)),
            Metric::DiskSpeed => self.drives.map(flow),
            Metric::Temperature => Some((self.temperature?, None)),
            Metric::Load => Some((self.busy()? * 100.0, None)),
            Metric::Disk
            | Metric::Battery
            | Metric::Power
            | Metric::Health
            | Metric::Swap
            | Metric::Traffic
            | Metric::Address
            | Metric::Uptime => None,
        }
    }
}

/// The recent past of one measurement, the oldest first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub values: Vec<f32>,
    /// What goes the other way, such as what is sent.
    pub opposite: Vec<f32>,
}

/// The recent past of everything that is measured.
#[derive(Debug, Clone, PartialEq)]
pub struct StatsHistory {
    points: usize,
    /// One for every metric, in their order.
    tracks: Vec<Track>,
}

impl StatsHistory {
    /// Keeps so many values of each.
    pub fn new(points: usize) -> Self {
        Self {
            points: points.max(1),
            tracks: vec![Track::default(); Metric::ALL.len()],
        }
    }

    pub fn of(&self, metric: Metric) -> &Track {
        &self.tracks[metric as usize]
    }

    /// Adds what was measured. The past of everything else stays as it was.
    pub fn push(&mut self, snapshot: &StatsSnapshot) {
        for (metric, track) in Metric::ALL.iter().zip(&mut self.tracks) {
            if let Some((value, opposite)) = snapshot.point(*metric) {
                track.values.push(value);
                track.opposite.extend(opposite);
            }
        }
        self.forget();
    }

    pub fn set_points(&mut self, points: usize) {
        self.points = points.max(1);
        self.forget();
    }

    /// Drops the oldest values where there are too many.
    fn forget(&mut self) {
        for track in &mut self.tracks {
            for values in [&mut track.values, &mut track.opposite] {
                values.drain(..values.len().saturating_sub(self.points));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages() {
        assert_eq!(percent_of(50, 200), 25.0);
        assert_eq!(percent_of(5, 0), 0.0);
        let memory = MemorySample {
            used: 3,
            total: 4,
            ..MemorySample::default()
        };
        assert_eq!(memory.percent(), 75.0);
        assert_eq!(memory.swap_percent(), 0.0);
        let disk = |total, available| DiskInfo {
            total,
            available,
            ..DiskInfo::default()
        };
        assert_eq!(disk(100, 43).used(), 57);
        assert_eq!(disk(100, 43).percent(), 57.0);
        assert_eq!(disk(10, 20).used(), 0);
    }

    /// The charges at which a battery is said to be low, one after the other.
    fn low(levels: [u32; 2], charges: &[(f32, bool)]) -> Vec<f32> {
        let mut battery = LowBattery::default();
        let mut falls = |(percent, used): &(f32, bool)| battery.falls(*percent, *used, levels);
        let news = charges.iter().filter(|charge| falls(charge));
        news.map(|(percent, _)| *percent).collect()
    }

    #[test]
    fn a_battery_is_low_once_at_every_level() {
        let down: Vec<_> = (0..=50)
            .rev()
            .map(|percent| (percent as f32, true))
            .collect();
        assert_eq!(low([20, 10], &down), [20.0, 10.0]);
        assert_eq!(low([0, 10], &down), [10.0], "one is switched off");
        assert!(low([0, 0], &down).is_empty());
        assert_eq!(low([15, 15], &down), [15.0]);
        // It is read twice a minute, and the computer may have slept in between.
        let read = [(20.6, true), (20.4, true), (19.8, true), (6.0, true)];
        assert_eq!(low([20, 10], &read), [20.4, 6.0]);
        assert_eq!(
            low([20, 10], &[(60.0, true), (4.0, true)]),
            [4.0],
            "both at once"
        );
    }

    #[test]
    fn a_loose_charger_does_not_say_it_again_and_again() {
        let around = [(20.0, true), (21.0, false), (22.0, false), (20.0, true)];
        assert_eq!(low([20, 10], &around), [20.0]);
        let charged = [(20.0, true), (26.0, false), (20.0, false), (19.0, true)];
        assert_eq!(low([20, 10], &charged), [20.0, 19.0]);
        let plugged_in = [(12.0, false), (9.0, false)];
        assert!(low([20, 10], &plugged_in).is_empty());
    }

    #[test]
    fn a_battery_is_low_at_another_level_as_well() {
        let mut battery = LowBattery::default();
        assert!(battery.falls(19.0, true, [20, 10]));
        assert!(!battery.falls(18.0, true, [15, 10]));
        assert!(
            battery.falls(15.0, true, [15, 10]),
            "the level was moved below it"
        );
        assert!(!battery.falls(0.0, true, [0, 0]));
    }

    #[test]
    fn every_metric_has_a_past_of_its_own() {
        let mut history = StatsHistory::new(2);
        let mut snapshot = StatsSnapshot {
            memory: MemorySample {
                used: 1,
                total: 2,
                ..MemorySample::default()
            },
            network: Flow {
                incoming: 100.0,
                outgoing: 50.0,
            },
            ..StatsSnapshot::default()
        };
        for total in [10.0, 20.0, 30.0] {
            snapshot.cpu.total = total;
            history.push(&snapshot);
        }
        assert_eq!(history.of(Metric::Cpu).values, [20.0, 30.0]);
        assert!(history.of(Metric::Cpu).opposite.is_empty());
        assert_eq!(history.of(Metric::Memory).values, [50.0, 50.0]);
        assert_eq!(history.of(Metric::Network).values, [100.0, 100.0]);
        assert_eq!(history.of(Metric::Network).opposite, [50.0, 50.0]);
        assert_eq!(*history.of(Metric::Gpu), Track::default(), "there is none");

        // What is not measured for a while goes on where it was.
        snapshot.gpus.push(GpuSample {
            utilization: 30.0,
            ..GpuSample::default()
        });
        history.push(&snapshot);
        snapshot.gpus.clear();
        history.push(&snapshot);
        assert_eq!(history.of(Metric::Gpu).values, [30.0]);

        history.set_points(1);
        assert_eq!(history.of(Metric::Cpu).values, [30.0]);
        history.set_points(0);
        assert_eq!(history.of(Metric::Cpu).values, [30.0], "one is kept");
    }

    #[test]
    fn the_load_is_shared_by_all_cores() {
        let mut snapshot = StatsSnapshot::default();
        assert_eq!(snapshot.busy(), None);
        snapshot.load = Some([3.0, 2.0, 1.0]);
        snapshot.cpu.per_core = vec![0.0; 4];
        assert_eq!(snapshot.busy(), Some(0.75));
        assert_eq!(snapshot.point(Metric::Load), Some((75.0, None)));
    }

    #[test]
    fn the_places_of_tracks_are_those_of_the_metrics() {
        for (place, metric) in Metric::ALL.iter().enumerate() {
            assert_eq!(*metric as usize, place);
        }
    }
}
