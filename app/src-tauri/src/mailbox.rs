use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use crate::state::MutexExt;

pub trait Queued {
    type Slot: PartialEq;

    /// Items that share a slot are snapshots: a newer one makes the older pointless.
    /// `None` is never dropped.
    fn slot(&self) -> Option<Self::Slot>;
}

struct Backlog<T> {
    items: VecDeque<T>,
    over_limit: bool,
}

/// `send` never waits and keeps the order. Past `limit` waiting items, a new snapshot replaces
/// the older ones of its slot, so a stuck receiver costs neither memory nor state changes.
pub fn mailbox<T: Queued>(name: &'static str, limit: usize) -> (Sender<T>, Receiver<T>) {
    let backlog = Arc::new(Mutex::new(Backlog {
        items: VecDeque::new(),
        over_limit: false,
    }));
    // At least one token per item; a replaced item leaves a spare, which `pop` skips
    let (token_tx, token_rx) = mpsc::unbounded_channel();
    let sender = Sender {
        name,
        limit,
        backlog: backlog.clone(),
        tokens: token_tx,
    };
    (
        sender,
        Receiver {
            backlog,
            tokens: token_rx,
        },
    )
}

pub struct Sender<T> {
    name: &'static str,
    limit: usize,
    backlog: Arc<Mutex<Backlog<T>>>,
    tokens: mpsc::UnboundedSender<()>,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            limit: self.limit,
            backlog: self.backlog.clone(),
            tokens: self.tokens.clone(),
        }
    }
}

impl<T: Queued> Sender<T> {
    /// Once the receiver is gone the item is dropped, like everything still queued then
    pub fn send(&self, item: T) {
        let mut backlog = self.backlog.locked();
        if self.tokens.is_closed() {
            return;
        }
        let waiting = backlog.items.len();
        if waiting >= self.limit {
            if !backlog.over_limit {
                backlog.over_limit = true;
                tracing::warn!(
                    queue = self.name,
                    waiting,
                    "Queue is backed up, skipping outdated snapshots"
                );
            }
            if let Some(slot) = item.slot() {
                backlog.items.retain(|queued| queued.slot().as_ref() != Some(&slot));
            }
        }
        let replaced = backlog.items.len() < waiting;
        backlog.items.push_back(item);
        if !replaced {
            let _ = self.tokens.send(());
        }
    }
}

pub struct Receiver<T> {
    backlog: Arc<Mutex<Backlog<T>>>,
    tokens: mpsc::UnboundedReceiver<()>,
}

impl<T> Receiver<T> {
    fn pop(&self) -> Option<T> {
        let mut backlog = self.backlog.locked();
        let item = backlog.items.pop_front();
        if backlog.items.is_empty() {
            backlog.over_limit = false;
        }
        item
    }

    /// `None` once every sender is gone
    pub async fn recv(&mut self) -> Option<T> {
        loop {
            self.tokens.recv().await?;
            if let Some(item) = self.pop() {
                return Some(item);
            }
        }
    }

    pub fn blocking_recv(&mut self) -> Option<T> {
        loop {
            self.tokens.blocking_recv()?;
            if let Some(item) = self.pop() {
                return Some(item);
            }
        }
    }

    pub fn try_recv(&mut self) -> Option<T> {
        loop {
            self.tokens.try_recv().ok()?;
            if let Some(item) = self.pop() {
                return Some(item);
            }
        }
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        // Under the lock, so no send slips in between. Dropping the items also answers any
        // reply channel they carry.
        let mut backlog = self.backlog.locked();
        self.tokens.close();
        backlog.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Queued for (Option<char>, u32) {
        type Slot = char;
        fn slot(&self) -> Option<char> {
            self.0
        }
    }

    #[test]
    fn a_backlog_replaces_snapshots_and_keeps_events_in_order() {
        let (tx, mut rx) = mailbox("test", 3);
        let drain = |rx: &mut Receiver<_>| std::iter::from_fn(|| rx.try_recv()).collect::<Vec<_>>();

        // Up to the limit nothing is skipped
        for item in [(Some('a'), 1), (Some('a'), 2), (None, 3)] {
            tx.send(item);
        }
        assert_eq!(drain(&mut rx), [(Some('a'), 1), (Some('a'), 2), (None, 3)]);

        for item in [
            (Some('a'), 1),
            (Some('a'), 2),
            (Some('b'), 3),
            (None, 4),
            (Some('a'), 5),
            (None, 6),
        ] {
            tx.send(item);
        }
        assert_eq!(drain(&mut rx), [(Some('b'), 3), (None, 4), (Some('a'), 5), (None, 6)]);

        // Spare tokens from the replaced items must not hide later ones
        tx.send((None, 7));
        assert_eq!(rx.blocking_recv(), Some((None, 7)));
    }
}
