//! The clock the paced tools read, so a test (or a scene) drives time and nothing sleeps.

#[cfg(test)]
use std::cell::Cell;
#[cfg(test)]
use std::rc::Rc;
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

/// A clock that moves when told to: both readings together.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Fake {
    wall: Rc<Cell<i64>>,
    mono: Rc<Cell<u64>>,
}

#[cfg(test)]
impl Fake {
    pub fn at(wall_ms: i64) -> Fake {
        let f = Fake::default();
        f.wall.set(wall_ms);
        f
    }

    pub fn advance(&self, ms: u64) {
        self.wall.set(self.wall.get() + ms as i64);
        self.mono.set(self.mono.get() + ms);
    }
}

#[cfg(test)]
impl Clock for Fake {
    fn wall_ms(&self) -> i64 {
        self.wall.get()
    }

    fn mono_ms(&self) -> u64 {
        self.mono.get()
    }
}
