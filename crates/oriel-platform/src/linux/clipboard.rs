//! The clipboard, which a thread of its own looks after. Programs can take long
//! to hand over what was copied in them, and the panel does not wait for that.

use super::mail::{Inbox, Post, mailbox};
use crate::{Clip, Proxy};
use std::{
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

/// How long the panel waits for text that is pasted into it.
const PATIENCE: Duration = Duration::from_millis(800);
/// The most that is read, in bytes. More than that is not for people.
pub(crate) const MOST: usize = 256 << 20;

/// What the thread is asked to do.
pub(crate) enum Order {
    /// Tell what is copied, or stop doing so.
    Watch(bool),
    /// Put something on the clipboard.
    Copy(Clip),
    /// Read the text on it.
    Paste(Sender<Option<String>>),
    /// The program ends.
    End,
}

/// What looks after the clipboard, until it is told to end.
pub(crate) type Keeper = Arc<dyn Fn(&Inbox<Order>, &Proxy) -> Result<(), String> + Send + Sync>;

pub(crate) struct Clipboard {
    proxy: Proxy,
    keeper: Keeper,
    /// The thread, once there is something to do.
    works: Option<(Post<Order>, JoinHandle<()>)>,
}

impl Clipboard {
    pub fn new(keeper: Keeper, proxy: Proxy) -> Self {
        Self {
            proxy,
            keeper,
            works: None,
        }
    }

    pub fn watch(&mut self, on: bool) {
        if on || self.works.is_some() {
            self.send(Order::Watch(on));
        }
    }

    pub fn copy(&mut self, clip: Clip) {
        self.send(Order::Copy(clip));
    }

    pub fn paste(&mut self) -> Option<String> {
        let (sender, text) = channel();
        self.send(Order::Paste(sender));
        text.recv_timeout(PATIENCE).ok().flatten()
    }

    fn send(&mut self, order: Order) {
        if self
            .works
            .as_ref()
            .is_none_or(|(_, thread)| thread.is_finished())
        {
            self.works = self.start();
        }
        if let Some((post, _)) = &self.works {
            post.send(order);
        }
    }

    fn start(&self) -> Option<(Post<Order>, JoinHandle<()>)> {
        let (post, orders) = mailbox().ok()?;
        let (keeper, proxy) = (self.keeper.clone(), self.proxy.clone());
        let work = move || {
            if let Err(error) = keeper(&orders, &proxy) {
                eprintln!("oriel: cannot use the clipboard: {error}");
            }
        };
        let thread = std::thread::Builder::new().name("clipboard".into());
        Some((post, thread.spawn(work).ok()?))
    }
}

impl Drop for Clipboard {
    /// What was copied last outlives the program, if something takes it over.
    fn drop(&mut self) {
        if let Some((post, thread)) = self.works.take() {
            post.send(Order::End);
            thread.join().ok();
        }
    }
}
