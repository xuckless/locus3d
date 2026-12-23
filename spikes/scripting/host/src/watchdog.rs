//! Ends a script that runs too long, from another thread. Both hosts use it.

use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Far above any real tick: this is a net for endless loops, not a frame budget.
pub const BUDGET: Duration = Duration::from_secs(2);

enum Phase {
    Idle,
    /// A script is running and must be back by then.
    Until(Instant),
    /// The host is gone; the thread ends.
    Closed,
}

type Shared = Arc<(Mutex<Phase>, Condvar)>;

pub struct Watchdog(Shared);

impl Watchdog {
    /// `stop` ends whatever runs at that moment. It may come just after a script finished, so it
    /// must not harm the next one.
    pub fn new(stop: impl Fn() + Send + 'static) -> Self {
        let shared = Shared::new((Mutex::new(Phase::Idle), Condvar::new()));
        let watched = shared.clone();
        thread::spawn(move || {
            let (phase, changed) = &*watched;
            let mut phase = phase.lock().unwrap();
            loop {
                phase = match *phase {
                    Phase::Closed => return,
                    Phase::Idle => changed.wait(phase).unwrap(),
                    Phase::Until(end) => match end.checked_duration_since(Instant::now()) {
                        Some(left) => changed.wait_timeout(phase, left).unwrap().0,
                        None => {
                            stop();
                            *phase = Phase::Idle;
                            phase
                        }
                    },
                }
            }
        });
        Self(shared)
    }

    pub fn watch<T>(&self, run: impl FnOnce() -> T) -> T {
        self.enter(Phase::Until(Instant::now() + BUDGET));
        let result = run();
        self.enter(Phase::Idle);
        result
    }

    fn enter(&self, phase: Phase) {
        *self.0.0.lock().unwrap() = phase;
        self.0.1.notify_one();
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.enter(Phase::Closed);
    }
}
