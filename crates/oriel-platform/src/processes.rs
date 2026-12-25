//! Which processes keep the processor busy.

use oriel_core::stats::ProcessInfo;

/// Leaves those that use the processor most, the busiest first.
fn busiest<T>(all: &mut Vec<(T, f32)>, most: usize) {
    all.sort_unstable_by(|(_, a), (_, b)| b.total_cmp(a));
    all.truncate(most);
}

/// Whether a file has a name that says something. Some only have a version.
fn tells(name: &str) -> bool {
    name.chars().any(char::is_alphabetic)
}

#[cfg(target_os = "macos")]
mod system {
    use super::{ProcessInfo, busiest, tells};
    use std::{
        collections::HashMap,
        ffi::{OsStr, c_int},
        mem,
        os::unix::ffi::OsStrExt,
        path::Path,
        ptr,
        time::Instant,
    };
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    /// Remembers for how long every process has run. That is all that is read about
    /// each of them, since there are hundreds.
    #[derive(Default)]
    pub(crate) struct Processes {
        /// In nanoseconds.
        run: HashMap<c_int, u64>,
        read: Option<Instant>,
    }

    impl Processes {
        /// How many there are, and those that used the processor most since the last time.
        pub fn read(&mut self, system: &mut System, most: usize) -> (usize, Vec<ProcessInfo>) {
            let now = Instant::now();
            let passed = self.read.replace(now).map(|last| now - last);
            let whole = passed.map_or(0.0, |passed| passed.as_nanos() as f64)
                * system.cpus().len().max(1) as f64;
            let ids = all();
            // Only those of the same user tell.
            let run: HashMap<_, _> = ids.iter().filter_map(|&id| Some((id, run(id)?))).collect();
            let mut shares: Vec<_> = run
                .iter()
                .map(|(id, run)| {
                    // A new one has done everything since the last time.
                    let unknown = if passed.is_some() { 0 } else { *run };
                    let before = self.run.get(id).copied().unwrap_or(unknown);
                    let share = run.saturating_sub(before) as f64 / whole.max(1.0);
                    (*id, (share.min(1.0) * 100.0) as f32)
                })
                .collect();
            self.run = run;
            busiest(&mut shares, most);
            let named = shares.into_iter().filter_map(|(id, cpu)| {
                Some(ProcessInfo {
                    pid: id.unsigned_abs(),
                    name: name(id, system)?,
                    cpu,
                })
            });
            (ids.len(), named.collect())
        }
    }

    fn all() -> Vec<c_int> {
        let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
        // A few may start in the meantime.
        let mut ids = vec![0; usize::try_from(count).unwrap_or(0) + 32];
        let size = mem::size_of_val(ids.as_slice()) as c_int;
        let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), size) };
        ids.truncate(usize::try_from(count).unwrap_or(0));
        ids
    }

    /// For how long a process has run on all cores together, in nanoseconds.
    fn run(id: c_int) -> Option<u64> {
        let mut info: libc::proc_taskinfo = unsafe { mem::zeroed() };
        let size = size_of::<libc::proc_taskinfo>() as c_int;
        let to = (&raw mut info).cast();
        let read = unsafe { libc::proc_pidinfo(id, libc::PROC_PIDTASKINFO, 0, to, size) };
        (read == size).then(|| nanoseconds(info.pti_total_user + info.pti_total_system))
    }

    /// The clock of the processor counts in steps of its own.
    fn nanoseconds(steps: u64) -> u64 {
        let mut base = mach2::mach_time::mach_timebase_info { numer: 1, denom: 1 };
        unsafe { mach2::mach_time::mach_timebase_info(&raw mut base) };
        (u128::from(steps) * u128::from(base.numer) / u128::from(base.denom.max(1))) as u64
    }

    fn name(id: c_int, system: &mut System) -> Option<String> {
        let mut path = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let length = unsafe { libc::proc_pidpath(id, path.as_mut_ptr().cast(), path.len() as u32) };
        let path = path.get(..usize::try_from(length).ok()?)?;
        let name = Path::new(OsStr::from_bytes(path)).file_name()?;
        let name = name.to_string_lossy();
        if tells(&name) {
            return Some(name.into_owned());
        }
        // The name that it was started with may be another one.
        let id = Pid::from_u32(id.unsigned_abs());
        let kind = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[id]), false, kind);
        Some(system.process(id)?.name().to_string_lossy().into_owned())
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::{ProcessInfo, busiest, tells};
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    #[derive(Default)]
    pub(crate) struct Processes {}

    impl Processes {
        /// How many there are, and those that used the processor most since the last time.
        pub fn read(&mut self, system: &mut System, most: usize) -> (usize, Vec<ProcessInfo>) {
            // Without that, Linux would list every thread as a process of its own.
            let kind = ProcessRefreshKind::nothing().without_tasks();
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind.with_cpu());
            let processes = system.processes().values();
            let mut shares: Vec<_> = processes
                .map(|process| (process.pid(), process.cpu_usage()))
                .collect();
            let count = shares.len();
            busiest(&mut shares, most);
            if cfg!(target_os = "linux") {
                // Linux cuts their names short, but not those of the programs' files.
                let ids: Vec<_> = shares.iter().map(|(id, _)| *id).collect();
                let kind = kind.with_exe(UpdateKind::OnlyIfNotSet);
                system.refresh_processes_specifics(ProcessesToUpdate::Some(&ids), false, kind);
            }
            let cores = system.cpus().len().max(1) as f32;
            let named = shares.into_iter().filter_map(|(id, cpu)| {
                let process = system.process(id)?;
                let file = process.exe().and_then(|file| file.file_name());
                let file = file.map(|name| name.to_string_lossy());
                let name = process.name().to_string_lossy();
                let name = file.filter(|name| tells(name)).unwrap_or(name);
                Some(ProcessInfo {
                    pid: id.as_u32(),
                    name: short(&name).to_owned(),
                    cpu: cpu / cores,
                })
            });
            (count, named.collect())
        }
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
            Processes::default().read(&mut system, 1);
            let mut all = system.processes().values();
            // The kernel has processes that are called threads.
            let thread = Some(sysinfo::ThreadKind::Userland);
            assert!(all.all(|process| process.thread_kind() != thread));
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

pub(crate) use system::Processes;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use sysinfo::{CpuRefreshKind, RefreshKind, System};

    #[test]
    fn a_busy_process_is_found() {
        let cpu = CpuRefreshKind::nothing().with_usage();
        let refresh = RefreshKind::nothing().with_cpu(cpu);
        let mut system = System::new_with_specifics(refresh).unwrap();
        let mut processes = Processes::default();
        let (count, _) = processes.read(&mut system, 1);
        assert!(count > 0);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(400) {
            std::hint::spin_loop();
        }
        system.refresh_cpu_specifics(cpu);
        let (_, all) = processes.read(&mut system, usize::MAX);
        let this = all
            .iter()
            .find(|process| process.pid == std::process::id())
            .expect("this one runs");
        let core = 100.0 / system.cpus().len() as f32;
        assert!(this.cpu > core * 0.2, "{this:?}, a core is {core}%");
        assert!(this.name.contains("oriel"), "{this:?}");
        assert!(all.is_sorted_by(|a, b| a.cpu >= b.cpu));
        assert_eq!(processes.read(&mut system, 3).1.len(), 3);
    }
}
