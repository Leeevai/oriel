//! System statistics: samples, snapshots and short histories.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// A fixed-capacity buffer that keeps the newest values, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates a buffer holding at most `capacity` values (at least one).
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn push(&mut self, value: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(value);
    }

    pub fn latest(&self) -> Option<&T> {
        self.items.back()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Changes the capacity, dropping the oldest values if needed.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
        while self.items.len() > self.capacity {
            self.items.pop_front();
        }
    }

    /// Values from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

impl<T: Clone> RingBuffer<T> {
    pub fn to_vec(&self) -> Vec<T> {
        self.items.iter().cloned().collect()
    }
}

/// Bytes per second between two counter readings.
///
/// A counter that went backwards (interface reset) or a non-positive
/// interval yields `0.0`.
pub fn rate(previous: u64, current: u64, elapsed_seconds: f64) -> f64 {
    if elapsed_seconds <= 0.0 || current < previous {
        return 0.0;
    }
    (current - previous) as f64 / elapsed_seconds
}

/// Percentage of `part` in `whole`, `0.0` when `whole` is zero.
pub fn percent_of(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64 * 100.0) as f32
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CpuSample {
    /// Overall usage in percent.
    pub total: f32,
    /// Usage per logical core in percent.
    pub per_core: Vec<f32>,
    /// Current frequency in MHz, `0` when unknown.
    pub frequency_mhz: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkSample {
    /// Bytes received per second across all interfaces.
    pub rx_bps: f64,
    /// Bytes sent per second across all interfaces.
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub kind: String,
    pub file_system: String,
}

impl DiskInfo {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn percent(&self) -> f32 {
        percent_of(self.used(), self.total)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BatteryState {
    #[default]
    Unknown,
    Charging,
    Discharging,
    Full,
    Empty,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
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
    /// Temperature in degrees Celsius.
    pub temperature: Option<f32>,
    /// Power draw or charge rate in watts.
    pub power: Option<f32>,
    pub vendor: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    /// Usage in percent of the whole processor.
    pub cpu: f32,
    /// Resident memory in bytes.
    pub memory: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GpuSample {
    pub name: String,
    /// Utilization in percent, when the platform reports it.
    pub utilization: Option<f32>,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Temperature {
    pub label: String,
    pub celsius: f32,
}

/// Static facts about the machine, gathered once.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemInfo {
    pub hostname: String,
    pub os: String,
    pub os_version: String,
    pub kernel: String,
    pub arch: String,
    pub cpu_name: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub total_memory: u64,
    /// Unix seconds at which the machine booted.
    pub boot_time: u64,
}

/// One reading of everything the stats panel shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsSnapshot {
    /// Unix milliseconds when the snapshot was taken.
    pub timestamp: u64,
    pub cpu: CpuSample,
    pub memory: MemorySample,
    pub network: NetworkSample,
    pub disks: Vec<DiskInfo>,
    pub battery: Option<BatteryInfo>,
    pub gpus: Vec<GpuSample>,
    pub temperatures: Vec<Temperature>,
    /// One, five and fifteen minute load averages.
    pub load_average: [f64; 3],
    /// Seconds since boot.
    pub uptime: u64,
    pub process_count: usize,
    pub top_processes: Vec<ProcessInfo>,
}

/// Recent values of the headline numbers, for sparklines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsHistory {
    cpu: RingBuffer<f32>,
    memory: RingBuffer<f32>,
    net_rx: RingBuffer<f32>,
    net_tx: RingBuffer<f32>,
    gpu: RingBuffer<f32>,
}

/// The history as plain vectors, oldest first, for the frontend.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub cpu: Vec<f32>,
    pub memory: Vec<f32>,
    pub net_rx: Vec<f32>,
    pub net_tx: Vec<f32>,
    pub gpu: Vec<f32>,
}

impl StatsHistory {
    pub fn new(points: usize) -> Self {
        Self {
            cpu: RingBuffer::new(points),
            memory: RingBuffer::new(points),
            net_rx: RingBuffer::new(points),
            net_tx: RingBuffer::new(points),
            gpu: RingBuffer::new(points),
        }
    }

    pub fn push(&mut self, snapshot: &StatsSnapshot) {
        self.cpu.push(snapshot.cpu.total);
        self.memory.push(snapshot.memory.percent());
        self.net_rx.push(snapshot.network.rx_bps as f32);
        self.net_tx.push(snapshot.network.tx_bps as f32);
        let gpu = snapshot
            .gpus
            .iter()
            .filter_map(|g| g.utilization)
            .fold(0.0f32, f32::max);
        self.gpu.push(gpu);
    }

    pub fn set_points(&mut self, points: usize) {
        for buffer in [
            &mut self.cpu,
            &mut self.memory,
            &mut self.net_rx,
            &mut self.net_tx,
            &mut self.gpu,
        ] {
            buffer.set_capacity(points);
        }
    }

    pub fn points(&self) -> usize {
        self.cpu.capacity()
    }

    pub fn len(&self) -> usize {
        self.cpu.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cpu.is_empty()
    }

    pub fn view(&self) -> HistoryView {
        HistoryView {
            cpu: self.cpu.to_vec(),
            memory: self.memory.to_vec(),
            net_rx: self.net_rx.to_vec(),
            net_tx: self.net_tx.to_vec(),
            gpu: self.gpu.to_vec(),
        }
    }
}

impl Default for StatsHistory {
    fn default() -> Self {
        Self::new(60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_keeps_newest_values() {
        let mut buffer = RingBuffer::new(3);
        assert!(buffer.is_empty());
        for value in 1..=5 {
            buffer.push(value);
        }
        assert_eq!(buffer.to_vec(), vec![3, 4, 5]);
        assert_eq!(buffer.latest(), Some(&5));
        assert_eq!(buffer.len(), 3);
        assert_eq!(buffer.capacity(), 3);
    }

    #[test]
    fn ring_buffer_resizes() {
        let mut buffer = RingBuffer::new(5);
        for value in 1..=5 {
            buffer.push(value);
        }
        buffer.set_capacity(2);
        assert_eq!(buffer.to_vec(), vec![4, 5]);
        buffer.set_capacity(0);
        assert_eq!(buffer.capacity(), 1);
        assert_eq!(buffer.to_vec(), vec![5]);
        buffer.clear();
        assert!(buffer.is_empty());
    }

    #[test]
    fn rate_handles_resets_and_bad_intervals() {
        assert_eq!(rate(1000, 3000, 2.0), 1000.0);
        assert_eq!(rate(3000, 1000, 2.0), 0.0);
        assert_eq!(rate(1000, 3000, 0.0), 0.0);
        assert_eq!(rate(1000, 3000, -1.0), 0.0);
    }

    #[test]
    fn percentages() {
        assert_eq!(percent_of(50, 200), 25.0);
        assert_eq!(percent_of(5, 0), 0.0);
        let memory = MemorySample {
            used: 3,
            total: 4,
            swap_used: 0,
            swap_total: 0,
            available: 1,
        };
        assert_eq!(memory.percent(), 75.0);
        assert_eq!(memory.swap_percent(), 0.0);
        let disk = DiskInfo {
            total: 100,
            available: 43,
            ..Default::default()
        };
        assert_eq!(disk.used(), 57);
        assert_eq!(disk.percent(), 57.0);
        let odd = DiskInfo {
            total: 10,
            available: 20,
            ..Default::default()
        };
        assert_eq!(odd.used(), 0);
    }

    #[test]
    fn history_tracks_headline_numbers() {
        let mut history = StatsHistory::new(2);
        let mut snapshot = StatsSnapshot {
            cpu: CpuSample {
                total: 10.0,
                ..Default::default()
            },
            memory: MemorySample {
                used: 1,
                total: 2,
                ..Default::default()
            },
            network: NetworkSample {
                rx_bps: 100.0,
                tx_bps: 50.0,
                ..Default::default()
            },
            gpus: vec![
                GpuSample {
                    utilization: Some(30.0),
                    ..Default::default()
                },
                GpuSample {
                    utilization: None,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        history.push(&snapshot);
        snapshot.cpu.total = 20.0;
        history.push(&snapshot);
        snapshot.cpu.total = 30.0;
        history.push(&snapshot);
        let view = history.view();
        assert_eq!(view.cpu, vec![20.0, 30.0]);
        assert_eq!(view.memory, vec![50.0, 50.0]);
        assert_eq!(view.net_rx, vec![100.0, 100.0]);
        assert_eq!(view.net_tx, vec![50.0, 50.0]);
        assert_eq!(view.gpu, vec![30.0, 30.0]);
        assert_eq!(history.len(), 2);
        history.set_points(1);
        assert_eq!(history.points(), 1);
        assert_eq!(history.view().cpu, vec![30.0]);
        assert!(!history.is_empty());
    }

    #[test]
    fn default_history_has_a_minute_of_points() {
        assert_eq!(StatsHistory::default().points(), 60);
    }

    #[test]
    fn battery_state_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&BatteryState::Discharging).unwrap(),
            "\"discharging\""
        );
        let snapshot: StatsSnapshot = serde_json::from_str("{}").unwrap();
        assert_eq!(snapshot, StatsSnapshot::default());
    }
}
