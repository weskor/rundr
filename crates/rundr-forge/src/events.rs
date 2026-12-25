//! What is worth telling the person between two reads of a request: the events, from t3code's watch (MIT, T3 Tools Inc.:
//! `apps/server/src/orchestration-v2/pullRequestWatch.ts`, `evaluatePullRequestWatch`), cut to what rundr says:
//!
//! * a check fails ([`Event::ChecksFailed`]: the jobs that were not failing before);
//! * the checks pass ([`Event::ChecksPassed`]: none failing, none running, at least one passed; GitLab has no "required" job, so a pipeline is
//!   the whole gate where t3code's is the required checks);
//! * the checks that were still running when one failed all finish ([`Event::ChecksFinished`]: once, after a failure that was told);
//! * someone else comments ([`Event::Comment`]) or reviews ([`Event::Review`]: approves, asks for changes, or reviews without either); the
//!   account's own comments and reviews are left out, so while the account is not known (`viewer` is `None`) neither is raised;
//! * the branch starts to conflict ([`Event::Conflicts`]);
//! * the request is merged or closed ([`Event::Ended`]): the watch of it ends.
//!
//! [`Seen`] is the memory: what was already told. The first read of a request that was not being waited for only fills it in (no events: what is
//! already there when a watch starts is old news); a request that **appears** on a branch that was read to have none ([`Seen::empty`]) is news from
//! its first read, as if it had changed since an empty one. A state is never told twice, and a push (a new head commit) makes a failure, a pass or a
//! conflict that is still there news for the new commit, as in t3code.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::details::{CheckStatus, RequestState, ReviewState};
use super::watch::Watched;

/// How many comment ids are remembered.
const REMEMBERED: usize = 500;

/// A failing check: the job's name and the stage (GitLab) or workflow (GitHub) it is in. The forge's own words, untrusted.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Job {
    pub name: String,
    pub stage: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// These jobs are failing and were not before.
    ChecksFailed { jobs: Vec<Job> },
    ChecksPassed { count: usize },
    /// Every check has finished and `failing` still fail, after a failure that was told while others ran.
    ChecksFinished { passed: usize, failing: Vec<Job> },
    /// Someone else commented: who (each once, in the order the comments were read) and how many comments.
    Comment { logins: Vec<String>, count: usize },
    Review { login: String, state: ReviewState },
    Conflicts,
    Ended { merged: bool },
}

impl Event {
    /// The words the sidebar line and the Overview show: `checks failing`, `checks passed`, `checks finished`, `comment from alice`,
    /// `review from alice`, `conflicts`, `merged`, `closed`.
    pub fn words(&self) -> String {
        match self {
            Event::ChecksFailed { .. } => "checks failing".to_string(),
            Event::ChecksPassed { .. } => "checks passed".to_string(),
            Event::ChecksFinished { .. } => "checks finished".to_string(),
            Event::Comment { logins, .. } => match logins.first() {
                Some(first) if logins.len() > 1 => format!("comment from {first} and {} more", logins.len() - 1),
                Some(first) => format!("comment from {first}"),
                None => "new comment".to_string(),
            },
            Event::Review { login, .. } => format!("review from {login}"),
            Event::Conflicts => "conflicts".to_string(),
            Event::Ended { merged: true } => "merged".to_string(),
            Event::Ended { merged: false } => "closed".to_string(),
        }
    }

    /// Whether this is bad news: the sidebar draws it in the blocked colour and the toast as an error.
    pub fn is_bad(&self) -> bool {
        match self {
            Event::ChecksFailed { .. } | Event::ChecksFinished { .. } | Event::Conflicts => true,
            Event::Review { state, .. } => *state == ReviewState::ChangesRequested,
            Event::Ended { merged } => !merged,
            Event::ChecksPassed { .. } | Event::Comment { .. } => false,
        }
    }
}

/// What was already told of one request. It is plain data (`Serialize`): Automations keep one per automation and workspace as the cursor of a `forge` event watch, and replay from it when
/// the watch was not listening (see `rundr_automations::engine`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The request this is the memory of; none: the branch was read to have no open request, so the first one that appears is news.
    number: Option<u64>,
    head: Option<String>,
    failed: BTreeSet<Job>,
    passed: bool,
    /// A failure was told while other checks still ran: [`Event::ChecksFinished`] is owed when they are done.
    owed: bool,
    conflicts: bool,
    reviews: BTreeMap<String, ReviewState>,
    remarks: VecDeque<String>,
    ended: bool,
}

impl Seen {
    /// The memory of a branch that was read to have no open request: the first request that appears is news ([`Seen::next`]).
    pub fn empty() -> Seen {
        Seen::default()
    }

    /// Whether this is [`Seen::empty`]: no request was read yet, and the branch is known to have none.
    pub fn is_empty(&self) -> bool {
        self.number.is_none()
    }

    /// The first read of a request nobody waited for (the watch just started, or the branch just changed): everything in it is already known, and nothing is told.
    pub fn first(read: &Watched) -> Seen {
        let mut seen = Seen { number: Some(read.details.number), ..Seen::default() };
        seen.update(read, None, true);
        seen.owed = false;
        // A request that is already merged or closed at the first look is over, and nothing is told of it.
        seen.ended = read.details.state != RequestState::Open;
        seen
    }

    /// Whether the request was merged or closed (told once).
    pub fn ended(&self) -> bool {
        self.ended
    }

    pub fn number(&self) -> Option<u64> {
        self.number
    }

    /// The events of `read`, and what is now told. `viewer` is the account asking: its own comments and reviews raise nothing. The first request
    /// read after [`Seen::empty`] is told as if it had changed since an empty read; a read of another request, or one that finds a merged or
    /// closed request open again, starts over silently.
    pub fn next(&mut self, read: &Watched, viewer: Option<&str>) -> Vec<Event> {
        if self.is_empty() {
            return self.appeared(read, viewer);
        }
        if Some(read.details.number) != self.number || (self.ended && read.details.state == RequestState::Open) {
            *self = Seen::first(read);
            return Vec::new();
        }
        if read.details.state != RequestState::Open {
            if self.ended {
                return Vec::new();
            }
            self.ended = true;
            return vec![Event::Ended { merged: read.details.state == RequestState::Merged }];
        }
        self.update(read, viewer, false)
    }

    /// A request on a branch that had none. One that is already merged or closed is over and tells nothing.
    fn appeared(&mut self, read: &Watched, viewer: Option<&str>) -> Vec<Event> {
        if read.details.state != RequestState::Open {
            *self = Seen::first(read);
            return Vec::new();
        }
        self.number = Some(read.details.number);
        self.update(read, viewer, false)
    }

    /// `baseline`: the first read of the request, which only fills in what is told.
    fn update(&mut self, read: &Watched, viewer: Option<&str>, baseline: bool) -> Vec<Event> {
        let mut events = Vec::new();
        let d = &read.details;
        // A read without a head commit says nothing about pushes: the last one stays.
        let head = d.head_sha.clone().or_else(|| self.head.clone());
        if self.head.is_some() && head != self.head {
            self.failed.clear();
            self.passed = false;
            self.owed = false;
            self.conflicts = false;
        }
        self.head = head;

        // The checks. Failing is what fails (a job the pipeline allows to fail, a cancelled one, a skipped one is not).
        let failing: BTreeSet<Job> = d.checks.iter().filter(|c| c.status == CheckStatus::Failing).map(|c| Job { name: c.name.clone(), stage: c.group.clone() }).collect();
        let running = d.checks.iter().any(|c| matches!(c.status, CheckStatus::Running | CheckStatus::Pending));
        let passing = d.checks.iter().filter(|c| c.status == CheckStatus::Passing).count();
        let fresh: Vec<Job> = failing.iter().filter(|job| !self.failed.contains(*job)).cloned().collect();
        if !fresh.is_empty() {
            events.push(Event::ChecksFailed { jobs: fresh });
            if running {
                self.owed = true;
            }
        }
        let passed_now = failing.is_empty() && !running && passing > 0;
        if passed_now && !self.passed {
            events.push(Event::ChecksPassed { count: passing });
        }
        if !failing.is_empty() && !running && self.owed {
            events.push(Event::ChecksFinished { passed: passing, failing: failing.iter().cloned().collect() });
            self.owed = false;
        }
        self.failed = failing;
        self.passed = passed_now;

        // Conflicts. A read that does not say (mergeability still being worked out) keeps what was told.
        if d.conflicts {
            if !self.conflicts {
                events.push(Event::Conflicts);
            }
            self.conflicts = true;
        } else if d.mergeable == Some(true) {
            self.conflicts = false;
        }

        // Reviews, then comments; a person's review is told as the review, not also as a comment. Without the account's own login (`viewer`) a
        // review or comment cannot be told from the person's own, so it waits, unseen, until the login is known; the first read only fills in.
        if !baseline && viewer.is_none() {
            return events;
        }
        let me = viewer.map(str::to_ascii_lowercase);
        let theirs = |login: &str| me.as_deref().is_some_and(|m| !login.eq_ignore_ascii_case(m));
        let mut reviewers = Vec::new();
        for r in &d.reviewers {
            let before = self.reviews.insert(r.login.clone(), r.state);
            let counts = matches!(r.state, ReviewState::Approved | ReviewState::ChangesRequested | ReviewState::Commented);
            if !baseline && counts && before != Some(r.state) && theirs(&r.login) {
                reviewers.push(r.login.to_ascii_lowercase());
                events.push(Event::Review { login: r.login.clone(), state: r.state });
            }
        }
        let mut logins: Vec<String> = Vec::new();
        let mut count = 0;
        for remark in &read.remarks {
            if self.remarks.contains(&remark.id) {
                continue;
            }
            self.remarks.push_back(remark.id.clone());
            if self.remarks.len() > REMEMBERED {
                self.remarks.pop_front();
            }
            if !baseline && theirs(&remark.login) && !reviewers.contains(&remark.login.to_ascii_lowercase()) {
                count += 1;
                if !logins.iter().any(|l| l.eq_ignore_ascii_case(&remark.login)) {
                    logins.push(remark.login.clone());
                }
            }
        }
        if count > 0 {
            events.push(Event::Comment { logins, count });
        }
        events
    }
}
