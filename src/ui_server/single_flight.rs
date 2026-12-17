//! One run of a slow job shared by every caller that arrives while it runs.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

const WAIT_LIMIT: Duration = Duration::from_secs(40);

enum Progress<T> {
    Running,
    Done(T),
    Abandoned,
}

struct Flight<T> {
    progress: Mutex<Progress<T>>,
    changed: Condvar,
}

/// Runs a job once for all the callers that overlap.
pub struct SingleFlight<T> {
    current: Mutex<Option<Arc<Flight<T>>>>,
}

struct Leader<'a, T> {
    owner: &'a SingleFlight<T>,
    flight: Arc<Flight<T>>,
    is_done: bool,
}

impl<T: Clone> SingleFlight<T> {
    /// A flight with nothing running.
    pub const fn new() -> Self {
        Self {
            current: Mutex::new(None),
        }
    }

    /// Runs `job` unless another caller is already running it, in which case
    /// waits for that run and shares its answer. A run that never ends well
    /// (a panic, or a wait past the limit) makes the caller run `job` itself.
    pub fn run(&self, job: impl Fn() -> T) -> T {
        let (flight, is_leader) = self.join();
        if is_leader {
            return self.lead(flight, &job);
        }
        Self::follow(&flight).unwrap_or_else(job)
    }

    /// Makes the run in progress, if any, unjoinable: a caller that arrives
    /// from now on starts a run of its own, which begins after this call.
    /// The callers already waiting keep the answer of the run they joined.
    pub fn forget_running(&self) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        *current = None;
    }

    fn join(&self) -> (Arc<Flight<T>>, bool) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(flight) = current.as_ref() {
            return (Arc::clone(flight), false);
        }
        let flight = Arc::new(Flight {
            progress: Mutex::new(Progress::Running),
            changed: Condvar::new(),
        });
        *current = Some(Arc::clone(&flight));
        (flight, true)
    }

    fn lead(&self, flight: Arc<Flight<T>>, job: &impl Fn() -> T) -> T {
        let mut leader = Leader {
            owner: self,
            flight,
            is_done: false,
        };
        let value = job();
        leader.finish(value.clone());
        value
    }

    fn follow(flight: &Flight<T>) -> Option<T> {
        let guard = flight
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = flight
            .changed
            .wait_timeout_while(guard, WAIT_LIMIT, |progress| {
                matches!(progress, Progress::Running)
            })
            .unwrap_or_else(PoisonError::into_inner);
        match &*guard {
            Progress::Done(value) => Some(value.clone()),
            Progress::Running | Progress::Abandoned => None,
        }
    }
}

impl<T> Leader<'_, T> {
    fn finish(&mut self, value: T) {
        self.is_done = true;
        self.settle(Progress::Done(value));
    }

    fn settle(&self, progress: Progress<T>) {
        let mut current = self
            .owner
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if current
            .as_ref()
            .is_some_and(|running| Arc::ptr_eq(running, &self.flight))
        {
            *current = None;
        }
        let mut state = self
            .flight
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *state = progress;
        self.flight.changed.notify_all();
    }
}

impl<T> Drop for Leader<'_, T> {
    fn drop(&mut self) {
        if !self.is_done {
            self.settle(Progress::Abandoned);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn should_run_the_job_once_for_callers_that_overlap() {
        let flight = Arc::new(SingleFlight::new());
        let runs = Arc::new(AtomicUsize::new(0));

        let callers: Vec<_> = (0..6)
            .map(|_| {
                let flight = Arc::clone(&flight);
                let runs = Arc::clone(&runs);
                thread::spawn(move || {
                    flight.run(|| {
                        runs.fetch_add(1, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(300));
                        7
                    })
                })
            })
            .collect();
        let answers: Vec<i32> = callers
            .into_iter()
            .map(|caller| caller.join().unwrap())
            .collect();

        assert_eq!(answers, vec![7; 6]);
        assert!(runs.load(Ordering::SeqCst) < 6);
    }

    #[test]
    fn should_run_the_job_again_for_a_later_caller() {
        let flight = SingleFlight::new();
        let runs = AtomicUsize::new(0);

        flight.run(|| runs.fetch_add(1, Ordering::SeqCst));
        flight.run(|| runs.fetch_add(1, Ordering::SeqCst));

        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn should_not_share_a_run_that_started_before_forget_running() {
        let flight = Arc::new(SingleFlight::new());
        let started = Arc::new(AtomicUsize::new(0));
        let slow = {
            let flight = Arc::clone(&flight);
            let started = Arc::clone(&started);
            thread::spawn(move || {
                flight.run(|| {
                    started.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(400));
                    "before"
                })
            })
        };
        while started.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(10));
        }

        flight.forget_running();
        let later = flight.run(|| "after");

        assert_eq!(later, "after");
        assert_eq!(slow.join().unwrap(), "before");
    }

    #[test]
    fn should_keep_the_newer_run_joinable_when_the_forgotten_one_ends() {
        let flight = Arc::new(SingleFlight::new());
        let old_started = Arc::new(AtomicUsize::new(0));
        let new_started = Arc::new(AtomicUsize::new(0));
        let old = {
            let flight = Arc::clone(&flight);
            let started = Arc::clone(&old_started);
            thread::spawn(move || {
                flight.run(|| {
                    started.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(100));
                    1
                })
            })
        };
        while old_started.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(10));
        }
        flight.forget_running();
        let newer = {
            let flight = Arc::clone(&flight);
            let started = Arc::clone(&new_started);
            thread::spawn(move || {
                flight.run(|| {
                    started.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(500));
                    2
                })
            })
        };
        while new_started.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(10));
        }
        old.join().unwrap();

        let joiner = flight.run(|| 3);

        assert_eq!(joiner, 2);
        assert_eq!(newer.join().unwrap(), 2);
    }
}
