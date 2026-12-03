//! The clock the paced tools read, so a test (or a scene) drives time and nothing sleeps (`rundr_testkit::clock::Fake` is the one that moves when told to).

use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Two readings: the wall clock (what a day is) and a monotonic one (how long the window has been used).
pub trait Clock {
    /// Milliseconds since the epoch.
    fn wall_ms(&self) -> i64;
    /// Milliseconds since some fixed moment, never going back.
    fn mono_ms(&self) -> u64;
}

/// The system's.
pub struct System {
    start: Instant,
}

impl Default for System {
    fn default() -> Self {
        System { start: Instant::now() }
    }
}

impl Clock for System {
    fn wall_ms(&self) -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
    }

    fn mono_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
}
