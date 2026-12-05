//! `places.json`: where each claimed task works and what it changed there, and which tasks changed the same file (docs/board.md, "Places"). [`compute`] reads git (and no file of a worktree: `read.rs`),
//! [`when`] decides when, and [`Tracker`] is what the engine's loop holds: it starts the read on a worker of the pool, takes the answer back as a message and writes the file when it differs from the
//! last written.
//!
//! **Only tasks whose folder is on this machine are given to it**: the caller writes the label `rundr.folder` for those and no others, so a folder is always a path of this computer.
//!
//! The loop needs four lines of it: `Tracker::new(board_dir, pool)` once, `tracker.look(now, &snapshot.tasks, &*log, |l| { let _ = tx.send(Msg::Places(l)); })` at every turn; `tracker.landed(now, l, &*log)`
//! when `Msg::Places(l)` comes; and `tracker.wake()` among the deadline's candidates.

mod compute;
mod read;
#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_real;
#[cfg(test)]
mod tests_tracker;
pub mod when;
#[cfg(test)]
mod when_tests;

use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rundr_board::{Ms, Place, Places, TaskRow, TaskState, places_file};

pub use compute::Want;
use compute::{Ask, Probe, Read, Real, Why, compute};

use crate::log::Log;
use crate::pool::Pool;

/// The longest one refresh takes: no git command starts after it, and a folder not reached keeps its last place.
pub const REFRESH: Duration = Duration::from_secs(60);

/// A place that has not changed is written again this often, so its `at` says the read is not old.
const FRESH: Ms = 300_000;

/// The longest wait after a folder's git did not answer.
const WAIT_MAX: Ms = 600_000;

/// What a read found, as the worker sends it back: the read's number, when it began, the set it was for, and what it found: nothing when the worker failed (a panic, a spawn that did not happen), so
/// the file keeps what it said.
pub struct Landed {
    nth: u64,
    at: Ms,
    keys: Vec<when::Key>,
    read: Option<Read>,
}

/// The worker's answer, sent when it is dropped if it was not sent: a panic or a failed spawn still answers.
struct Answer<F: FnOnce(Landed)> {
    done: Option<F>,
    nth: u64,
    at: Ms,
    keys: Vec<when::Key>,
}

impl<F: FnOnce(Landed)> Answer<F> {
    fn send(mut self, read: Option<Read>) {
        self.finish(read);
    }

    fn finish(&mut self, read: Option<Read>) {
        if let Some(done) = self.done.take() {
            done(Landed { nth: self.nth, at: self.at, keys: std::mem::take(&mut self.keys), read });
        }
    }
}

impl<F: FnOnce(Landed)> Drop for Answer<F> {
    fn drop(&mut self) {
        self.finish(None);
    }
}

/// The tasks that work somewhere: claimed or blocked, with a `rundr.folder`.
pub fn wants(tasks: &[TaskRow]) -> Vec<Want> {
    tasks
        .iter()
        .filter(|t| matches!(t.state, TaskState::Claimed | TaskState::Blocked))
        .filter_map(|t| {
            let folder = t.labels.get("rundr.folder").filter(|f| !f.is_empty())?;
            Some(Want { task: t.id.clone(), folder: folder.clone(), branch: t.labels.get("rundr.branch").cloned() })
        })
        .collect()
}

/// A folder whose git did not answer: how many times in a row, and when it is tried again.
struct Hold {
    fails: u32,
    until: Ms,
}

pub struct Tracker {
    dir: PathBuf,
    probe: Arc<dyn Probe>,
    pool: Pool,
    state: when::State,
    wake: Option<Ms>,
    /// The set of the last look: an answer for another set is not written.
    latest: Vec<when::Key>,
    /// The places of the last good read, kept ones included.
    last: Vec<Place>,
    holds: BTreeMap<String, Hold>,
    /// The places `places.json` holds from this engine's last write (as [`same`] sees them), and when it was written.
    written: Option<(Vec<Place>, Ms)>,
    /// What the log said already and is still true: a folder without a place, a file that would not write, a read that failed.
    said: BTreeSet<String>,
}

/// Not a folder: the file that would not write, the read that failed.
const WRITE: &str = "";
const FAILED: &str = "\0";

impl Tracker {
    /// `dir`: the board's folder, where the snapshot is.
    pub fn new(dir: PathBuf, pool: Pool) -> Tracker {
        Tracker::with(dir, Arc::new(Real), pool)
    }

    fn with(dir: PathBuf, probe: Arc<dyn Probe>, pool: Pool) -> Tracker {
        Tracker { dir, probe, pool, state: when::State::Start, wake: None, latest: Vec::new(), last: Vec::new(), holds: BTreeMap::new(), written: None, said: BTreeSet::new() }
    }

    /// The time `look` wants to be called at, if it does not hear of anything before.
    pub fn wake(&self) -> Option<Ms> {
        self.wake
    }

    /// The loop's turn: starts a read on a worker when one is due; `done` is called there with its answer.
    pub fn look(&mut self, now: Ms, tasks: &[TaskRow], log: &dyn Log, done: impl FnOnce(Landed) + Send + 'static) {
        let wants = wants(tasks);
        let keys: BTreeSet<when::Key> = wants.iter().map(|w| (w.task.clone(), w.folder.clone())).collect();
        self.latest = keys.into_iter().collect();
        self.wake = None;
        let mut done = Some(done);
        for effect in when::step(&mut self.state, when::Event::Look { now, keys: self.latest.clone() }) {
            match effect {
                when::Effect::WakeAt(at) => self.wake = Some(at),
                when::Effect::Abandon => log.line("places", "a read of the tasks' folders took too long and is given up; its answer, if it comes, is dropped"),
                when::Effect::Take => {}
                when::Effect::Refresh { nth } => {
                    let Some(done) = done.take() else { continue };
                    let answer = Answer { done: Some(done), nth, at: now, keys: self.latest.clone() };
                    let (probe, wants) = (self.probe.clone(), wants.clone());
                    let last = self.last.clone();
                    let held: BTreeSet<String> = self.holds.iter().filter(|(_, h)| h.until > now).map(|(f, _)| f.clone()).collect();
                    self.pool.run("places", move || {
                        let deadline = Instant::now() + REFRESH;
                        let read = std::panic::catch_unwind(AssertUnwindSafe(|| compute(&Ask { probe: &*probe, now, deadline, last: &last, held: &held }, &wants)));
                        answer.send(read.ok());
                    });
                }
            }
        }
    }

    /// A read came back: the next `look` may start another; the file is written if the places differ from the last written. The answer of a read that was given up, or of a set that is no longer the
    /// current one, changes nothing.
    pub fn landed(&mut self, now: Ms, landed: Landed, log: &dyn Log) {
        if !when::step(&mut self.state, when::Event::Landed { nth: landed.nth, now }).contains(&when::Effect::Take) {
            return;
        }
        let Some(read) = landed.read else {
            if self.said.insert(FAILED.to_owned()) {
                log.line("places", "the read of the tasks' folders failed; places.json is left as it was");
            }
            return;
        };
        if landed.keys != self.latest {
            return;
        }
        for folder in &read.silent {
            let hold = self.holds.entry(folder.clone()).or_insert(Hold { fails: 0, until: now });
            hold.fails = hold.fails.saturating_add(1);
            hold.until = now + (when::EVERY << hold.fails.min(16)).min(WAIT_MAX);
        }
        for folder in &read.read {
            self.holds.remove(folder);
        }
        self.holds.retain(|folder, _| self.latest.iter().any(|(_, f)| f == folder));
        let mut said = BTreeSet::new();
        for s in &read.skipped {
            if !self.said.contains(&s.folder) && s.why != Why::Held {
                log.line("places", &format!("{}: no fresh place: {}", s.folder, s.says));
            }
            said.insert(s.folder.clone());
        }
        let seen = same(&read.places, landed.at);
        let due = self.written.as_ref().is_none_or(|(written, at)| *written != seen || now < *at || now - *at >= FRESH);
        self.last = read.places.clone();
        if due {
            match places_file::write(&self.dir, &Places { at: now, places: read.places }) {
                Ok(()) => self.written = Some((seen, now)),
                Err(e) => {
                    if !self.said.contains(WRITE) {
                        log.line("places", &format!("places.json was not written: {e}"));
                    }
                    said.insert(WRITE.to_owned());
                }
            }
        }
        self.said = said;
    }
}

/// The places as the file's last write is compared with them: a place read in the refresh that began at `at` is the same as one read in another when nothing else differs (a place that was kept
/// from an older read differs by its `at`).
fn same(places: &[Place], at: Ms) -> Vec<Place> {
    places.iter().map(|p| Place { at: if p.at == at { 0 } else { p.at }, ..p.clone() }).collect()
}
