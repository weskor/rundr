//! The goodbye of a window that quits (docs/window-features.md, "Quitting"): what has to be saved is saved on the UI thread before the window closes, and what is left (the last layout write to
//! herdr-core, the notice that stops an engine the window started) goes to threads of its own that the exiting process waits for **at most [`CAP`]**, after the window is gone. Quitting never waits on
//! a socket with the window open; what the cap cuts is named in the log.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The whole goodbye: after this long the process exits, whatever is left.
pub const CAP: Duration = Duration::from_secs(1);

pub type Job = Box<dyn FnOnce() + Send>;

/// The work the window leaves for its exit, by name.
#[derive(Default)]
pub struct Goodbye {
    jobs: Vec<(&'static str, Job)>,
}

/// Jobs that have started: [`Running::wait`] ends when they are done or [`CAP`] after they started.
pub struct Running {
    started: Instant,
    jobs: Vec<(&'static str, Receiver<()>)>,
}

impl Goodbye {
    pub fn add(&mut self, name: &'static str, job: impl FnOnce() + Send + 'static) {
        self.jobs.push((name, Box::new(job)));
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Each job on a thread of its own, now.
    pub fn start(self) -> Running {
        let started = Instant::now();
        let jobs = self
            .jobs
            .into_iter()
            .map(|(name, job)| {
                let (done, finished) = channel();
                let spawned = std::thread::Builder::new().name(format!("rundr-bye-{name}")).spawn(move || {
                    job();
                    let _ = done.send(());
                });
                // A thread that could not start leaves its channel closed: the wait counts it as cut.
                drop(spawned);
                (name, finished)
            })
            .collect();
        Running { started, jobs }
    }
}

impl Running {
    /// Waits until every job is done or [`CAP`] has passed since they started: the names of the ones that were not done.
    pub fn wait(self) -> Vec<&'static str> {
        self.wait_for(CAP)
    }

    fn wait_for(self, cap: Duration) -> Vec<&'static str> {
        let mut cut = Vec::new();
        for (name, finished) in self.jobs {
            let left = cap.saturating_sub(self.started.elapsed());
            if finished.recv_timeout(left).is_err() {
                cut.push(name);
            }
        }
        cut
    }
}

static RUNNING: OnceLock<Mutex<Option<Running>>> = OnceLock::new();

/// The window's goodbye has started: the process waits for it in [`finish`].
pub fn hold(running: Running) {
    *RUNNING.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()) = Some(running);
}

/// Called when the window's event loop has ended and the window is gone: waits for the goodbye, at most [`CAP`] from when it started. The names of what the cap cut (the caller says so in its log).
pub fn finish() -> Vec<&'static str> {
    RUNNING.get().and_then(|r| r.lock().unwrap_or_else(|e| e.into_inner()).take()).map(Running::wait).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn the_exit_waits_for_the_goodbye_only_as_long_as_the_cap_and_names_what_it_cut() {
        let done = Arc::new(AtomicBool::new(false));
        let mut bye = Goodbye::default();
        let seen = done.clone();
        bye.add("quick", move || seen.store(true, Ordering::SeqCst));
        bye.add("stuck", || std::thread::sleep(Duration::from_secs(30)));
        let at = Instant::now();
        let cut = bye.start().wait_for(Duration::from_millis(200));
        assert!(at.elapsed() < Duration::from_secs(2), "it did not wait for the stuck job: {:?}", at.elapsed());
        assert_eq!(cut, ["stuck"]);
        assert!(done.load(Ordering::SeqCst), "the quick one was done");
    }

    #[test]
    fn a_goodbye_that_is_done_ends_the_wait_at_once() {
        let mut bye = Goodbye::default();
        bye.add("write", || {});
        let at = Instant::now();
        assert!(bye.start().wait_for(Duration::from_secs(10)).is_empty());
        assert!(at.elapsed() < Duration::from_secs(1));
    }
}
