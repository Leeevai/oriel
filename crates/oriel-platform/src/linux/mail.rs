//! Letters from one thread to another, which can be waited for together with
//! everything else a thread waits for.

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use std::{
    io::{Read, Write},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

/// Two ends of a queue.
pub(crate) fn mailbox<T>() -> Result<(Post<T>, Inbox<T>), String> {
    let (queue, letters) = channel();
    let (ring, bell) = UnixStream::pair().map_err(|error| error.to_string())?;
    for end in [&ring, &bell] {
        end.set_nonblocking(true)
            .map_err(|error| error.to_string())?;
    }
    let ring = Arc::new(ring);
    Ok((Post { queue, ring }, Inbox { letters, bell }))
}

/// Where letters are thrown in, from any thread.
pub(crate) struct Post<T> {
    queue: Sender<T>,
    ring: Arc<UnixStream>,
}

// Letters themselves need not be cloned for that.
impl<T> Clone for Post<T> {
    fn clone(&self) -> Self {
        Self {
            queue: self.queue.clone(),
            ring: self.ring.clone(),
        }
    }
}

impl<T> Post<T> {
    pub fn send(&self, letter: T) {
        if self.queue.send(letter).is_ok() {
            // When the pipe is full, it rings already.
            let _ = (&*self.ring).write(&[1]);
        }
    }

    /// Something that wakes the other end when a byte is written to it.
    pub fn ring(&self) -> std::io::Result<UnixStream> {
        self.ring.try_clone()
    }
}

/// Where letters arrive.
pub(crate) struct Inbox<T> {
    letters: Receiver<T>,
    bell: UnixStream,
}

impl<T> Inbox<T> {
    /// The next letter, if one has arrived.
    pub fn next(&self) -> Option<T> {
        self.letters.try_recv().ok()
    }

    /// Sleeps until a letter arrives, until something can be read from `wire`, or
    /// until `most` has passed.
    pub fn wait(&self, wire: BorrowedFd<'_>, most: Option<Duration>) -> Result<(), String> {
        let bell = self.bell.as_fd();
        doze(&[wire, bell], most)?;
        let mut rings = [0; 64];
        while (&self.bell)
            .read(&mut rings)
            .is_ok_and(|count| count == rings.len())
        {}
        Ok(())
    }
}

/// Sleeps until something can be read from one of `wires`, or `most` has passed.
/// Says whether something can be read.
pub(crate) fn doze(wires: &[BorrowedFd<'_>], most: Option<Duration>) -> Result<bool, String> {
    let most = most.map(|most| Timespec::try_from(most).unwrap_or_default());
    let mut wires: Vec<_> = wires
        .iter()
        .map(|wire| PollFd::from_borrowed_fd(*wire, PollFlags::IN))
        .collect();
    match poll(&mut wires, most.as_ref()) {
        Ok(ready) => Ok(ready > 0),
        Err(Errno::INTR) => Ok(true),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::Instant};

    #[test]
    fn letters_wake_who_waits_for_them() {
        let (post, inbox) = mailbox().unwrap();
        let (silent, _other) = UnixStream::pair().unwrap();
        let sender = post.clone();
        let thread = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            sender.send("one");
            sender.send("two");
        });
        while inbox.letters.try_recv().is_err() {
            inbox.wait(silent.as_fd(), None).unwrap();
        }
        thread.join().unwrap();
        assert_eq!(inbox.next(), Some("two"));
        assert_eq!(inbox.next(), None);
        let started = Instant::now();
        let most = Duration::from_millis(30);
        // It may ring once more for a letter that was read already.
        for _ in 0..2 {
            inbox.wait(silent.as_fd(), Some(most)).unwrap();
        }
        assert!(started.elapsed() >= most, "nothing else has arrived");
    }

    #[test]
    fn a_full_bell_still_rings() {
        let (post, inbox) = mailbox().unwrap();
        for number in 0..300_000 {
            post.send(number);
        }
        let mut count = 0;
        while inbox.next().is_some() {
            count += 1;
        }
        assert_eq!(count, 300_000);
        inbox.wait(inbox.bell.as_fd(), None).unwrap();
    }
}
