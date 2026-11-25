//! What the Change view's Overview shows of a space's request beyond the sidebar's line: its description, reviewers and checks
//! (`rundr_explain::forge::request_details`, read-only like every forge call here).
//!
//! The same schedule as the looks, in the same `Watcher`: nothing is read until the Overview of the space has been shown (`want`), then when
//! the watcher's own look says the request moved (its head commit, its checks, its review state or its draft and conflict flags: [`DetailKey`])
//! and when "Refresh" is pressed. Reads share the looks' in-flight cap ([`MOST_RUNNING`]), their back-off after a failure and their rule that a
//! forge whose CLI is missing or not logged in is not asked again before a refresh, and run on threads of their own. With **Watch merge
//! requests** off nothing is read except by a refresh, which asks the forge for the branch's request itself (the watcher has none then).

use super::*;
use rundr_explain::forge::RequestDetails;

/// How a space's request details are read: the request's number when the watcher knows it, else the branch's own request is looked up first.
/// Tests, which must never start `gh`, hold one that finds nothing.
pub type DetailsLookup = fn(&Path, Option<u64>) -> Result<Option<RequestDetails>, ForgeError>;

/// `forge::request_details` for the request of `top`'s branch.
pub fn lookup_details(top: &Path, number: Option<u64>) -> Result<Option<RequestDetails>, ForgeError> {
    let number = match number {
        Some(n) => n,
        None => match forge::request_for_branch(top)? {
            Some(info) => info.number,
            None => return Ok(None),
        },
    };
    forge::request_details(top, number).map(Some)
}

/// What the details were read for: when the watcher's look of the request differs from it, they are read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailKey {
    number: u64,
    head: Option<String>,
    checks: forge::Checks,
    review: forge::Review,
    draft: bool,
    conflicts: bool,
}

impl DetailKey {
    pub fn of(info: &RequestInfo) -> DetailKey {
        DetailKey { number: info.number, head: info.head_sha.clone(), checks: info.checks, review: info.review, draft: info.draft, conflicts: info.conflicts }
    }
}

/// Where a space's details stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Fetch {
    /// Nothing asked yet.
    #[default]
    Idle,
    Loading,
    Ready,
    /// The forge has no open request for the branch.
    Empty,
    Failed(ForgeError),
}

#[derive(Debug, Default)]
pub struct Detail {
    /// What was read last (kept while it is read again, and after a failure).
    pub details: Option<RequestDetails>,
    pub fetch: Fetch,
    /// The Overview has been shown: until then nothing is read.
    pub wanted: bool,
    forced: bool,
    pub(super) running: bool,
    failures: u32,
    next: Option<Instant>,
    /// What `details` were read for, and what the read that is running is for.
    have: Option<DetailKey>,
    asked: Option<DetailKey>,
}

impl Detail {
    /// A space's details as they stand: scenes and tests make them so (a scene never calls a forge). The Overview has been shown.
    pub fn new(fetch: Fetch, details: Option<RequestDetails>) -> Detail {
        Detail { details, fetch, wanted: true, ..Detail::default() }
    }

    /// The request changed under the space (another branch): what was read is of another request.
    pub(super) fn forget(&mut self) {
        *self = Detail { wanted: self.wanted, running: self.running, ..Detail::default() };
    }

    /// An explicit refresh: read now, whatever the setting, the back-off and a forge that was given up on say.
    pub(super) fn force(&mut self) {
        self.forced = true;
        self.next = None;
        self.failures = 0;
    }
}

impl Watcher {
    /// The Overview of `space` is in front, or its Refresh was pressed (`force`).
    pub fn want_details(&mut self, space: &str, force: bool) {
        let d = self.details.entry(space.to_owned()).or_default();
        d.wanted = true;
        if force {
            d.force();
        }
    }

    pub fn detail(&self, space: &str) -> Option<&Detail> {
        self.details.get(space)
    }

    /// What the last look at `space`'s request failed with, if it did.
    pub fn problem(&self, space: &str) -> Option<&ForgeError> {
        self.slots.get(space).and_then(|s| s.error.as_ref())
    }

    /// The reads to start now: `(space, what it is, the request's number where the watcher knows it)`. `watching` is the setting; without it only
    /// a refresh reads. Not while a read of the space runs, not past [`MOST_RUNNING`] (the looks' own count), not while the window has been away
    /// too long and not before a failure's back-off is over, unless refreshed.
    pub fn plan_details(&mut self, wants: &[(String, Look)], now: Instant, watching: bool) -> Vec<(String, Look, Option<u64>)> {
        let awake = self.awake(now);
        let mut start = Vec::new();
        for (id, look) in wants {
            let Some(d) = self.details.get_mut(id).filter(|d| d.wanted && !d.running) else { continue };
            let info = self.found.get(id);
            let current = info.map(DetailKey::of);
            let forced = d.forced;
            let moved = match (&d.have, &current) {
                (None, Some(_)) => true,
                (Some(have), Some(now)) => have != now,
                _ => false,
            };
            if !(forced || (watching && moved)) || self.running >= MOST_RUNNING {
                continue;
            }
            if !forced && (!awake || d.next.is_some_and(|due| now < due) || info.is_some_and(|i| self.stopped.iter().any(|s| s.covers(i.forge, Some(&i.host))))) {
                continue;
            }
            d.forced = false;
            d.running = true;
            d.asked = current;
            d.fetch = Fetch::Loading;
            self.running += 1;
            start.push((id.clone(), look.clone(), info.map(|i| i.number)));
        }
        start
    }

    /// A read ended. An answer for a space that has since gone to another branch is dropped.
    pub fn finish_details(&mut self, id: &str, look: &Look, result: Result<Option<RequestDetails>, ForgeError>, now: Instant) {
        let Some(d) = self.details.get_mut(id).filter(|d| d.running) else { return };
        d.running = false;
        self.running = self.running.saturating_sub(1);
        if self.slots.get(id).and_then(|s| s.wanted.as_ref()).is_some_and(|w| w.branch != look.branch) {
            d.forget();
            return;
        }
        match result {
            Ok(Some(details)) => {
                d.details = Some(details);
                d.have = d.asked.take();
                d.fetch = Fetch::Ready;
                d.failures = 0;
                d.next = None;
            }
            Ok(None) => {
                d.details = None;
                d.have = None;
                d.asked = None;
                d.fetch = Fetch::Empty;
                d.failures = 0;
            }
            Err(error) => {
                d.failures += 1;
                d.next = Some(now + backoff(d.failures, true));
                d.asked = None;
                if let Some(stop) = Stop::of(&error)
                    && !self.stopped.contains(&stop)
                {
                    self.stopped.push(stop);
                }
                d.fetch = Fetch::Failed(error);
            }
        }
    }
}

impl Rundr {
    /// The reads to start now (see [`Watcher::plan_details`]); none under `--scene`, which never calls a forge.
    pub fn details_starts(&mut self, now: Instant) -> Vec<(String, Look, Option<u64>)> {
        if crate::scenes::requested() {
            return Vec::new();
        }
        // The Overview in front is the one being read: a space shows it for the first time, or again after a restart.
        let shown = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == crate::change::Mode::Overview)).map(str::to_owned);
        if let Some(id) = shown {
            self.requests.want_details(&id, false);
        }
        let wants = self.request_wants();
        let watching = self.settings.watch_requests;
        self.requests.plan_details(&wants, now, watching)
    }

    /// Starts the reads that are due, each on a thread of its own.
    pub fn poll_request_details(&mut self) {
        let now = Instant::now();
        for (id, look, number) in self.details_starts(now) {
            let lookup = self.requests.details_lookup;
            self.host.spawn("rundr-request-details", move |host| {
                let result = lookup(Path::new(&look.top), number);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_details_answered(&id, &look, result, Instant::now()));
            });
        }
    }

    /// A read ended: what it found is kept, and the Overview shows it.
    pub fn request_details_answered(&mut self, id: &str, look: &Look, result: Result<Option<RequestDetails>, ForgeError>, now: Instant) {
        self.requests.finish_details(id, look, result, now);
    }

    /// What the space's Overview has of its request.
    pub fn request_detail(&self, space: &str) -> Option<&Detail> {
        self.requests.detail(space)
    }

    /// The details a space has, when it has read them.
    pub fn request_details_of(&self, space: &str) -> Option<&RequestDetails> {
        self.requests.detail(space).and_then(|d| d.details.as_ref())
    }
}
