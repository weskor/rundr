//! At most four runs' work at once (OpenCode's `TICK_CONCURRENCY`): preparing a run (a script, a thread fetched from the forge) and a shell command wait here for a place. The calls to the core (a send that
//! may wait for a person's draft, a read, a wait for a turn) are not in the pool: a few of them waiting a minute must not hold up the rest.

use std::sync::{Arc, Condvar, Mutex};

/// How many at once.
pub const WIDTH: usize = 4;

#[derive(Clone)]
pub struct Pool {
    free: Arc<(Mutex<usize>, Condvar)>,
}

impl Pool {
    pub fn new(width: usize) -> Pool {
        Pool { free: Arc::new((Mutex::new(width), Condvar::new())) }
    }

    /// Runs `work` on a thread of its own once a place is free.
    pub fn run(&self, name: &str, work: impl FnOnce() + Send + 'static) {
        let free = self.free.clone();
        let _ = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
            let (count, signal) = &*free;
            {
                let mut n = count.lock().unwrap_or_else(|e| e.into_inner());
                while *n == 0 {
                    n = signal.wait(n).unwrap_or_else(|e| e.into_inner());
                }
                *n -= 1;
            }
            let _place = Place(free.clone());
            work();
        });
    }
}

/// A place taken: given back when the work ends, a panic included.
struct Place(Arc<(Mutex<usize>, Condvar)>);

impl Drop for Place {
    fn drop(&mut self) {
        let (count, signal) = &*self.0;
        *count.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        signal.notify_one();
    }
}
