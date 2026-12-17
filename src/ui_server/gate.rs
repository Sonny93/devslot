//! Counting what runs at once: connections and commands.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A limit on how many things run at once.
#[derive(Debug)]
pub struct Gate {
    limit: usize,
    running: AtomicUsize,
}

/// One place taken in a [`Gate`], given back when dropped.
#[derive(Debug)]
pub struct Permit {
    gate: Arc<Gate>,
}

impl Gate {
    /// A gate that lets `limit` permits out at a time.
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            limit,
            running: AtomicUsize::new(0),
        })
    }

    /// A permit, or `None` when the limit is reached.
    pub fn try_acquire(self: &Arc<Self>) -> Option<Permit> {
        self.running
            .try_update(Ordering::AcqRel, Ordering::Acquire, |running| {
                (running < self.limit).then_some(running + 1)
            })
            .ok()
            .map(|_| Permit {
                gate: Arc::clone(self),
            })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.gate.running.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_refuse_a_permit_past_the_limit_and_give_it_back_when_dropped() {
        let gate = Gate::new(2);

        let first = gate.try_acquire();
        let second = gate.try_acquire();
        let third = gate.try_acquire();
        drop(first);
        let fourth = gate.try_acquire();

        assert!(second.is_some());
        assert!(third.is_none());
        assert!(fourth.is_some());
    }
}
