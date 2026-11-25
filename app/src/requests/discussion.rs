//! The request's existing discussion (its review threads), read for the Change view's Review and Overview: `rundr_explain::forge::discussions`,
//! read-only like every forge call here, and where each thread sits against the view's diff (`rundr_explain::discussion::place_in_repo`).
//!
//! The same schedule as the details, in the same `Watcher`: nothing is read until Review or the Overview of the space has been shown (`want`), then
//! when the watcher's own look of the request says it moved in a way a thread can ([`TalkKey`]: the head commit, or the count and last edit of the
//! comments, which the watcher's fingerprint carries), when the view's range changed (the threads are placed again, not read again), and when
//! "Refresh" is pressed. Reads share the looks' in-flight cap ([`MOST_RUNNING`]), their back-off after a failure and their rule that a forge whose
//! CLI is missing or not logged in is not asked again before a refresh, and run on threads of their own. With **Watch merge requests** off nothing
//! is read except by a refresh, which asks the forge for the branch's request itself. Threads are never stored in `notes.json`.

use super::*;
use rundr_explain::discussion::{self, Placement};
use rundr_explain::forge::{Discussions, Thread};
use rundr_explain::model::DiffIndex;
use std::collections::HashMap;

/// How a space's threads are read: the request's number when the watcher knows it, else the branch's own request is looked up first. Tests, which
/// must never start `gh`, hold one that finds nothing.
pub type Lookup = fn(&Path, Option<u64>) -> Result<Option<Discussions>, ForgeError>;
/// Where threads sit against a diff, for the repository at the path (reads commits with `git`: a worker thread's work).
pub type Placer = fn(&Path, &[Thread], &DiffIndex) -> Vec<Placement>;

/// The two seams of the reads: what asks the forge, and what places the threads.
#[derive(Clone, Copy)]
pub struct Seams {
    pub lookup: Lookup,
    pub placer: Placer,
}

impl Default for Seams {
    fn default() -> Self {
        if cfg!(test) { Seams { lookup: finds_nothing, placer: places_nothing } } else { Seams { lookup: lookup_discussions, placer: discussion::place_in_repo } }
    }
}

fn finds_nothing(_: &Path, _: Option<u64>) -> Result<Option<Discussions>, ForgeError> {
    Ok(None)
}

fn places_nothing(_: &Path, threads: &[Thread], _: &DiffIndex) -> Vec<Placement> {
    threads.iter().map(|_| Placement::General).collect()
}

/// `forge::discussions` for the request of `top`'s branch.
pub fn lookup_discussions(top: &Path, number: Option<u64>) -> Result<Option<Discussions>, ForgeError> {
    let number = match number {
        Some(n) => n,
        None => match forge::request_for_branch(top)? {
            Some(info) => info.number,
            None => return Ok(None),
        },
    };
    forge::discussions(top, number).map(Some)
}

/// What the threads were read for: when the watcher's look of the request differs from it, they are read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TalkKey {
    number: u64,
    head: Option<String>,
    /// The fingerprint's count of comments, reviews and review threads and the last edit (`forge::watch::Fingerprint::remarks`): none where the
    /// forge's cheap read does not give it.
    remarks: Option<String>,
}

/// The range a diff is: what the threads were placed against.
pub type Range = (String, String);

/// Where a space's threads stand.
#[derive(Debug, Default)]
pub struct Talk {
    /// What was read last (kept while it is read again, and after a failure).
    pub discussions: Option<Discussions>,
    /// Where each thread sits against the range it was placed for: the same length as the threads.
    pub placements: Vec<Placement>,
    /// The range (base and head) `placements` are for; none: they were not placed (no diff was there to place against).
    pub placed_for: Option<Range>,
    pub fetch: Fetch,
    /// Counts what the view should take again: bumped by every answer.
    pub stamp: u64,
    /// Review or the Overview has been shown: until then nothing is read.
    pub wanted: bool,
    forced: bool,
    pub(super) running: bool,
    failures: u32,
    next: Option<Instant>,
    have: Option<TalkKey>,
    asked: Option<TalkKey>,
}

impl Talk {
    /// A space's threads as they stand: scenes and tests make them so (a scene never calls a forge). Review has been shown.
    pub fn new(discussions: Discussions, placements: Vec<Placement>, placed_for: Option<Range>) -> Talk {
        Talk { discussions: Some(discussions), placements, placed_for, fetch: Fetch::Ready, stamp: 1, wanted: true, ..Talk::default() }
    }

    /// The request changed under the space (another branch): what was read is of another request.
    pub(super) fn forget(&mut self) {
        *self = Talk { wanted: self.wanted, running: self.running, stamp: self.stamp + 1, ..Talk::default() };
    }

    /// An explicit refresh: read now, whatever the setting, the back-off and a forge that was given up on say.
    pub(super) fn force(&mut self) {
        self.forced = true;
        self.next = None;
        self.failures = 0;
    }
}

/// A read to start: what it is for, where the request is, what is already read (only the placing is asked for then) and the diff to place against.
pub struct Job {
    pub space: String,
    pub look: Look,
    pub number: Option<u64>,
    pub reuse: Option<Discussions>,
    pub index: Option<DiffIndex>,
}

/// What a finished read brings back.
pub struct Done {
    pub discussions: Option<Discussions>,
    pub placements: Vec<Placement>,
    pub placed_for: Option<Range>,
}

impl Watcher {
    /// Review or the Overview of `space` is in front, or its Refresh was pressed (`force`).
    pub fn want_talk(&mut self, space: &str, force: bool) {
        let t = self.talks.entry(space.to_owned()).or_default();
        t.wanted = true;
        if force {
            t.force();
        }
    }

    /// What the watcher knows of the request of `space` that a thread can change with: its number, head commit and the fingerprint's comments.
    fn talk_key(&self, id: &str) -> Option<TalkKey> {
        let info = self.found.get(id)?;
        Some(TalkKey { number: info.number, head: info.head_sha.clone(), remarks: self.slots.get(id).and_then(|s| s.fingerprint.as_ref()).map(|f| f.remarks.clone()) })
    }

    /// The reads and placings to start now. `ranges` are the diffs the views of the spaces have (base and head). `watching` is the setting; without it
    /// only a refresh reads. Not while one of the space runs, not past [`MOST_RUNNING`] (the looks' own count), not while the window has been away too
    /// long and not before a failure's back-off is over, unless refreshed. A space whose threads are read but placed for another range than its view's
    /// is placed again, not read again.
    pub fn plan_talks(&mut self, wants: &[(String, Look)], ranges: &HashMap<String, Range>, now: Instant, watching: bool) -> Vec<(String, Look, Option<u64>, Option<Discussions>)> {
        let awake = self.awake(now);
        let mut start = Vec::new();
        for (id, look) in wants {
            let current = self.talk_key(id);
            let Some(t) = self.talks.get(id).filter(|t| t.wanted && !t.running) else { continue };
            let forced = t.forced;
            let moved = match (&t.have, &current) {
                (None, Some(_)) => true,
                (Some(have), Some(now)) => have != now,
                _ => false,
            };
            let read = forced || (watching && moved);
            let replace = !read && t.discussions.is_some() && ranges.get(id).is_some_and(|r| t.placed_for.as_ref() != Some(r));
            if !(read || replace) || self.running >= MOST_RUNNING {
                continue;
            }
            let found = self.found.get(id);
            if !forced && (!awake || (read && t.next.is_some_and(|due| now < due)) || (read && found.is_some_and(|i| self.stopped.iter().any(|s| s.covers(i.forge, Some(&i.host)))))) {
                continue;
            }
            let reuse = if read { None } else { t.discussions.clone() };
            let number = found.map(|i| i.number);
            let t = self.talks.get_mut(id).unwrap_or_else(|| unreachable!("the talk was just found"));
            t.forced = false;
            t.running = true;
            if read {
                t.asked = current;
                t.fetch = Fetch::Loading;
            }
            self.running += 1;
            start.push((id.clone(), look.clone(), number, reuse));
        }
        start
    }

    /// A read ended. An answer for a space that has since gone to another branch is dropped.
    pub fn finish_talk(&mut self, id: &str, look: &Look, result: Result<Done, ForgeError>, now: Instant) {
        let Some(t) = self.talks.get_mut(id).filter(|t| t.running) else { return };
        t.running = false;
        self.running = self.running.saturating_sub(1);
        if self.slots.get(id).and_then(|s| s.wanted.as_ref()).is_some_and(|w| w.branch != look.branch) {
            t.forget();
            return;
        }
        match result {
            Ok(Done { discussions: Some(d), placements, placed_for }) => {
                t.discussions = Some(d);
                t.placements = placements;
                t.placed_for = placed_for;
                t.have = t.asked.take().or_else(|| t.have.take());
                t.fetch = Fetch::Ready;
                t.failures = 0;
                t.next = None;
                t.stamp += 1;
            }
            Ok(Done { discussions: None, .. }) => {
                t.discussions = None;
                t.placements.clear();
                t.placed_for = None;
                t.have = None;
                t.asked = None;
                t.fetch = Fetch::Empty;
                t.failures = 0;
                t.stamp += 1;
            }
            Err(error) => {
                t.failures += 1;
                t.next = Some(now + backoff(t.failures, true));
                t.asked = None;
                if let Some(stop) = Stop::of(&error)
                    && !self.stopped.contains(&stop)
                {
                    self.stopped.push(stop);
                }
                t.fetch = Fetch::Failed(error);
            }
        }
    }
}

/// The reading: asks the forge unless `reuse` is there, then places the threads against `index` (none: they are not placed).
pub fn work(seams: Seams, top: &Path, number: Option<u64>, reuse: Option<Discussions>, index: Option<DiffIndex>) -> Result<Done, ForgeError> {
    let discussions = match reuse {
        Some(d) => Some(d),
        None => (seams.lookup)(top, number)?,
    };
    let Some(d) = discussions else { return Ok(Done { discussions: None, placements: Vec::new(), placed_for: None }) };
    let (placements, placed_for) = match &index {
        Some(index) => ((seams.placer)(top, &d.threads, index), Some((index.base.clone(), index.head.clone()))),
        None => (Vec::new(), None),
    };
    Ok(Done { discussions: Some(d), placements, placed_for })
}

impl Rundr {
    /// The reads to start now (see [`Watcher::plan_talks`]); none under `--scene`, which never calls a forge. The view of the space in front, in
    /// Review or the Overview, is the one that wants its threads.
    pub fn talk_starts(&mut self, now: Instant) -> Vec<Job> {
        if crate::scenes::requested() {
            return Vec::new();
        }
        let shown = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| matches!(v.mode, crate::change::Mode::Review | crate::change::Mode::Overview))).map(str::to_owned);
        if let Some(id) = shown {
            self.requests.want_talk(&id, false);
        }
        let wants = self.request_wants();
        let ranges: HashMap<String, Range> = self.changes.iter().filter_map(|(id, v)| v.all_ref().index.as_ref().map(|i| (id.clone(), (i.base.clone(), i.head.clone())))).collect();
        let watching = self.settings.watch_requests;
        self.requests
            .plan_talks(&wants, &ranges, now, watching)
            .into_iter()
            .map(|(space, look, number, reuse)| {
                let index = self.changes.get(&space).and_then(|v| v.all_ref().index.clone());
                Job { space, look, number, reuse, index }
            })
            .collect()
    }

    /// Starts the reads that are due, each on a thread of its own, and takes what has landed into the views.
    pub fn poll_request_discussions(&mut self) -> bool {
        let now = Instant::now();
        for Job { space, look, number, reuse, index } in self.talk_starts(now) {
            let seams = self.requests.talk_seams;
            self.host.spawn("rundr-request-discussion", move |host| {
                let result = work(seams, Path::new(&look.top), number, reuse, index);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_talk_answered(&space, &look, result, Instant::now()));
            });
        }
        self.sync_talks()
    }

    /// A read ended: what it found is kept, and the views take it.
    pub fn request_talk_answered(&mut self, id: &str, look: &Look, result: Result<Done, ForgeError>, now: Instant) {
        self.requests.finish_talk(id, look, result, now);
        self.sync_talks();
    }

    /// Puts each space's threads into its view of the range, where the view does not have this version of them (a new answer, another range, the
    /// setting changed). Whether any view changed.
    pub fn sync_talks(&mut self) -> bool {
        let shown = self.settings.change_discussion;
        let mut changed = false;
        let ids: Vec<String> = self.requests.talks.keys().cloned().collect();
        for id in ids {
            let Some(t) = self.requests.talks.get(&id) else { continue };
            let host = self.requests.found.get(&id).map(|i| i.host.clone()).unwrap_or_default();
            let Some(v) = self.changes.get_mut(&id) else { continue };
            changed |= v.all_mut().discuss_sync(t, &host, shown);
        }
        changed
    }
}
