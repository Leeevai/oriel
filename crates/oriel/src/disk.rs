//! Work with files that nothing waits for.
//!
//! A slow disk or a virus scanner can take a second for a few lines of text, and the panel
//! must not stand still for that long.

use crate::files;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

/// Does one thing after another, in the order in which they were asked for. Its thread is
/// only there while there is something to do.
#[derive(Clone, Default)]
pub struct Disk(Arc<Shared>);

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    /// Told whenever the thread is done with something.
    done: Condvar,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Task>,
    /// Whether there is a thread.
    works: bool,
    /// Whether the end of the program has to wait for what it does right now.
    matters: bool,
    /// Whether the program ends.
    ends: bool,
}

struct Task {
    /// The file, if this only writes one.
    file: Option<PathBuf>,
    /// Whether it has to be done before the program ends.
    matters: bool,
    work: Box<dyn FnOnce() + Send>,
}

impl Disk {
    /// One that does everything at once, for tests that look at files.
    #[cfg(test)]
    pub fn at_once() -> Self {
        let disk = Self::default();
        disk.finish();
        disk
    }

    /// Keeps it busy until somebody sends a word. Returns once it is.
    #[cfg(test)]
    pub fn hold(&self, matters: bool) -> std::sync::mpsc::Sender<()> {
        use std::{sync::mpsc::channel, time::Duration};
        const PATIENCE: Duration = Duration::from_secs(20);
        let (go, waits) = channel::<()>();
        let (begin, begun) = channel();
        let work = move || {
            begin.send(()).ok();
            waits.recv_timeout(PATIENCE).ok();
        };
        if matters {
            self.later(work);
        } else {
            self.meanwhile(work);
        }
        begun.recv_timeout(PATIENCE).unwrap();
        go
    }

    /// Writes a file. If the same one still waits to be written, only the new text is.
    /// `lost` is called when it could not be written.
    pub fn write(&self, path: &Path, text: String, lost: impl FnOnce() + Send + 'static) {
        let file = path.to_owned();
        let work = move || {
            if let Err(error) = files::write(&file, &text) {
                eprintln!("oriel: could not write {}: {error}", file.display());
                lost();
            }
        };
        self.add(Task {
            file: Some(path.to_owned()),
            matters: true,
            work: Box::new(work),
        });
    }

    /// Does something that has to be done before the program ends.
    pub fn later(&self, work: impl FnOnce() + Send + 'static) {
        self.add(Task {
            file: None,
            matters: true,
            work: Box::new(work),
        });
    }

    /// Does something that is of no use any more once the program ends.
    pub fn meanwhile(&self, work: impl FnOnce() + Send + 'static) {
        self.add(Task {
            file: None,
            matters: false,
            work: Box::new(work),
        });
    }

    /// Waits until everything that matters is done. From then on, there is no thread, and
    /// whoever asks for something waits for it.
    pub fn finish(&self) {
        let mut queue = self.0.lock();
        queue.ends = true;
        while queue.works && queue.matters {
            let woken = self.0.done.wait(queue);
            queue = woken.unwrap_or_else(PoisonError::into_inner);
        }
        let left = std::mem::take(&mut queue.waiting);
        drop(queue);
        left.into_iter()
            .filter(|task| task.matters)
            .for_each(|task| (task.work)());
    }

    fn add(&self, task: Task) {
        let mut queue = self.0.lock();
        if queue.ends {
            drop(queue);
            return (task.work)();
        }
        if task.file.is_some() {
            // Whatever comes in between may need the file as it was then.
            let writes = queue.waiting.iter().rev().take_while(|t| t.file.is_some());
            let first = queue.waiting.len() - writes.count();
            let mut later = queue.waiting.split_off(first);
            later.retain(|other| other.file != task.file);
            queue.waiting.append(&mut later);
        }
        queue.waiting.push_back(task);
        if queue.works {
            return;
        }
        let shared = self.0.clone();
        let thread = thread::Builder::new().name("files".into());
        queue.works = thread.spawn(move || shared.work()).is_ok();
        if !queue.works {
            let all = std::mem::take(&mut queue.waiting);
            drop(queue);
            all.into_iter().for_each(|task| (task.work)());
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does what waits, until nothing does.
    fn work(&self) {
        let mut queue = self.lock();
        loop {
            let task = if queue.ends {
                None
            } else {
                queue.waiting.pop_front()
            };
            queue.works = task.is_some();
            queue.matters = task.as_ref().is_some_and(|task| task.matters);
            self.done.notify_all();
            let Some(task) = task else {
                return;
            };
            drop(queue);
            (task.work)();
            queue = self.lock();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::mpsc::{Receiver, Sender, channel},
        time::Duration,
    };

    const PATIENCE: Duration = Duration::from_secs(20);

    fn folder(name: &str) -> PathBuf {
        let name = format!("oriel-disk-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::remove_dir_all(&folder).ok();
        folder
    }

    /// Notes what is done, in this order.
    fn note(disk: &Disk, notes: &Sender<String>, what: &str) {
        let (notes, what) = (notes.clone(), what.to_owned());
        disk.later(move || notes.send(what).unwrap());
    }

    fn all(notes: &Receiver<String>) -> Vec<String> {
        notes.try_iter().collect()
    }

    #[test]
    fn nobody_waits_and_the_order_stays() {
        let (disk, (notes, seen)) = (Disk::default(), channel());
        let go = disk.hold(true);
        for number in 0..50 {
            note(&disk, &notes, &number.to_string());
        }
        assert!(all(&seen).is_empty(), "this went on although it is busy");
        go.send(()).unwrap();
        disk.finish();
        let order: Vec<_> = (0..50).map(|number| number.to_string()).collect();
        assert_eq!(all(&seen), order);
    }

    #[test]
    fn of_what_waits_for_a_file_only_the_last_is_written() {
        let folder = folder("last");
        let (one, two) = (folder.join("one"), folder.join("two"));
        let (disk, (notes, seen)) = (Disk::default(), channel());
        let go = disk.hold(true);
        // A folder cannot be written, so whoever wants to write it is heard of.
        fs::create_dir_all(folder.join("three/full")).unwrap();
        for text in ["a", "b"] {
            let notes = notes.clone();
            let lost = move || notes.send(format!("lost {text}")).unwrap();
            disk.write(&folder.join("three"), text.into(), lost);
        }
        disk.write(&one, "first".into(), || {});
        disk.write(&two, "other".into(), || {});
        let (from, notes) = (one.clone(), notes.clone());
        disk.later(move || notes.send(fs::read_to_string(from).unwrap()).unwrap());
        disk.write(&one, "second".into(), || {});
        disk.write(&one, "third".into(), || {});
        go.send(()).unwrap();
        disk.finish();
        assert_eq!(all(&seen), ["lost b", "first"], "what is between counts");
        assert_eq!(fs::read_to_string(&one).unwrap(), "third");
        assert_eq!(fs::read_to_string(&two).unwrap(), "other");
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_end_waits_for_what_matters_and_for_nothing_else() {
        let (disk, (notes, seen)) = (Disk::default(), channel());
        // As if a folder far away did not answer.
        let far = disk.hold(false);
        note(&disk, &notes, "written");
        let read = notes.clone();
        disk.meanwhile(move || read.send("read".into()).unwrap());
        note(&disk, &notes, "removed");
        disk.finish();
        assert_eq!(all(&seen), ["written", "removed"]);
        note(&disk, &notes, "late");
        assert_eq!(all(&seen), ["late"], "it is done at once now");
        far.send(()).unwrap();
    }

    #[test]
    fn the_end_waits_for_what_has_begun() {
        let (disk, (notes, seen)) = (Disk::default(), channel());
        let (begin, begun) = channel();
        let slow = notes.clone();
        disk.later(move || {
            begin.send(()).unwrap();
            thread::sleep(Duration::from_millis(80));
            slow.send("slow".into()).unwrap();
        });
        begun.recv_timeout(PATIENCE).unwrap();
        note(&disk, &notes, "next");
        disk.finish();
        assert_eq!(all(&seen), ["slow", "next"]);
    }

    #[test]
    fn the_thread_ends_when_there_is_nothing_to_do() {
        let (disk, (notes, seen)) = (Disk::default(), channel());
        for round in ["one", "two"] {
            note(&disk, &notes, round);
            assert_eq!(seen.recv_timeout(PATIENCE).unwrap(), round);
            let mut queue = disk.0.lock();
            while queue.works {
                let (woken, late) = disk.0.done.wait_timeout(queue, PATIENCE).unwrap();
                assert!(!late.timed_out(), "it is still there");
                queue = woken;
            }
        }
        drop(notes);
        // Nobody else holds what they share, so there is no thread any more.
        let gone = (0..400).any(|_| {
            thread::sleep(Duration::from_millis(5));
            Arc::strong_count(&disk.0) == 1
        });
        assert!(gone);
    }
}
