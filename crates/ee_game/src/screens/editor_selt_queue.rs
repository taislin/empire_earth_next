//! One FIFO per load worker. Editor handles are never recycled. Only the
//! worker holds the receiving end, and every flush has its own reply channel.
use std::collections::BTreeMap;
use std::sync::{mpsc, Mutex};

#[derive(Debug)]
pub(crate) enum Command {
    Post { id: u32, first: usize, second: usize },
    Barrier(mpsc::Sender<()>),
}

struct Registry {
    last: usize,
    senders: BTreeMap<usize, mpsc::Sender<Command>>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { last: 0, senders: BTreeMap::new() });

pub(crate) struct Inbox {
    id: usize,
    messages: mpsc::Receiver<Command>,
}

impl Inbox {
    pub(crate) fn new() -> Self {
        let (sender, messages) = mpsc::channel();
        let mut registry = REGISTRY.lock().unwrap();
        let id = registry.last.checked_add(1).expect("editor loader id exhausted");
        registry.last = id;
        registry.senders.insert(id, sender);
        Self { id, messages }
    }

    pub(crate) fn id(&self) -> usize {
        self.id
    }

    pub(crate) fn receive(&self) -> Option<Command> {
        self.messages.try_recv().ok()
    }

    /// Remove the sender before draining any references still in the queue.
    /// A concurrent post either gets drained or returns its payload to the caller.
    pub(crate) fn close(&self) {
        REGISTRY.lock().unwrap().senders.remove(&self.id);
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.close();
    }
}

pub(crate) fn send(id: usize, item: Command) -> Result<(), Command> {
    let registry = REGISTRY.lock().unwrap();
    let Some(sender) = registry.senders.get(&id) else { return Err(item) };
    sender.send(item).map_err(|err| err.0)
}

pub(crate) fn drain(id: usize) {
    let (reply, wait) = mpsc::channel();
    if send(id, Command::Barrier(reply)).is_ok() {
        // Dropping the inbox cancels any outstanding waits, including one
        // queued just after the worker received a request to exit.
        let _ = wait.recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_and_stale_handles_return_the_message_to_its_owner() {
        let old = Inbox::new();
        let id = old.id();
        send(id, Command::Post { id: 7, first: 1, second: 3 }).unwrap();
        old.close();
        let next = Inbox::new();
        assert_ne!(id, next.id());
        let stale = send(id, Command::Post { id: 8, first: 2, second: 4 });
        assert!(matches!(stale, Err(Command::Post { id: 8, first: 2, second: 4 })));
        assert!(matches!(old.receive(), Some(Command::Post { id: 7, first: 1, second: 3 })));
        assert!(old.receive().is_none() && next.receive().is_none());
        drain(id);
    }

    #[test]
    fn concurrent_barriers_get_independent_replies_and_shutdown_cancels_waiters() {
        let inbox = Inbox::new();
        let id = inbox.id();
        let (a, ack_a) = mpsc::channel();
        let (b, ack_b) = mpsc::channel();
        send(id, Command::Barrier(a)).unwrap();
        send(id, Command::Barrier(b)).unwrap();
        let Some(Command::Barrier(reply)) = inbox.receive() else { panic!() };
        reply.send(()).unwrap();
        assert_eq!(ack_a.try_recv(), Ok(()));
        assert_eq!(ack_b.try_recv(), Err(mpsc::TryRecvError::Empty));
        drop(inbox);
        assert_eq!(ack_b.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
