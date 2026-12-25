//! Reads what the preview of a copy shows, on a thread that is there while it is needed.

use oriel_core::clipboard::ClipContent;
use oriel_draw::Picture;
use oriel_platform::{Message, Proxy};
use oriel_ui::Peek;
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// What to read next, and whether there is a thread for that.
#[derive(Default)]
struct Desk {
    next: Option<Task>,
    busy: bool,
}

struct Task {
    entry: u64,
    content: ClipContent,
    /// The most pixels of a picture that are needed, across and down.
    side: usize,
}

/// Whoever goes through a list quickly only waits for the last of it: what was asked for
/// before and has not begun is left out.
#[derive(Default)]
pub struct Peeks(Arc<Mutex<Desk>>);

impl Peeks {
    /// Has an entry read, which comes as a [`Message::Peeked`]. Text has nothing to read.
    pub fn read(&self, entry: u64, content: &ClipContent, side: usize, proxy: Proxy) {
        if matches!(content, ClipContent::Text { .. }) {
            return;
        }
        let mut desk = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        desk.next = Some(Task {
            entry,
            content: content.clone(),
            side,
        });
        if !desk.busy {
            let shared = self.0.clone();
            let work = move || work(&shared, &proxy);
            let thread = thread::Builder::new().name("previews".into()).spawn(work);
            desk.busy = thread.is_ok();
        }
    }
}

fn work(desk: &Mutex<Desk>, proxy: &Proxy) {
    loop {
        let next = {
            let mut desk = desk.lock().unwrap_or_else(PoisonError::into_inner);
            let next = desk.next.take();
            desk.busy = next.is_some();
            next
        };
        let Some(task) = next else { return };
        proxy.send(Message::Peeked(read(&task)));
    }
}

fn read(task: &Task) -> Peek {
    let mut peek = Peek {
        entry: task.entry,
        ..Peek::default()
    };
    match &task.content {
        ClipContent::Text { .. } => {}
        ClipContent::Image { path, .. } => {
            peek.picture = Picture::open(Path::new(path), task.side);
        }
        ClipContent::Files { paths } => {
            let size = |path: &String| {
                let about = fs::metadata(path).ok().filter(fs::Metadata::is_file);
                about.map(|about| about.len())
            };
            peek.sizes = paths.iter().map(size).collect();
        }
    }
    peek
}
