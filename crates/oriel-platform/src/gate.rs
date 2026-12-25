//! For whatever is told to stop, and may be in the middle of a message then.

use crate::Proxy;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Messages get through until this is dropped.
pub(crate) struct Gate(Arc<AtomicBool>);

impl Gate {
    /// The answer has a proxy whose messages go through the gate.
    pub fn new(proxy: Proxy) -> (Self, Proxy) {
        let open = Arc::new(AtomicBool::new(true));
        let gate = Self(open.clone());
        let through = Proxy::new(move |message| {
            if open.load(Ordering::Relaxed) {
                proxy.send(message);
            }
        });
        (gate, through)
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, SystemEvent};
    use std::sync::mpsc::channel;

    #[test]
    fn nothing_gets_through_once_it_is_closed() {
        let (post, inbox) = channel();
        let (gate, proxy) = Gate::new(Proxy::new(move |message| {
            post.send(message).ok();
        }));
        proxy.send(Message::System(SystemEvent::Active));
        assert_eq!(inbox.try_iter().count(), 1);
        drop(gate);
        proxy.send(Message::System(SystemEvent::Active));
        assert_eq!(inbox.try_iter().count(), 0);
    }
}
