//! Measures the computer on its own thread, only while something shows it.

use crate::{
    Message, Proxy, Wanted, battery::Cells, drives::Drives, gpu, heat::Heat, processes::Processes,
};
use oriel_core::stats::{BatteryInfo, CpuSample, DiskInfo, Flow, MemorySample, StatsSnapshot};
use std::{
    collections::VecDeque,
    net::{Ipv4Addr, UdpSocket},
    path::Path,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

/// How often the battery is read, in seconds.
const BATTERY_EVERY: f64 = 30.0;
/// When it is read again after the charger came or went, in seconds. It may need a moment
/// to notice.
const BATTERY_NOTICES: [f64; 3] = [1.0, 3.0, 10.0];
/// How often somebody looks whether there is one now.
const BATTERY_SEARCHED_EVERY: f64 = 600.0;
/// Disks change slowly: they are read every so many measurements.
const DISKS_EVERY: u32 = 10;
/// How many of the busiest processes are reported.
const BUSIEST: usize = 10;

enum Command {
    Stats(Option<Wanted>),
    Battery(bool),
    CheckBattery,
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

    /// Reads the battery now, if it is watched.
    pub fn check_battery(&self) {
        self.commands.send(Command::CheckBattery).ok();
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
    /// When it is to be read after that, because of the charger.
    battery_again: VecDeque<Instant>,
    /// What was said about the battery last.
    said: Option<Option<BatteryInfo>>,
}

fn run(inbox: &Receiver<Command>, proxy: &Proxy) {
    let mut state = Loop::new(proxy);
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
            Some(Command::CheckBattery) => state.check_battery(Instant::now()),
            None => state.tick(Instant::now()),
        }
    }
}

impl<'a> Loop<'a> {
    fn new(proxy: &'a Proxy) -> Self {
        Self {
            proxy,
            wanted: None,
            meter: None,
            cells: None,
            stats_due: None,
            battery_due: None,
            battery_again: VecDeque::new(),
            said: None,
        }
    }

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
        meter.heat(wanted.temperature);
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
            self.battery_again.clear();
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

    /// The charger came or went.
    fn check_battery(&mut self, now: Instant) {
        if self.cells.is_some() {
            self.battery_due = Some(now);
            let later = BATTERY_NOTICES.map(|wait| now + Duration::from_secs_f64(wait));
            self.battery_again = later.into();
        }
    }

    fn tick(&mut self, now: Instant) {
        if self.stats_due.is_some_and(|due| due <= now)
            && let (Some(wanted), Some(meter)) = (self.wanted, &mut self.meter)
        {
            let snapshot = meter.measure(wanted);
            self.proxy.send(Message::Stats(Box::new(snapshot)));
            self.stats_due = Some(now + Duration::from_secs_f64(wanted.interval.max(0.25)));
        }
        if self.battery_due.is_some_and(|due| due <= now) {
            let info = self.cells.as_ref().and_then(Cells::read);
            let every = if info.is_some() {
                BATTERY_EVERY
            } else {
                BATTERY_SEARCHED_EVERY
            };
            if self.said.as_ref() != Some(&info) {
                self.proxy.send(Message::Battery(info.clone()));
                self.said = Some(info);
            }
            let usual = now + Duration::from_secs_f64(every);
            self.battery_due = Some(self.battery_again.pop_front().unwrap_or(usual));
        }
    }
}

/// What is kept between measurements.
struct Meter {
    system: System,
    networks: Networks,
    disks: Disks,
    processes: Processes,
    drives: Drives,
    heat: Option<Heat>,
    /// When the network was read last.
    network_read: Instant,
    ticks: u32,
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

impl Meter {
    fn new(wanted: Wanted) -> Option<Self> {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_usage())
            .with_memory(MemoryRefreshKind::everything());
        let mut meter = Self {
            system: System::new_with_specifics(refresh).ok()?,
            networks: Networks::new_with_refreshed_list().ok()?,
            disks: Disks::new_with_refreshed_list().ok()?,
            processes: Processes::default(),
            drives: Drives::default(),
            heat: None,
            network_read: Instant::now(),
            ticks: 0,
        };
        meter.heat(wanted.temperature);
        Some(meter)
    }

    /// Reads the temperature too, or stops doing so.
    fn heat(&mut self, wanted: bool) {
        if wanted && self.heat.is_none() {
            self.heat = Heat::new();
        } else if !wanted {
            self.heat = None;
        }
    }

    fn measure(&mut self, wanted: Wanted) -> StatsSnapshot {
        self.ticks = self.ticks.wrapping_add(1);
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        let cpus = self.system.cpus();
        let cpu = CpuSample {
            total: self.system.global_cpu_usage(),
            per_core: cpus.iter().map(sysinfo::Cpu::usage).collect(),
        };
        let memory = MemorySample {
            used: self.system.used_memory(),
            total: self.system.total_memory(),
            available: self.system.available_memory(),
            swap_used: self.system.used_swap(),
            swap_total: self.system.total_swap(),
        };
        let (network, traffic) = self.network();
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
            })
            .collect();
        let heat = self.heat.as_mut();
        let temperature = heat.and_then(|heat| heat.read(wanted.interval));
        let (process_count, top_processes) = if wanted.processes {
            self.processes.read(&mut self.system, BUSIEST)
        } else {
            (0, Vec::new())
        };
        StatsSnapshot {
            cpu,
            memory,
            network,
            traffic,
            address: wanted.address.then(address).flatten(),
            disks,
            drives: wanted.drives.then(|| self.drives.read()).flatten(),
            gpus: if wanted.gpu { gpu::read() } else { Vec::new() },
            temperature,
            load: load(),
            uptime: System::uptime().unwrap_or(0),
            process_count,
            top_processes,
        }
    }

    /// Bytes per second since the last measurement, and bytes since the start.
    fn network(&mut self) -> (Flow, Flow) {
        self.networks.refresh(true);
        let elapsed = self.network_read.elapsed().as_secs_f64().max(0.001);
        self.network_read = Instant::now();
        let (mut flow, mut all) = (Flow::default(), Flow::default());
        for (name, data) in &self.networks {
            if counts(&name.to_string_lossy()) {
                flow.incoming += data.received() as f64 / elapsed;
                flow.outgoing += data.transmitted() as f64 / elapsed;
                all.incoming += data.total_received() as f64;
                all.outgoing += data.total_transmitted() as f64;
            }
        }
        (flow, all)
    }
}

/// Whether nothing else counts what goes through a network. What goes through a tunnel or a
/// bridge also goes through the network that it is made of.
fn counts(network: &str) -> bool {
    if cfg!(target_os = "linux") {
        let network = Path::new("/sys/class/net").join(network);
        return network.join("device").exists();
    }
    let others: &[&str] = if cfg!(windows) {
        &["vEthernet", "Loopback"]
    } else {
        &[
            "lo", "utun", "ipsec", "ppp", "gif", "stf", "bridge", "vmnet", "vmenet",
        ]
    };
    !others.iter().any(|other| network.starts_with(other))
}

/// The address that others in the network see. Nothing is sent to find it out.
fn address() -> Option<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Nobody has this address, which is for examples only. The system answers with the one
    // that it would send from.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

/// The averages that Unix has always had. Windows has none.
fn load() -> Option<[f32; 3]> {
    let load = System::load_average().ok()?;
    Some([load.one, load.five, load.fifteen].map(|load| load as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_through_a_tunnel_counts_once() {
        let (real, others) = if cfg!(target_os = "macos") {
            (&["en0", "en12", "awdl0"][..], &["lo0", "utun3", "bridge0"])
        } else if cfg!(windows) {
            let others = &[
                "vEthernet (WSL)",
                "Loopback Pseudo-Interface 1",
                "vEthernet",
            ];
            (&["Ethernet", "Wi-Fi", "Local Area Connection"][..], others)
        } else {
            // Which ones are real depends on the computer.
            (&[][..], &["lo", "tun0", "docker0"])
        };
        assert!(real.iter().all(|name| counts(name)));
        assert!(!others.iter().any(|name| counts(name)));
    }

    #[test]
    fn a_battery_has_time_to_notice_the_charger() {
        let (proxy, start) = (Proxy::new(|_| {}), Instant::now());
        let mut state = Loop::new(&proxy);
        state.check_battery(start);
        assert_eq!(state.battery_due, None, "nobody wants to know");
        state.want_battery(true);
        state.check_battery(start);
        let mut read = Vec::new();
        while let Some(due) = state
            .battery_due
            .filter(|due| (*due - start).as_secs() < 30)
        {
            read.push((due - start).as_secs());
            state.tick(due);
        }
        assert_eq!(read, [0, 1, 3, 10], "and then as seldom as ever");
        state.want_battery(false);
        assert_eq!(state.battery_due, None);
    }

    #[test]
    fn the_address_is_one_that_others_can_use() {
        // A computer without a network has none.
        if let Some(address) = address() {
            let address: Ipv4Addr = address.parse().unwrap();
            assert!(!address.is_unspecified() && !address.is_loopback());
        }
    }

    #[test]
    fn the_systems_own_volumes_are_left_out() {
        assert!(hidden_mount("/System/Volumes/Data"));
        assert!(hidden_mount("/boot/efi"));
        assert!(!hidden_mount("/"));
        assert!(!hidden_mount("/Volumes/Backup"));
        assert!(!hidden_mount("/home"));
    }
}
