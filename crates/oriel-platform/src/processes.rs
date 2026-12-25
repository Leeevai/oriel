//! Which processes keep the processor busy.

use oriel_core::stats::ProcessInfo;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use sysinfo::System;

/// Remembers for how long every process has run, on all cores together.
#[derive(Default)]
pub(crate) struct Processes {
    run: HashMap<u32, Duration>,
    read: Option<Instant>,
}

impl Processes {
    /// How many there are, and those that used the processor most since the last time.
    pub fn read(&mut self, system: &mut System, most: usize) -> (usize, Vec<ProcessInfo>) {
        let now = Instant::now();
        let last = self.read.replace(now);
        // The first time only sets a starting point.
        let passed = last.map_or(f64::INFINITY, |last| (now - last).as_secs_f64());
        let whole = passed * system.cpus().len().max(1) as f64;
        let (count, run) = os::all(system);
        let mut shares: Vec<_> = run
            .iter()
            .map(|(id, run)| {
                // A new one has done everything since the last time.
                let before = self.run.get(id).copied().unwrap_or_default();
                let share = run.saturating_sub(before).as_secs_f64() / whole;
                (*id, (share.min(1.0) * 100.0) as f32)
            })
            .collect();
        self.run = run;
        shares.sort_unstable_by(|(_, a), (_, b)| b.total_cmp(a));
        shares.truncate(most);
        let ids: Vec<_> = shares.iter().map(|(id, _)| *id).collect();
        os::prepare(system, &ids);
        let named = shares.into_iter().filter_map(|(pid, cpu)| {
            let name = os::name(system, pid)?;
            Some(ProcessInfo { pid, name, cpu })
        });
        (count, named.collect())
    }
}

/// Whether a file has a name that says something. Some only have a version.
fn tells(name: &str) -> bool {
    name.chars().any(char::is_alphabetic)
}

/// There are hundreds of processes, so nothing is read but the time they have run.
#[cfg(target_os = "macos")]
mod os {
    use super::{Duration, HashMap, System, tells};
    use std::{
        ffi::{OsStr, c_int},
        mem,
        os::unix::ffi::OsStrExt,
        path::Path,
        ptr,
    };
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};

    /// How many there are, and how long those have run that tell. These are the ones of
    /// the same user.
    pub fn all(_: &mut System) -> (usize, HashMap<u32, Duration>) {
        let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
        // A few may start in the meantime.
        let mut ids = vec![0; usize::try_from(count).unwrap_or(0) + 32];
        let size = mem::size_of_val(ids.as_slice()) as c_int;
        let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), size) };
        ids.truncate(usize::try_from(count).unwrap_or(0));
        let run = ids.iter().filter_map(|&id| Some((id as u32, run(id)?)));
        (ids.len(), run.collect())
    }

    fn run(id: c_int) -> Option<Duration> {
        let mut info: libc::proc_taskinfo = unsafe { mem::zeroed() };
        let size = size_of::<libc::proc_taskinfo>() as c_int;
        let to = (&raw mut info).cast();
        let read = unsafe { libc::proc_pidinfo(id, libc::PROC_PIDTASKINFO, 0, to, size) };
        (read == size).then(|| time(info.pti_total_user + info.pti_total_system))
    }

    /// The clock of the processor counts in steps of its own.
    fn time(steps: u64) -> Duration {
        let mut base = mach2::mach_time::mach_timebase_info { numer: 1, denom: 1 };
        unsafe { mach2::mach_time::mach_timebase_info(&raw mut base) };
        let time = u128::from(steps) * u128::from(base.numer) / u128::from(base.denom.max(1));
        Duration::from_nanos(time as u64)
    }

    pub fn prepare(_: &mut System, _: &[u32]) {}

    pub fn name(system: &mut System, id: u32) -> Option<String> {
        let mut path = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let (to, size) = (path.as_mut_ptr().cast(), path.len() as u32);
        let length = unsafe { libc::proc_pidpath(id as c_int, to, size) };
        let path = path.get(..usize::try_from(length).ok()?)?;
        let name = Path::new(OsStr::from_bytes(path)).file_name()?;
        let name = name.to_string_lossy();
        if tells(&name) {
            return Some(name.into_owned());
        }
        // The name that it was started with may be another one.
        let id = Pid::from_u32(id);
        let kind = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[id]), false, kind);
        Some(system.process(id)?.name().to_string_lossy().into_owned())
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    use super::{Duration, HashMap, System, tells};
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};

    /// How many there are, and how long they have run.
    pub fn all(system: &mut System) -> (usize, HashMap<u32, Duration>) {
        // Without that, Linux would list every thread as a process of its own.
        let kind = ProcessRefreshKind::nothing().without_tasks().with_cpu();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let all = system.processes().values().map(|process| {
            let run = Duration::from_millis(process.accumulated_cpu_time());
            (process.pid().as_u32(), run)
        });
        let all: HashMap<_, _> = all.collect();
        (all.len(), all)
    }

    /// Finds the files of a few programs. Linux cuts their names short, but not those of
    /// the files.
    pub fn prepare(system: &mut System, ids: &[u32]) {
        if cfg!(target_os = "linux") {
            let ids: Vec<_> = ids.iter().copied().map(Pid::from_u32).collect();
            let kind = ProcessRefreshKind::nothing().without_tasks();
            let kind = kind.with_exe(UpdateKind::OnlyIfNotSet);
            system.refresh_processes_specifics(ProcessesToUpdate::Some(&ids), false, kind);
        }
    }

    pub fn name(system: &mut System, id: u32) -> Option<String> {
        let process = system.process(Pid::from_u32(id))?;
        let file = process.exe().and_then(|file| file.file_name());
        let file = file.map(|name| name.to_string_lossy());
        let name = process.name().to_string_lossy();
        let name = file.filter(|name| tells(name)).unwrap_or(name);
        Some(short(&name).to_owned())
    }

    /// The name of a program. On Windows, all of them end with the same.
    fn short(name: &str) -> &str {
        let end = name.len().saturating_sub(4);
        match name.split_at_checked(end) {
            Some((stem, end)) if end.eq_ignore_ascii_case(".exe") => stem,
            _ => name,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn threads_are_not_processes() {
            let (stop, waits) = std::sync::mpsc::channel::<()>();
            let other = std::thread::spawn(move || waits.recv().ok());
            let mut system = System::new().unwrap();
            assert!(all(&mut system).0 > 0);
            let mut processes = system.processes().values();
            // The kernel has processes that are called threads.
            let thread = Some(sysinfo::ThreadKind::Userland);
            assert!(processes.all(|process| process.thread_kind() != thread));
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{hint, process};
    use sysinfo::{CpuRefreshKind, RefreshKind};

    #[test]
    fn a_busy_process_is_found_at_once() {
        let cpu = CpuRefreshKind::nothing().with_usage();
        let refresh = RefreshKind::nothing().with_cpu(cpu);
        let mut system = System::new_with_specifics(refresh).unwrap();
        let mut processes = Processes::default();
        let (count, all) = processes.read(&mut system, usize::MAX);
        assert!(count > 0);
        assert!(all.iter().all(|process| process.cpu == 0.0), "{all:?}");
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(400) {
            hint::spin_loop();
        }
        let (_, all) = processes.read(&mut system, usize::MAX);
        let this = all.iter().find(|one| one.pid == process::id());
        let this = this.expect("it is one of them");
        let core = 100.0 / system.cpus().len() as f32;
        assert!(this.cpu > core * 0.2, "{this:?}, a core is {core}%");
        assert!(this.name.contains("oriel"), "{this:?}");
        assert!(all.is_sorted_by(|a, b| a.cpu >= b.cpu));
        assert_eq!(processes.read(&mut system, 3).1.len(), 3);
    }

    #[test]
    fn a_version_is_not_a_name() {
        assert!(tells("Finder") && tells("7zip") && tells("時計"));
        assert!(!tells("2.1.357") && !tells(""));
    }
}
