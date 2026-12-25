//! Measures the computer on its own thread, only while something shows it.

use crate::{Message, Proxy, Wanted, gpu};
use oriel_core::stats::{
    BatteryInfo, BatteryState, CpuSample, DiskInfo, MemorySample, NetworkSample, ProcessInfo,
    StatsSnapshot, Temperature,
};
use starship_battery::State;
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{
    Components, CpuRefreshKind, DiskKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessesToUpdate, RefreshKind, System, UpdateKind,
};

/// How often the battery is read, in seconds.
const BATTERY_EVERY: f64 = 30.0;
/// Disks change slowly: they are read every so many measurements.
const DISKS_EVERY: u32 = 10;
/// How many of the busiest processes are reported.
const BUSIEST: usize = 10;

enum Command {
    Stats(Option<Wanted>),
    Battery(bool),
}

/// The thread that measures. Dropping it ends the thread.
pub(crate) struct Sampler {
    commands: Sender<Command>,
}

impl Sampler {
    pub fn start(proxy: Proxy) -> Self {
        let (commands, inbox) = channel();
        thread::Builder::new()
            .name("sampler".into())
            .spawn(move || run(&inbox, &proxy))
            .ok();
        Self { commands }
    }

    /// Measures this often, or nothing.
    pub fn stats(&self, wanted: Option<Wanted>) {
        self.commands.send(Command::Stats(wanted)).ok();
    }

    pub fn battery(&self, on: bool) {
        self.commands.send(Command::Battery(on)).ok();
    }
}

/// What the thread knows.
struct Loop<'a> {
    proxy: &'a Proxy,
    wanted: Option<Wanted>,
    /// What measures, made when it is first wanted and dropped when it is not.
    meter: Option<Meter>,
    cells: Option<Cells>,
    stats_due: Option<Instant>,
    battery_due: Option<Instant>,
    /// What was said about the battery last.
    said: Option<Option<BatteryInfo>>,
}

fn run(inbox: &Receiver<Command>, proxy: &Proxy) {
    let mut state = Loop {
        proxy,
        wanted: None,
        meter: None,
        cells: None,
        stats_due: None,
        battery_due: None,
        said: None,
    };
    loop {
        let next = [state.stats_due, state.battery_due]
            .into_iter()
            .flatten()
            .min();
        let command = match next {
            Some(due) => match inbox.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            },
        };
        match command {
            Some(Command::Stats(wanted)) => state.want(wanted),
            Some(Command::Battery(on)) => state.want_battery(on),
            None => state.tick(),
        }
    }
}

impl Loop<'_> {
    fn want(&mut self, wanted: Option<Wanted>) {
        let fresh = wanted.is_some() && self.wanted.is_none();
        self.wanted = wanted;
        let Some(wanted) = wanted else {
            self.meter = None;
            self.stats_due = None;
            return;
        };
        if self.meter.is_none() {
            self.meter = Meter::new(wanted);
        }
        let Some(meter) = &mut self.meter else {
            return;
        };
        meter.components(wanted.temperature);
        if fresh {
            // The first reading only sets a starting point. A real one follows soon.
            meter.measure(wanted);
            self.stats_due = Some(Instant::now() + Duration::from_millis(250));
        }
    }

    fn want_battery(&mut self, on: bool) {
        if !on {
            self.cells = None;
            self.battery_due = None;
            self.said = None;
            return;
        }
        if self.cells.is_none() {
            self.cells = Cells::new();
            self.battery_due = Some(Instant::now());
        }
        if self.cells.is_none() && self.said.is_none() {
            self.proxy.send(Message::Battery(None));
            self.said = Some(None);
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.stats_due.is_some_and(|due| due <= now)
            && let (Some(wanted), Some(meter)) = (self.wanted, &mut self.meter)
        {
            let snapshot = meter.measure(wanted);
            self.proxy.send(Message::Stats(Box::new(snapshot)));
            self.stats_due = Some(now + Duration::from_secs_f64(wanted.interval.max(0.25)));
        }
        if self.battery_due.is_some_and(|due| due <= now) {
            let info = self.cells.as_mut().and_then(Cells::read);
            if self.said.as_ref() != Some(&info) {
                self.proxy.send(Message::Battery(info.clone()));
                self.said = Some(info);
            }
            self.battery_due = Some(now + Duration::from_secs_f64(BATTERY_EVERY));
        }
    }
}

/// What is kept between measurements.
struct Meter {
    system: System,
    networks: Networks,
    disks: Disks,
    components: Option<Components>,
    /// When the network was read last.
    network_read: Instant,
    ticks: u32,
}

fn cpu_kind() -> CpuRefreshKind {
    CpuRefreshKind::nothing().with_usage().with_frequency()
}

/// Volumes that are the system's own business.
fn hidden_mount(mount: &str) -> bool {
    const HIDDEN: &[&str] = &[
        "/System/Volumes/",
        "/private/var/vm",
        "/boot",
        "/snap/",
        "/run/",
        "/dev",
        "/sys",
        "/proc",
    ];
    HIDDEN.iter().any(|prefix| mount.starts_with(prefix))
}

/// The name of a program. On Windows, all of them end with the same.
fn short(name: &str) -> &str {
    let end = name.len().saturating_sub(4);
    match name.split_at_checked(end) {
        Some((stem, end)) if end.eq_ignore_ascii_case(".exe") => stem,
        _ => name,
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

impl Meter {
    fn new(wanted: Wanted) -> Option<Self> {
        let refresh = RefreshKind::nothing()
            .with_cpu(cpu_kind())
            .with_memory(MemoryRefreshKind::everything());
        let mut meter = Self {
            system: System::new_with_specifics(refresh).ok()?,
            networks: Networks::new_with_refreshed_list().ok()?,
            disks: Disks::new_with_refreshed_list().ok()?,
            components: None,
            network_read: Instant::now(),
            ticks: 0,
        };
        meter.components(wanted.temperature);
        Some(meter)
    }

    /// Reads temperatures too, or stops doing so.
    fn components(&mut self, wanted: bool) {
        if wanted && self.components.is_none() {
            self.components = Components::new_with_refreshed_list().ok();
        } else if !wanted {
            self.components = None;
        }
    }

    fn measure(&mut self, wanted: Wanted) -> StatsSnapshot {
        self.ticks = self.ticks.wrapping_add(1);
        self.system.refresh_cpu_specifics(cpu_kind());
        self.system.refresh_memory();
        let cpus = self.system.cpus();
        let cpu = CpuSample {
            total: self.system.global_cpu_usage(),
            per_core: cpus.iter().map(sysinfo::Cpu::usage).collect(),
            frequency_mhz: cpus.first().map_or(0, sysinfo::Cpu::frequency),
        };
        let memory = MemorySample {
            used: self.system.used_memory(),
            total: self.system.total_memory(),
            available: self.system.available_memory(),
            swap_used: self.system.used_swap(),
            swap_total: self.system.total_swap(),
        };
        let network = self.network();
        if self.ticks % DISKS_EVERY == 1 {
            self.disks.refresh(true);
        }
        let disks = self
            .disks
            .iter()
            .filter(|disk| {
                disk.total_space() > 0 && !hidden_mount(&disk.mount_point().to_string_lossy())
            })
            .map(|disk| DiskInfo {
                name: disk.name().to_string_lossy().into_owned(),
                mount: disk.mount_point().to_string_lossy().into_owned(),
                total: disk.total_space(),
                available: disk.available_space(),
                removable: disk.is_removable(),
                kind: match disk.kind() {
                    DiskKind::SSD => "SSD",
                    DiskKind::HDD => "HDD",
                    _ => "",
                }
                .to_string(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
            })
            .collect();
        let temperatures = match &mut self.components {
            // Where there were none at first, asking again takes long each time. On
            // Windows, only administrators may read them.
            Some(components) if wanted.temperature && !components.is_empty() => {
                components.refresh(true);
                components
                    .iter()
                    .filter_map(|component| {
                        Some(Temperature {
                            label: component.label().to_string(),
                            celsius: component.temperature()?,
                        })
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let (process_count, top_processes) = if wanted.processes {
            self.processes()
        } else {
            (0, Vec::new())
        };
        StatsSnapshot {
            timestamp: unix_now(),
            cpu,
            memory,
            network,
            disks,
            battery: None,
            gpus: if wanted.gpu { gpu::read() } else { Vec::new() },
            temperatures,
            load_average: System::load_average()
                .map_or([0.0; 3], |load| [load.one, load.five, load.fifteen]),
            uptime: System::uptime().unwrap_or(0),
            process_count,
            top_processes,
        }
    }

    /// Bytes per second since the last measurement, over every interface but
    /// the loopback.
    fn network(&mut self) -> NetworkSample {
        self.networks.refresh(true);
        let elapsed = self.network_read.elapsed().as_secs_f64().max(0.001);
        self.network_read = Instant::now();
        let mut sample = NetworkSample::default();
        let (mut received, mut sent) = (0, 0);
        for (name, data) in &self.networks {
            if name.to_string_lossy().starts_with("lo") {
                continue;
            }
            received += data.received();
            sent += data.transmitted();
            sample.rx_total += data.total_received();
            sample.tx_total += data.total_transmitted();
        }
        sample.rx_bps = received as f64 / elapsed;
        sample.tx_bps = sent as f64 / elapsed;
        sample
    }

    /// How many processes there are, and the busiest of them.
    fn processes(&mut self) -> (usize, Vec<ProcessInfo>) {
        // Without that, Linux would list every thread as a process of its own.
        let kind = ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cpu()
            .with_memory()
            .with_exe(UpdateKind::OnlyIfNotSet);
        self.system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let cores = self.system.cpus().len().max(1) as f32;
        let mut all: Vec<ProcessInfo> = self
            .system
            .processes()
            .values()
            .map(|process| {
                // The name is cut short by the system; the program's file is not.
                let name = process
                    .exe()
                    .and_then(|exe| exe.file_name())
                    .unwrap_or(process.name())
                    .to_string_lossy();
                ProcessInfo {
                    pid: process.pid().as_u32(),
                    name: short(&name).to_owned(),
                    cpu: process.cpu_usage() / cores,
                    memory: process.memory(),
                }
            })
            .collect();
        let count = all.len();
        all.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        all.truncate(BUSIEST);
        (count, all)
    }
}

/// The battery, as the system reports it.
struct Cells {
    manager: starship_battery::Manager,
    battery: Option<starship_battery::Battery>,
}

impl Cells {
    fn new() -> Option<Self> {
        let manager = starship_battery::Manager::new().ok()?;
        Some(Self {
            manager,
            battery: None,
        })
    }

    /// Reads the first battery. `None` when there is none.
    fn read(&mut self) -> Option<BatteryInfo> {
        if self.battery.is_none() {
            self.battery = self.manager.batteries().ok()?.next()?.ok();
        }
        let battery = self.battery.as_mut()?;
        if self.manager.refresh(battery).is_err() {
            self.battery = None;
            return None;
        }
        let seconds =
            |time: Option<starship_battery::units::Time>| time.map(|time| time.value as u64);
        Some(BatteryInfo {
            percent: battery.state_of_charge().value * 100.0,
            state: match battery.state() {
                State::Charging => BatteryState::Charging,
                State::Discharging => BatteryState::Discharging,
                State::Full | State::Paused => BatteryState::Full,
                State::Empty => BatteryState::Empty,
                _ => BatteryState::Unknown,
            },
            time_to_full: seconds(battery.time_to_full()),
            time_to_empty: seconds(battery.time_to_empty()),
            health: Some(battery.state_of_health().value * 100.0),
            cycles: battery.cycle_count(),
            temperature: battery.temperature().map(|kelvin| kelvin.value - 273.15),
            power: Some(battery.energy_rate().value),
            vendor: battery.vendor().map(str::to_string),
            model: battery.model().map(str::to_string),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_own_volumes_are_left_out() {
        assert!(hidden_mount("/System/Volumes/Data"));
        assert!(hidden_mount("/boot/efi"));
        assert!(!hidden_mount("/"));
        assert!(!hidden_mount("/Volumes/Backup"));
        assert!(!hidden_mount("/home"));
    }

    #[test]
    fn threads_are_not_processes() {
        let wanted = Wanted {
            interval: 1.0,
            processes: true,
            temperature: false,
            gpu: false,
        };
        let mut meter = Meter::new(wanted).expect("something can be measured");
        let (stop, waits) = channel::<()>();
        let other = thread::spawn(move || waits.recv().ok());
        let (count, busiest) = meter.processes();
        assert!(count > 0 && busiest.len() <= BUSIEST);
        let mut all = meter.system.processes().values();
        // The kernel has processes that are called threads.
        assert!(all.all(|process| process.thread_kind() != Some(sysinfo::ThreadKind::Userland)));
        drop(stop);
        other.join().unwrap();
    }

    #[test]
    fn programs_are_named_without_their_ending() {
        for (name, shown) in [
            ("explorer.exe", "explorer"),
            ("Setup.EXE", "Setup"),
            ("Finder", "Finder"),
            ("exe", "exe"),
            ("läuft", "läuft"),
            ("", ""),
        ] {
            assert_eq!(short(name), shown);
        }
    }
}
