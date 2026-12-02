//! The merge request watcher: each space of this computer whose folder is a checkout on a branch with a GitHub or GitLab `origin` has
//! the open request of that branch watched in the background (`rundr_explain::forge`, read-only `gh` and `glab`), so the sidebar's request line
//! needs no `herdr-mr-watch` terminal.
//!
//! `Watcher` is the schedule and the memory, with no I/O and a clock passed in: when a space is polled, how many polls run, how a failure backs
//! off, when a rate limit pauses and a missing CLI or login stops, when a request is given up on, and what is worth telling the person. `Rundr`'s
//! methods at the end start the polls on worker threads (as `change::probe_chips` does for chips) and turn what the watcher says into toasts, the
//! sidebar's words and, where the space asks for it, a line typed into its agent (`tell`).
//!
//! The design is t3code's watch (MIT, T3 Tools Inc.: `apps/server/src/orchestration-v2/PullRequestWatchReactor.ts`), kept where it is better than
//! rundr's was: a poll of a request it knows asks the forge for a cheap **fingerprint** first (state, mergeability, head commit, time of the last
//! update, the pipeline's figures, approvals, how many comments) and reads everything only when the fingerprint moved, or every [`FULL_EVERY`]
//! because fingerprints miss some edits; a rate limit pauses the host (30 s, doubling to 15 minutes) and is no failure; 8 hard failures in a row
//! stop watching that request until `requests.refresh` ([`GIVE_UP_AFTER`]); and the events between two reads (`forge::events`) are what is told.

use crate::state::Rundr;
use rundr_explain::forge::events::{Event, Seen};
use rundr_explain::forge::watch::{Fingerprint, Step, Watched};
use rundr_explain::forge::{self, ForgeError, Known, RequestInfo};
use rundr_explain::model::Forge;
use rune::Tx;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub mod ask;
mod details;
pub mod discussion;
#[cfg(test)]
mod discussion_tests;
mod phase;
#[cfg(test)]
mod phase_tests;
pub mod tell;
#[cfg(test)]
mod tell_tests;
pub mod send;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
pub(crate) mod send_support;
#[cfg(test)]
mod watch_tests;
pub use details::{Detail, Fetch};

/// How often a space with an open request is polled, and one without.
pub const OPEN_EVERY: Duration = Duration::from_secs(90);
pub const QUIET_EVERY: Duration = Duration::from_secs(300);
/// The longest wait after failures.
pub const BACKOFF_MAX: Duration = Duration::from_secs(15 * 60);
/// Nothing runs once the window has been inactive for more than this.
pub const AWAY_LIMIT: Duration = Duration::from_secs(10 * 60);
/// Polls running at once: so forge calls in flight (a poll makes its calls one after another).
pub const MOST_RUNNING: usize = 2;
/// Hard failures of a request's reads in a row after which it is not watched until `requests.refresh` (t3code's `READ_FAILURE_LIMIT`). A rate
/// limit is no failure, and neither are the network being down and a timeout: those can outlast any limit and heal by themselves.
pub const GIVE_UP_AFTER: u32 = 8;
/// A full read even when the fingerprint did not move (t3code: fingerprints miss edits of comments among the older ones).
pub const FULL_EVERY: Duration = Duration::from_secs(30 * 60);
/// How long the words of the latest event stand in for the request's state on the sidebar and in the Overview.
pub const EVENT_SHOWN: Duration = Duration::from_secs(10 * 60);
/// A rate limit pauses the host for this long, doubling with each one in a row, to [`PAUSE_MAX`] (t3code's `SourceControlRateLimit`).
pub const PAUSE_FIRST: Duration = Duration::from_secs(30);
pub const PAUSE_MAX: Duration = Duration::from_secs(15 * 60);

/// What a space's poll is for: its checkout, branch and the commit it is at. A change of any is a new question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub top: String,
    pub branch: String,
    pub head: String,
}

/// What a poll starts from: where the request is, once it is known, and the fingerprint of the last full read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub known: Option<Known>,
    pub last: Option<Fingerprint>,
    /// Read in full whatever the fingerprint says (a refresh, or [`FULL_EVERY`] has passed).
    pub force: bool,
    /// The account's login on this host, where it is known: otherwise a read that finds the request also asks who is asking.
    pub viewer: Option<String>,
}

/// What a poll found, and the account's login where it asked for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub step: Step,
    pub viewer: Option<String>,
}

/// How one space is polled: `forge::watch::step` in the app. Tests, which must never start `gh`, hold one that finds nothing.
pub type Probe = fn(&Path, &Ask) -> Result<Reply, ForgeError>;

/// The poll: the fingerprint first, the full read only when it moved ([`forge::watch::step`]); and, the first time a host's request is read, who
/// is asking (so the person's own comments and reviews are left out).
pub fn poll_forge(top: &Path, ask: &Ask) -> Result<Reply, ForgeError> {
    let step = forge::watch::step(top, ask.known.as_ref(), ask.last.as_ref(), ask.force, forge::TIMEOUT)?;
    let viewer = match (&step, &ask.viewer) {
        (Step::Read { known, .. }, None) => forge::watch::viewer(top, &known.origin, forge::TIMEOUT).ok().flatten(),
        _ => None,
    };
    Ok(Reply { step, viewer })
}

fn finds_nothing(_: &Path, _: &Ask) -> Result<Reply, ForgeError> {
    Ok(Reply { step: Step::NoRequest, viewer: None })
}

fn finds_no_details(_: &Path, _: Option<u64>) -> Result<Option<forge::RequestDetails>, ForgeError> {
    Ok(None)
}

/// A forge, or one host of it, that is not asked again until a refresh.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stop {
    forge: Forge,
    /// None: the whole forge (its CLI is not installed); some: `glab` has no login for that host.
    host: Option<String>,
}

impl Stop {
    fn of(error: &ForgeError) -> Option<Stop> {
        match error {
            ForgeError::MissingCli(forge) => Some(Stop { forge: *forge, host: None }),
            ForgeError::NotLoggedIn(forge, host) => Some(Stop { forge: *forge, host: Some(host.to_ascii_lowercase()) }),
            _ => None,
        }
    }

    fn covers(&self, forge: Forge, host: Option<&str>) -> bool {
        self.forge == forge && (self.host.is_none() || self.host.as_deref() == host.map(str::to_ascii_lowercase).as_deref())
    }
}

/// The rate-limit pause of one host: how many in a row, and until when.
#[derive(Clone, Copy, Debug)]
struct Pause {
    attempt: u32,
    until: Instant,
}

/// How long the `attempt`th rate limit in a row pauses a host: 30 s, doubled each time, to 15 minutes.
pub fn pause_for(attempt: u32) -> Duration {
    PAUSE_FIRST.saturating_mul(1u32 << attempt.saturating_sub(1).min(10)).min(PAUSE_MAX)
}

#[derive(Debug, Default)]
struct Slot {
    /// What the last poll that was started was for.
    asked: Option<Look>,
    /// What the space is now (the last `plan`'s want).
    wanted: Option<Look>,
    /// When the next poll is due; none: now.
    next: Option<Instant>,
    running: bool,
    /// The last answer had an open request.
    open: bool,
    /// The forge and host the last answer or error was about.
    forge: Option<Forge>,
    host: Option<String>,
    /// What the last poll said when it failed.
    error: Option<ForgeError>,
    /// Where the open request is: the next poll asks about it by its number.
    known: Option<Known>,
    /// The fingerprint of the last full read, and when that read was.
    fingerprint: Option<Fingerprint>,
    read_at: Option<Instant>,
    /// What was already told of the request.
    seen: Option<Seen>,
    /// How the polls of this space are going: failures in a row, and whether it is given up on until a refresh (`phase`).
    health: phase::State,
    /// A refresh: the next poll reads in full.
    force: bool,
}

/// The wait after `failures` failures in a row: the interval for the space's state, doubled for each, to at most [`BACKOFF_MAX`].
pub fn backoff(failures: u32, open: bool) -> Duration {
    let base = if open { OPEN_EVERY } else { QUIET_EVERY };
    base.saturating_mul(1u32 << failures.min(10)).min(BACKOFF_MAX)
}

/// What the person is told, decided by the watcher and worded by `Rundr`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Something happened to a watched request: one notice per event.
    Event { space: String, info: RequestInfo, event: Event },
    /// A forge's CLI is not installed, or has no login for a host: said once per forge (or host) per run.
    Cli { forge: Forge, host: Option<String>, missing: bool },
}

/// The words of the CLI notice: one quiet toast per forge, or per host `glab` has no login for.
pub fn cli_words(forge: Forge, host: Option<&str>, missing: bool) -> String {
    match (forge, missing) {
        (Forge::Github, true) => "gh is not installed: requests are not watched".into(),
        (Forge::Gitlab, true) => "glab is not installed: requests are not watched".into(),
        (Forge::Github, false) => format!("Run `gh auth login{}` to watch requests", host.filter(|h| *h != "github.com").map_or(String::new(), |h| format!(" --hostname {h}"))),
        (Forge::Gitlab, false) => match host {
            Some(host) => format!("glab is not signed in to {host}: run `glab auth login --hostname {host}` to watch its requests"),
            None => "Run `glab auth login` to watch requests".into(),
        },
    }
}

/// The latest event of a space's request, as the sidebar and the Overview word it for a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    /// `review from alice`, `checks passed`.
    pub words: String,
    /// Bad news: the sidebar draws it in the blocked colour.
    pub bad: bool,
    /// News that is settled (checks passed, an approval, merged): the sidebar draws it in the done colour.
    pub good: bool,
    pub at: Instant,
    /// The request is over: it is kept on the sidebar for [`EVENT_SHOWN`] and then goes.
    pub ended: bool,
}

/// One poll's read of a space's request, with the events it raised (none: it found nothing new) and the account's own login (whose own comments and reviews are not news).
pub struct Reading {
    pub space: String,
    pub read: Watched,
    pub events: Vec<Event>,
    pub viewer: Option<String>,
}

pub struct Watcher {
    slots: HashMap<String, Slot>,
    running: usize,
    /// Forges and hosts that are not asked again until a refresh.
    stopped: Vec<Stop>,
    /// Those the person has been told about, this run.
    told: Vec<Stop>,
    /// Hosts that said they were rate limited, and for how long.
    pauses: HashMap<(Forge, String), Pause>,
    /// Since when the window has been inactive.
    away_since: Option<Instant>,
    /// The request of each space, as last found (by space id).
    pub found: HashMap<String, RequestInfo>,
    /// The latest event of each space's request.
    latest: HashMap<String, Latest>,
    /// The account's login on each host, once it was asked for.
    viewers: HashMap<String, String>,
    pub probe: Probe,
    /// What the Change view's Overview shows of each space's request (see [`details`]).
    pub details: HashMap<String, details::Detail>,
    pub details_lookup: details::DetailsLookup,
    /// The request's discussion of each space, for the Change view's Review and Overview (see [`discussion`]).
    pub talks: HashMap<String, discussion::Talk>,
    pub talk_seams: discussion::Seams,
    /// The reads that had events, for Automations (taken by [`Watcher::take_reads`]).
    reads: Vec<Reading>,
}

impl Default for Watcher {
    fn default() -> Self {
        Watcher {
            slots: HashMap::new(),
            running: 0,
            stopped: Vec::new(),
            told: Vec::new(),
            pauses: HashMap::new(),
            away_since: None,
            found: HashMap::new(),
            latest: HashMap::new(),
            viewers: HashMap::new(),
            probe: if cfg!(test) { finds_nothing } else { poll_forge },
            details: HashMap::new(),
            details_lookup: if cfg!(test) { finds_no_details } else { details::lookup_details },
            talks: HashMap::new(),
            talk_seams: discussion::Seams::default(),
            reads: Vec::new(),
        }
    }
}

impl Watcher {
    /// The reads of the polls that had events since the last call, each with its events (what Automations' `forge` triggers are made from).
    pub fn take_reads(&mut self) -> Vec<Reading> {
        std::mem::take(&mut self.reads)
    }

    /// The window became active or inactive.
    pub fn note_window(&mut self, active: bool, now: Instant) {
        if active {
            self.away_since = None;
        } else if self.away_since.is_none() {
            self.away_since = Some(now);
        }
    }

    /// Whether anything may run: while the window is active, and for [`AWAY_LIMIT`] after it stops being.
    pub fn awake(&self, now: Instant) -> bool {
        self.away_since.is_none_or(|since| now.saturating_duration_since(since) <= AWAY_LIMIT)
    }

    /// The setting is off: nothing found, nothing remembered. What the person was told stays told.
    pub fn clear(&mut self) -> bool {
        let had = !self.found.is_empty();
        // What an explicit refresh read stays (it is read again only by another).
        *self = Watcher {
            away_since: self.away_since,
            told: std::mem::take(&mut self.told),
            probe: self.probe,
            details: std::mem::take(&mut self.details),
            details_lookup: self.details_lookup,
            talks: std::mem::take(&mut self.talks),
            talk_seams: self.talk_seams,
            ..Default::default()
        };
        had
    }

    /// `requests.refresh`: every space is polled now, in full, and a forge that was given up on, a host that was paused and a request that was given
    /// up on are asked again.
    pub fn refresh(&mut self) {
        self.stopped.clear();
        self.pauses.clear();
        for slot in self.slots.values_mut() {
            slot.next = None;
            phase::step(&mut slot.health, phase::Event::Refresh);
            slot.force = true;
        }
        for d in self.details.values_mut().filter(|d| d.wanted) {
            d.force();
        }
        for t in self.talks.values_mut().filter(|t| t.wanted) {
            t.force();
        }
    }

    #[cfg(test)]
    pub fn is_stopped(&self, forge: Forge) -> bool {
        self.stopped.iter().any(|s| s.forge == forge && s.host.is_none())
    }

    /// Whether `forge` (or `host` of it) is given up on until a refresh.
    pub fn stopped_for(&self, forge: Forge, host: Option<&str>) -> bool {
        self.stopped.iter().any(|s| s.covers(forge, host))
    }

    fn stop(&mut self, stop: Stop) {
        if !self.stopped.contains(&stop) {
            self.stopped.push(stop);
        }
    }

    /// Whether the forge and host this slot talks to are paused by a rate limit at `now`.
    fn paused(&self, slot: &Slot, now: Instant) -> bool {
        let Some(forge) = slot.forge else { return false };
        [slot.host.clone().unwrap_or_default(), String::new()].into_iter().any(|host| self.pauses.get(&(forge, host)).is_some_and(|p| p.until > now))
    }

    /// The polls to start now. `wants` is every space that can have a request (a local one, in a checkout, on a branch), with what it is;
    /// a space not in it is forgotten. A space is polled when it is new, when its [`Look`] changed, and when its interval has run out;
    /// not while its previous poll runs, not while its forge or host is given up on or paused by a rate limit, not for a request given up on after
    /// 8 failures, not past [`MOST_RUNNING`] polls, and not while the window has been away too long.
    pub fn plan(&mut self, wants: &[(String, Look)], now: Instant) -> Vec<(String, Look)> {
        let keep = |id: &String| wants.iter().any(|(w, _)| w == id);
        // A space that is gone is forgotten; its poll that is still running keeps its place until it ends, and is then dropped.
        self.slots.retain(|id, slot| {
            if keep(id) {
                return true;
            }
            slot.wanted = None;
            slot.running
        });
        self.found.retain(|id, _| keep(id));
        self.latest.retain(|id, _| keep(id));
        self.details.retain(|id, d| keep(id) || d.running);
        let awake = self.awake(now);
        let mut start = Vec::new();
        for (id, look) in wants {
            let mut slot = self.slots.remove(id).unwrap_or_default();
            // Another branch is another request: the old one goes at once, whether or not a poll can start.
            if slot.wanted.as_ref().is_some_and(|w| w.branch != look.branch) {
                self.found.remove(id);
                self.latest.remove(id);
                slot.error = None;
                slot.known = None;
                slot.fingerprint = None;
                slot.seen = None;
                slot.read_at = None;
                slot.open = false;
                phase::step(&mut slot.health, phase::Event::Elsewhere);
                if let Some(d) = self.details.get_mut(id) {
                    d.forget();
                }
            }
            slot.wanted = Some(look.clone());
            let blocked = !awake || slot.running || self.running >= MOST_RUNNING || slot.health.is_given_up() || slot.forge.is_some_and(|f| self.stopped_for(f, slot.host.as_deref())) || self.paused(&slot, now);
            if !blocked {
                let changed = slot.asked.as_ref() != Some(look);
                if changed || slot.next.is_none_or(|due| now >= due) {
                    slot.asked = Some(look.clone());
                    slot.running = true;
                    self.running += 1;
                    start.push((id.clone(), look.clone()));
                }
            }
            self.slots.insert(id.clone(), slot);
        }
        start
    }

    /// What the poll just started for `id` starts from: where its request is, the fingerprint of the last full read, and whether to read in full
    /// whatever it says (a refresh, or [`FULL_EVERY`] since the last full read).
    pub fn ask(&mut self, id: &str, now: Instant) -> Ask {
        let Some(slot) = self.slots.get_mut(id) else { return Ask::default() };
        let due = slot.known.is_some() && slot.read_at.is_none_or(|at| now.saturating_duration_since(at) >= FULL_EVERY);
        let force = std::mem::take(&mut slot.force) || due;
        let viewer = slot.host.as_ref().and_then(|h| self.viewers.get(h)).cloned();
        Ask { known: slot.known.clone(), last: slot.fingerprint.clone(), force, viewer }
    }

    /// A poll ended. Its notices, if any; an answer for a space that has since gone elsewhere is dropped.
    pub fn finish(&mut self, id: &str, look: &Look, result: Result<Reply, ForgeError>, now: Instant) -> Vec<Notice> {
        let Some(mut slot) = self.slots.remove(id) else { return Vec::new() };
        if !slot.running {
            self.slots.insert(id.to_owned(), slot);
            return Vec::new();
        }
        slot.running = false;
        self.running = self.running.saturating_sub(1);
        match &slot.wanted {
            None => return Vec::new(),
            Some(w) if w.branch != look.branch => {
                slot.next = None;
                self.slots.insert(id.to_owned(), slot);
                return Vec::new();
            }
            Some(_) => {}
        }
        let notices = match result {
            Ok(reply) => self.landed(id, &mut slot, reply, now),
            Err(error) => self.failed(&mut slot, error, now),
        };
        self.slots.insert(id.to_owned(), slot);
        notices
    }

    /// What a poll that worked says.
    fn landed(&mut self, id: &str, slot: &mut Slot, reply: Reply, now: Instant) -> Vec<Notice> {
        slot.error = None;
        phase::step(&mut slot.health, phase::Event::Landed);
        if let (Some(forge), host) = (slot.forge, slot.host.clone().unwrap_or_default()) {
            // A host that answers after its pause is over is no longer rate limited: the count starts over. An answer that comes while it is
            // paused is of a poll that began before the limit and says nothing about it (t3code: a success only counts for the generation it began in).
            if self.pauses.get(&(forge, host.clone())).is_some_and(|p| p.until <= now) {
                self.pauses.remove(&(forge, host));
            }
        }
        let mut notices = Vec::new();
        match reply.step {
            Step::NoRequest => {
                slot.open = false;
                slot.known = None;
                slot.fingerprint = None;
                slot.read_at = None;
                slot.next = Some(now + QUIET_EVERY);
                // A request that ended keeps its words on the sidebar until they have been shown long enough; the memory of it stays, so that
                // reopening it is told apart from a new request.
                if !slot.seen.as_ref().is_some_and(Seen::ended) {
                    slot.seen = None;
                }
                if !self.latest.get(id).is_some_and(|l| l.ended) {
                    self.found.remove(id);
                    self.latest.remove(id);
                }
            }
            Step::Unchanged => {
                slot.next = Some(now + OPEN_EVERY);
            }
            Step::Read { known, fingerprint, read } => {
                let host = forge::host_of(&known.origin);
                if let Some(login) = reply.viewer {
                    self.viewers.insert(host.clone(), login);
                }
                let viewer = self.viewers.get(&host).cloned();
                slot.forge = Some(known.origin.forge);
                slot.host = Some(host);
                let info = read.info();
                let events = match slot.seen.as_mut() {
                    Some(seen) => seen.next(&read, viewer.as_deref()),
                    None => {
                        slot.seen = Some(Seen::first(&read));
                        Vec::new()
                    }
                };
                slot.read_at = Some(now);
                if slot.seen.as_ref().is_some_and(Seen::ended) {
                    // Merged or closed: watching it ends. The poll goes back to looking for an open request of the branch; this one is told apart if
                    // it is reopened.
                    slot.open = false;
                    slot.known = None;
                    slot.fingerprint = None;
                    slot.next = Some(now + QUIET_EVERY);
                } else {
                    slot.open = true;
                    slot.known = Some(known);
                    slot.fingerprint = fingerprint;
                    slot.next = Some(now + OPEN_EVERY);
                }
                // Every read is kept for Automations, not only those with news: a `forge` automation that was not listening replays from the latest read when it listens again.
                self.reads.push(Reading { space: id.to_owned(), read: (*read).clone(), events: events.clone(), viewer: viewer.clone() });
                for event in events {
                    self.latest.insert(id.to_owned(), Latest { words: event.words(), bad: event.is_bad(), good: is_good(&event), at: now, ended: matches!(event, Event::Ended { .. }) });
                    notices.push(Notice::Event { space: id.to_owned(), info: info.clone(), event });
                }
                self.found.insert(id.to_owned(), info);
            }
        }
        notices
    }

    /// What a poll that failed says: a rate limit pauses, a missing CLI or login stops, anything else backs off, and 8 hard failures in a row give
    /// the request up.
    fn failed(&mut self, slot: &mut Slot, error: ForgeError, now: Instant) -> Vec<Notice> {
        let mut notices = Vec::new();
        slot.forge = error.forge().or(slot.forge);
        if let Some(host) = error.host() {
            slot.host = Some(host.to_ascii_lowercase());
        }
        slot.error = Some(error.clone());
        if let (ForgeError::RateLimited(_), Some(forge)) = (&error, slot.forge) {
            let pause = self.pauses.entry((forge, slot.host.clone().unwrap_or_default())).or_insert(Pause { attempt: 0, until: now });
            pause.attempt += 1;
            pause.until = now + pause_for(pause.attempt);
            slot.next = Some(pause.until);
            return notices;
        }
        let hard = !matches!(error, ForgeError::Offline(_) | ForgeError::Timeout(_) | ForgeError::RateLimited(_));
        for effect in phase::step(&mut slot.health, if hard { phase::Event::Hard } else { phase::Event::Soft }) {
            if let Some(wait) = phase::wait(effect, slot.open) {
                slot.next = Some(now + wait);
            }
        }
        if let Some(stop) = Stop::of(&error) {
            self.stop(stop.clone());
            if !self.told.contains(&stop) {
                self.told.push(stop.clone());
                notices.push(Notice::Cli { forge: stop.forge, host: stop.host, missing: matches!(error, ForgeError::MissingCli(_)) });
            }
        }
        notices
    }

    /// Puts the words of an event on `space`'s line as if it had just happened: a scene (which calls no forge) and the tests make them so.
    pub fn show_event(&mut self, space: &str, words: &str, bad: bool, good: bool, now: Instant) {
        self.latest.insert(space.to_owned(), Latest { words: words.to_owned(), bad, good, at: now, ended: false });
    }

    /// The latest event of `space`'s request, while it is worth showing.
    pub fn latest_of(&self, space: &str, now: Instant) -> Option<&Latest> {
        self.latest.get(space).filter(|l| now.saturating_duration_since(l.at) < EVENT_SHOWN)
    }

    /// Lets go of events shown long enough, and of a request that ended once its words are gone: whether anything changed.
    pub fn expire(&mut self, now: Instant) -> bool {
        let old: Vec<String> = self.latest.iter().filter(|(_, l)| now.saturating_duration_since(l.at) >= EVENT_SHOWN).map(|(id, _)| id.clone()).collect();
        for id in &old {
            if self.latest.remove(id).is_some_and(|l| l.ended) {
                self.found.remove(id);
            }
        }
        !old.is_empty()
    }

    /// Whether `space`'s request is given up on after 8 failures in a row.
    pub fn is_given_up(&self, space: &str) -> bool {
        self.slots.get(space).is_some_and(|s| s.health.is_given_up())
    }

    /// Where `space`'s open request is (its project and number), when the watcher has found it.
    pub fn known_of(&self, space: &str) -> Option<&Known> {
        self.slots.get(space).and_then(|s| s.known.as_ref())
    }

    /// The account's login on `host`, once it was asked for (the first read of a request on it asks).
    pub fn viewer_of(&self, host: &str) -> Option<&str> {
        self.viewers.get(host).map(String::as_str)
    }

    /// Says who the account is on `host`, as a read of a request would have found out (a scene or a test: it never asks a forge).
    pub fn know_viewer(&mut self, host: &str, login: &str) {
        self.viewers.insert(host.to_owned(), login.to_owned());
    }
}

/// Settled good news: the checks passed, an approval, merged.
fn is_good(event: &Event) -> bool {
    match event {
        Event::ChecksPassed { .. } | Event::Ended { merged: true } => true,
        Event::Review { state, .. } => *state == forge::ReviewState::Approved,
        _ => false,
    }
}

/// Whether a request that targets `target` is aimed somewhere else than the branch the Change view compared the work with (`against`, as
/// `origin/main` or `main`). A view that compared with nothing has nothing to differ from.
pub fn targets_elsewhere(against: Option<&str>, target: &str) -> bool {
    let Some(against) = against else { return false };
    !target.is_empty() && against != target && against.split_once('/').is_none_or(|(_, branch)| branch != target)
}

impl Rundr {
    /// The spaces that can have a request, with what each is: on this computer, in a checkout, on a branch.
    pub fn request_wants(&self) -> Vec<(String, Look)> {
        self.model
            .spaces
            .iter()
            .filter(|sp| !self.change_is_remote(&sp.id))
            .filter_map(|sp| {
                let info = self.model.space_info(sp)?;
                let branch = info.branch.clone().filter(|_| !info.repo.is_empty())?;
                let top = if info.top.is_empty() { self.folder_for(&sp.id) } else { info.top.clone() };
                Some((sp.id.clone(), Look { top, branch, head: info.head.clone() }))
            })
            .collect()
    }

    /// The checkout of a space on this computer: where its request's calls run.
    pub fn request_top(&self, space: &str) -> Option<std::path::PathBuf> {
        let sp = self.model.space(space).filter(|sp| !self.change_is_remote(&sp.id))?;
        let info = self.model.space_info(sp)?;
        Some(std::path::PathBuf::from(if info.top.is_empty() { self.folder_for(&sp.id) } else { info.top.clone() }))
    }

    /// The polls to start now (see [`Watcher::plan`]); none under `--scene`, which never calls a forge, and none with the setting off.
    pub fn request_starts(&mut self, now: Instant) -> Vec<(String, Look)> {
        self.requests.note_window(self.window_active, now);
        if crate::scenes::requested() {
            return Vec::new();
        }
        if !self.settings.watch_requests {
            self.requests.clear();
            return Vec::new();
        }
        let wants = self.request_wants();
        self.requests.plan(&wants, now)
    }

    /// Starts the polls that are due, each on a thread of its own, and wakes nothing: the answer is posted when it lands. Whether anything the
    /// view shows changed (an event's words that were shown long enough).
    pub fn poll_requests(&mut self) -> bool {
        let now = Instant::now();
        let expired = self.requests.expire(now);
        for (id, look) in self.request_starts(now) {
            let ask = self.requests.ask(&id, now);
            let probe = self.requests.probe;
            self.host.spawn("rundr-request", move |host| {
                let result = probe(Path::new(&look.top), &ask);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_answered(&id, &look, result, Instant::now()));
            });
        }
        self.poll_request_details();
        let landed = self.poll_request_discussions();
        expired || landed
    }

    /// A poll ended: what it found is kept, and the person is told what the watcher says: a toast and a system notification for each event. (The agent is told by an automation:
    /// `poll_automations` takes this poll's read from the watcher.)
    pub fn request_answered(&mut self, id: &str, look: &Look, result: Result<Reply, ForgeError>, now: Instant) {
        if !self.settings.watch_requests {
            return;
        }
        for notice in self.requests.finish(id, look, result, now) {
            match notice {
                Notice::Cli { forge, host, missing } => self.toast(cli_words(forge, host.as_deref(), missing), "", false, None),
                Notice::Event { space, info, event } => {
                    let name = self.model.space(&space).map(|sp| self.model.space_name(sp, &self.home())).unwrap_or_else(|| space.clone());
                    let title = format!("{name}: {} {}", forge::reference(&info), event.words());
                    let body = match &event {
                        Event::ChecksFailed { .. } | Event::ChecksFinished { .. } => tell::line_of(&event, info.forge),
                        _ => tell::clean(&info.title, 200),
                    };
                    if self.settings.notifications && self.settings.alert_choice(crate::alerts::Kind::of_event(&event).id()).notify {
                        crate::alerts::notify(&format!("request-{}", info.number), &title, &body, "");
                    }
                    self.toast(title, body, event.is_bad(), None);
                }
            }
        }
    }

    /// The request a space has, from the native watcher.
    pub fn request_info(&self, space: &str) -> Option<&RequestInfo> {
        self.requests.found.get(space)
    }

    /// The words of the latest event of a space's request, while they are shown, and how long ago it happened: `(words, age)`. The Overview
    /// puts them after the request's state word (`checks failing · review from alice 2m ago`), muted: an event never replaces the state.
    pub fn request_event(&self, space: &str) -> Option<(&str, Duration)> {
        let now = Instant::now();
        self.requests.latest_of(space, now).map(|l| (l.words.as_str(), now.saturating_duration_since(l.at)))
    }

    /// The latest event's words of every space that has them, for the sidebar's lines.
    pub fn request_events(&self) -> HashMap<String, (String, bool, bool)> {
        let now = Instant::now();
        self.requests.found.keys().filter_map(|id| self.requests.latest_of(id, now).map(|l| (id.clone(), (l.words.clone(), l.bad, l.good)))).collect()
    }

    /// `requests.refresh`: look at every space now.
    pub fn refresh_requests(&mut self) -> Result<(), String> {
        // The Overview in front reads its request again, whatever the setting says: it is the one thing a refresh can do with watching off. So does
        // Review once it has a diff to place the threads of the discussion against.
        let overview = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == crate::change::Mode::Overview)).map(str::to_owned);
        let reading = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == crate::change::Mode::Overview || (v.mode == crate::change::Mode::Review && v.ready_to_read()))).map(str::to_owned);
        if let Some(id) = &overview {
            self.requests.want_details(id, true);
        }
        if let Some(id) = &reading {
            self.requests.want_talk(id, true);
        }
        if !self.settings.watch_requests {
            return if reading.is_some() { Ok(()) } else { Err("Watching requests is off: turn on Watch requests in Settings".into()) };
        }
        // What was learned of each host (which reads it takes, whether `glab` is signed in to it) is asked again.
        forge::glab::forget_reads(None);
        self.requests.refresh();
        Ok(())
    }

    /// The address to open for a space's request: the forge's, https, and on the origin's own host.
    pub fn request_url(&self, space: &str) -> Result<String, String> {
        if let Some(info) = self.request_info(space) {
            return info.openable_url().map(str::to_owned).ok_or_else(|| format!("{:?} is not an https address on {}, so it is not opened", info.url, info.host));
        }
        // With watching off a refresh of the Overview still reads the request: its address opens the same way.
        let details = self.request_details_of(space).ok_or("this space has no request to open")?;
        details.openable_url().map(str::to_owned).ok_or_else(|| format!("{:?} is not an https address on {}, so it is not opened", details.url, details.host))
    }

    /// Opens a space's request in the browser, as a link in a terminal opens.
    pub fn open_request(&mut self, space: &str) -> Result<(), String> {
        let url = self.request_url(space)?;
        crate::change::overview::open_url(&url);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::forge::watch::Watched;
    use rundr_explain::forge::{Checks, Review};

    pub(super) fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    pub(super) fn look(branch: &str, head: &str) -> Look {
        Look { top: "/work/app".into(), branch: branch.into(), head: head.into() }
    }

    pub(super) fn wants(ids: &[&str]) -> Vec<(String, Look)> {
        ids.iter().map(|id| (id.to_string(), look("fix", "a1"))).collect()
    }

    pub(super) fn info(forge: Forge, number: u64, checks: Checks, review: Review) -> RequestInfo {
        RequestInfo {
            number,
            forge,
            host: "gitlab.com".into(),
            title: "Fix it".into(),
            url: "https://gitlab.com/a/b/-/merge_requests/1".into(),
            draft: false,
            checks,
            review,
            conflicts: false,
            target_branch: "main".into(),
            head_sha: None,
        }
    }

    pub(super) fn open(number: u64) -> Result<Option<RequestInfo>, ForgeError> {
        Ok(Some(info(Forge::Gitlab, number, Checks::Passing, Review::Pending)))
    }

    pub(super) fn ids(started: &[(String, Look)]) -> Vec<&str> {
        started.iter().map(|(id, _)| id.as_str()).collect()
    }

    /// A full read of a request that looks as `info` says: one check of the state's standing, the review as given, the conflicts and the head.
    pub(super) fn watched_of(info: &RequestInfo) -> Watched {
        let check = |status| forge::Check { name: "build".into(), status, url: None, external_url: None, duration: None, group: None };
        let checks = match info.checks {
            Checks::Passing => vec![check(forge::CheckStatus::Passing)],
            Checks::Failing => vec![check(forge::CheckStatus::Failing)],
            Checks::Running => vec![check(forge::CheckStatus::Running)],
            Checks::None | Checks::Unknown => Vec::new(),
        };
        Watched {
            details: forge::RequestDetails {
                number: info.number,
                forge: info.forge,
                host: info.host.clone(),
                url: info.url.clone(),
                state: forge::RequestState::Open,
                title: info.title.clone(),
                description: String::new(),
                description_cut: false,
                author: "me".into(),
                draft: info.draft,
                source_branch: "fix".into(),
                target_branch: info.target_branch.clone(),
                head_sha: info.head_sha.clone(),
                diff_refs: None,
                created_at: None,
                updated_at: None,
                reviewers: Vec::new(),
                labels: Vec::new(),
                conflicts: info.conflicts,
                mergeable: Some(!info.conflicts),
                checks,
                checks_more: false,
            },
            review: info.review,
            remarks: Vec::new(),
            unresolved: None,
            reads: None,
        }
    }

    /// Where `info`'s request is: the project its address names.
    pub(super) fn known_of(info: &RequestInfo) -> Known {
        let repo_arg = if info.host == "gitlab.com" || info.forge == Forge::Github { "a/b".to_string() } else { format!("https://{}/a/b", info.host) };
        Known { origin: rundr_explain::change::Origin { forge: info.forge, repo_arg }, number: info.number }
    }

    pub(super) fn step_of(read: Watched) -> Step {
        let known = known_of(&read.info());
        Step::Read { known, fingerprint: Some(Fingerprint { status: format!("{:?}", read.details.checks), remarks: String::new() }), read: Box::new(read) }
    }

    /// What a poll answers for a request that looks as `r` says (none: no open request), or its failure.
    pub(super) fn reply(r: Result<Option<RequestInfo>, ForgeError>) -> Result<Reply, ForgeError> {
        r.map(|found| Reply { viewer: None, step: found.map_or(Step::NoRequest, |info| step_of(watched_of(&info))) })
    }

    /// Starts and ends one space's poll, at `t0 + secs`.
    pub(super) fn answer(w: &mut Watcher, id: &str, l: &Look, r: Result<Option<RequestInfo>, ForgeError>, t0: Instant, secs: u64) -> Vec<Notice> {
        w.finish(id, l, reply(r), at(t0, secs))
    }

    #[test]
    fn a_space_is_looked_at_when_it_first_appears_and_not_again_while_that_look_runs() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        assert_eq!(ids(&w.plan(&w1, t0)), ["sp1"]);
        assert!(w.plan(&w1, at(t0, 1)).is_empty(), "the first look has not ended");
        assert!(w.plan(&w1, at(t0, 1000)).is_empty(), "however long it takes");
    }

    #[test]
    fn a_space_with_a_request_is_looked_at_every_90_seconds_and_one_without_every_5_minutes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w2 = wants(&["with", "without"]);
        assert_eq!(w.plan(&w2, t0).len(), 2);
        answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 1);
        answer(&mut w, "without", &look("fix", "a1"), Ok(None), t0, 1);
        assert!(w.plan(&w2, at(t0, 90)).is_empty(), "89 s after the answer");
        assert_eq!(ids(&w.plan(&w2, at(t0, 91))), ["with"]);
        answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 91);
        assert!(w.plan(&w2, at(t0, 180)).is_empty(), "89 s after the second answer");
        // The space without a request waits five minutes from its answer.
        let only = wants(&["without"]);
        assert!(w.plan(&only, at(t0, 300)).is_empty());
        assert_eq!(ids(&w.plan(&only, at(t0, 301))), ["without"], "300 s after its answer");
        assert_eq!(QUIET_EVERY, Duration::from_secs(300));
        assert_eq!(OPEN_EVERY, Duration::from_secs(90));
    }

    #[test]
    fn a_new_branch_or_head_is_looked_at_at_once_even_before_the_interval_and_the_old_request_goes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = |l: Look| vec![("sp1".to_string(), l)];
        w.plan(&one(look("fix", "a1")), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        assert!(w.request_for("sp1").is_some());
        // A new commit on the same branch: asked again, and the request stays up until the answer.
        assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, 5))), ["sp1"]);
        assert!(w.request_for("sp1").is_some());
        answer(&mut w, "sp1", &look("fix", "b2"), open(7), t0, 6);
        // Another branch: the old branch's request is gone the moment it is seen, and the new branch is asked about.
        assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 8))), ["sp1"]);
        assert!(w.request_for("sp1").is_none());
    }

    #[test]
    fn an_answer_for_a_branch_the_space_has_left_is_dropped() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = |l: Look| vec![("sp1".to_string(), l)];
        w.plan(&one(look("fix", "a1")), t0);
        // The space moves to another branch while the first look runs: that look is held back, and its answer is not the new branch's.
        assert!(w.plan(&one(look("other", "c3")), at(t0, 1)).is_empty());
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 2);
        assert!(w.request_for("sp1").is_none());
        assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 3))), ["sp1"], "and the new branch is looked at next");
    }

    #[test]
    fn never_more_than_two_looks_run_and_the_rest_wait_for_a_place() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w4 = wants(&["a", "b", "c", "d"]);
        assert_eq!(ids(&w.plan(&w4, t0)), ["a", "b"]);
        assert!(w.plan(&w4, at(t0, 1)).is_empty());
        answer(&mut w, "a", &look("fix", "a1"), Ok(None), t0, 2);
        assert_eq!(ids(&w.plan(&w4, at(t0, 2))), ["c"], "one place is free");
        answer(&mut w, "b", &look("fix", "a1"), Ok(None), t0, 3);
        answer(&mut w, "c", &look("fix", "a1"), Ok(None), t0, 3);
        assert_eq!(ids(&w.plan(&w4, at(t0, 3))), ["d"]);
    }

    #[test]
    fn a_failure_waits_twice_as_long_each_time_up_to_fifteen_minutes_and_a_success_starts_over() {
        assert_eq!(backoff(1, true), Duration::from_secs(180));
        assert_eq!(backoff(2, true), Duration::from_secs(360));
        assert_eq!(backoff(3, true), Duration::from_secs(720));
        assert_eq!(backoff(4, true), BACKOFF_MAX);
        assert_eq!(backoff(1, false), Duration::from_secs(600));
        assert_eq!(backoff(2, false), BACKOFF_MAX);
        assert_eq!(backoff(40, false), BACKOFF_MAX);
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        let boom = || Err(ForgeError::Offline(Forge::Gitlab));
        w.plan(&w1, t0);
        answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 1);
        assert!(w.plan(&w1, at(t0, 600)).is_empty(), "10 minutes: the quiet interval doubled is 601 s after the answer");
        assert_eq!(w.plan(&w1, at(t0, 602)).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 602);
        assert!(w.plan(&w1, at(t0, 602 + 899)).is_empty(), "now the cap, 15 minutes");
        assert_eq!(w.plan(&w1, at(t0, 602 + 900)).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1502);
        assert!(w.plan(&w1, at(t0, 1502 + 89)).is_empty());
        assert_eq!(w.plan(&w1, at(t0, 1502 + 90)).len(), 1, "back to the plain interval");
    }

    #[test]
    fn a_missing_cli_or_login_stops_that_forge_until_a_refresh_and_is_said_once_per_forge() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w3 = wants(&["a", "b", "c"]);
        assert_eq!(w.plan(&w3, t0).len(), 2);
        let said = answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
        assert_eq!(said, [Notice::Cli { forge: Forge::Gitlab, host: None, missing: true }]);
        // The other gitlab space that was running ends the same way: not said again.
        assert_eq!(answer(&mut w, "b", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1), []);
        assert!(w.is_stopped(Forge::Gitlab));
        // `a` and `b` know their forge: never asked again, however long it is. `c` never answered, so it is asked once.
        assert_eq!(ids(&w.plan(&w3, at(t0, 100_000))), ["c"]);
        assert_eq!(answer(&mut w, "c", &look("fix", "a1"), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())), t0, 100_001), [Notice::Cli { forge: Forge::Github, host: Some("github.com".into()), missing: false }]);
        assert!(w.plan(&w3, at(t0, 200_000)).is_empty());
        // A refresh asks again; a second failure of a forge already told about is silent.
        w.refresh();
        assert!(!w.is_stopped(Forge::Gitlab));
        assert_eq!(w.plan(&w3, at(t0, 200_001)).len(), 2);
        assert_eq!(answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 200_002), []);
        assert!(w.is_stopped(Forge::Gitlab), "and it stops again");
    }

    #[test]
    fn the_words_of_the_cli_notices() {
        assert_eq!(cli_words(Forge::Gitlab, None, true), "glab is not installed: requests are not watched");
        assert_eq!(cli_words(Forge::Github, Some("github.com"), false), "Run `gh auth login` to watch requests");
        assert_eq!(cli_words(Forge::Gitlab, Some("gitlab.corp.example"), false), "glab is not signed in to gitlab.corp.example: run `glab auth login --hostname gitlab.corp.example` to watch its requests");
    }

    #[test]
    fn a_failure_that_is_not_about_the_cli_backs_off_quietly() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        w.plan(&w1, t0);
        for error in [ForgeError::Offline(Forge::Github), ForgeError::Timeout(Forge::Github), ForgeError::Failed("x".into())] {
            w.slots.get_mut("sp1").unwrap().running = true;
            w.running = 1;
            assert_eq!(w.finish("sp1", &look("fix", "a1"), Err(error), t0), []);
        }
        assert!(!w.is_stopped(Forge::Github));
    }

    #[test]
    fn nothing_runs_once_the_window_has_been_inactive_for_more_than_ten_minutes_and_everything_is_due_when_it_returns() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        w.note_window(true, t0);
        assert_eq!(w.plan(&w1, t0).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        w.note_window(false, at(t0, 10));
        w.note_window(false, at(t0, 400));
        assert_eq!(w.plan(&w1, at(t0, 100)).len(), 1, "inactive for 90 s: still watching, so a toast can come while another app is in front");
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 101);
        assert!(w.awake(at(t0, 610)) && !w.awake(at(t0, 611)), "ten minutes after the window left");
        assert!(w.plan(&w1, at(t0, 5000)).is_empty(), "long inactive: nothing");
        w.note_window(true, at(t0, 5001));
        assert_eq!(w.plan(&w1, at(t0, 5001)).len(), 1, "back in front: what is due runs");
    }

    #[test]
    fn a_space_that_is_gone_is_forgotten_with_its_request_and_its_running_look_is_dropped() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        w.plan(&wants(&["sp1", "sp2"]), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        assert!(w.plan(&wants(&["sp2"]), at(t0, 2)).is_empty());
        assert!(w.request_for("sp1").is_none());
        // The answer of the look that was running arrives after the space left: nothing happens.
        assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 3), []);
        assert!(w.request_for("sp1").is_none());
    }

    impl Watcher {
        fn request_for(&self, id: &str) -> Option<&RequestInfo> {
            self.found.get(id)
        }
    }

    fn run(w: &mut Watcher, id: &str, t0: Instant, secs: u64, r: RequestInfo) -> Vec<Notice> {
        w.slots.entry(id.into()).or_default().running = true;
        w.slots.get_mut(id).unwrap().wanted = Some(look("fix", "a1"));
        w.running += 1;
        w.finish(id, &look("fix", "a1"), reply(Ok(Some(r))), at(t0, secs))
    }

    /// A poll that reads `read`, by an account called `me`.
    fn run_read(w: &mut Watcher, id: &str, t0: Instant, secs: u64, read: Watched) -> Vec<Notice> {
        w.slots.entry(id.into()).or_default().running = true;
        w.slots.get_mut(id).unwrap().wanted = Some(look("fix", "a1"));
        w.running += 1;
        w.finish(id, &look("fix", "a1"), Ok(Reply { step: step_of(read), viewer: Some("me".into()) }), at(t0, secs))
    }

    fn events_of(notices: &[Notice]) -> Vec<&Event> {
        notices.iter().filter_map(|n| if let Notice::Event { event, .. } = n { Some(event) } else { None }).collect()
    }

    #[test]
    fn a_failing_check_the_checks_passing_and_a_conflict_are_said_once_each_and_the_first_look_says_nothing() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let state = |checks| watched_of(&info(Forge::Gitlab, 565, checks, Review::Pending));
        // The first look, even of a request that is failing, says nothing.
        assert_eq!(run_read(&mut w, "sp1", t0, 0, state(Checks::Failing)), []);
        // The same state again: nothing. A check that runs is not worth saying.
        assert_eq!(run_read(&mut w, "sp1", t0, 90, state(Checks::Failing)), []);
        assert_eq!(run_read(&mut w, "sp1", t0, 180, state(Checks::Running)), []);
        let passed = run_read(&mut w, "sp1", t0, 270, state(Checks::Passing));
        assert!(matches!(passed.as_slice(), [Notice::Event { space, event: Event::ChecksPassed { count: 1 }, info }] if space == "sp1" && info.number == 565), "{passed:?}");
        assert_eq!(run_read(&mut w, "sp1", t0, 360, state(Checks::Passing)), [], "never again for the same state");
        // Failing after that: said once, with the job's name.
        let failed = run_read(&mut w, "sp1", t0, 450, state(Checks::Failing));
        assert!(matches!(events_of(&failed).as_slice(), [Event::ChecksFailed { jobs }] if jobs.len() == 1 && jobs[0].name == "build"), "{failed:?}");
        assert_eq!(run_read(&mut w, "sp1", t0, 540, state(Checks::Failing)), []);
        // A conflict is said once.
        assert_eq!(run_read(&mut w, "sp1", t0, 600, state(Checks::Passing)).len(), 1, "passing again");
        let mut conflicted = state(Checks::Passing);
        conflicted.details.conflicts = true;
        conflicted.details.mergeable = Some(false);
        assert_eq!(events_of(&run_read(&mut w, "sp1", t0, 700, conflicted.clone())), [&Event::Conflicts]);
        assert_eq!(run_read(&mut w, "sp1", t0, 790, conflicted), []);
    }

    #[test]
    fn a_request_first_seen_blocked_and_another_requests_state_are_not_changes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let bad = |n| info(Forge::Github, n, Checks::Failing, Review::Pending);
        // A look that found nothing, then a request already failing: there was nothing being watched to change.
        w.slots.entry("sp1".into()).or_default().wanted = Some(look("fix", "a1"));
        w.slots.get_mut("sp1").unwrap().running = true;
        w.running = 1;
        w.finish("sp1", &look("fix", "a1"), reply(Ok(None)), t0);
        assert_eq!(run(&mut w, "sp1", t0, 10, bad(5)), []);
        // A different request on the branch (the first was merged, a new one opened): its first state says nothing.
        assert_eq!(run(&mut w, "sp1", t0, 20, info(Forge::Github, 6, Checks::Passing, Review::Pending)), []);
        let after = run(&mut w, "sp1", t0, 30, bad(6));
        assert_eq!(after.len(), 1);
        // A failed look in between does not forget the state: no repeat when the failure ends.
        w.slots.get_mut("sp1").unwrap().running = true;
        w.running = 1;
        w.finish("sp1", &look("fix", "a1"), Err(ForgeError::Offline(Forge::Github)), at(t0, 40));
        assert_eq!(run(&mut w, "sp1", t0, 50, bad(6)), []);
    }

    #[test]
    fn clearing_the_watcher_for_the_setting_forgets_requests_but_not_what_the_person_was_told() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        w.plan(&wants(&["sp1"]), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
        run(&mut w, "sp2", t0, 2, info(Forge::Github, 1, Checks::Passing, Review::Pending));
        assert!(w.clear());
        assert!(w.found.is_empty() && !w.is_stopped(Forge::Gitlab));
        assert!(!w.clear());
        // Turned on again, the CLI is still missing: not said a second time.
        w.plan(&wants(&["sp1"]), at(t0, 10));
        assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 11), []);
    }

    #[test]
    fn a_request_to_a_branch_other_than_the_one_the_view_compares_with_is_noticed() {
        assert!(!targets_elsewhere(Some("origin/main"), "main"));
        assert!(!targets_elsewhere(Some("main"), "main"));
        assert!(!targets_elsewhere(Some("origin/release/1.2"), "release/1.2"));
        assert!(targets_elsewhere(Some("origin/main"), "develop"));
        assert!(targets_elsewhere(Some("origin/main"), "release/1.2"));
        assert!(!targets_elsewhere(None, "develop"), "compared with no branch: nothing to differ from");
        assert!(!targets_elsewhere(Some("origin/main"), ""), "a target the forge did not say");
    }

    // ---- the window's side ------------------------------------------------------------------------------------------------

    /// A window over a folder of its own with the `change-review` scene's spaces: `sp1` a worktree on `feature/hunk-signatures`, `sp2` on `main`.
    fn window(name: &str) -> (Rundr, crate::tmp::Tmp) {
        let home = crate::tmp::Tmp::new(&format!("requests-{name}"));
        crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
        let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "change-review").unwrap();
        build(&mut s);
        s.settings.notifications = false;
        (s, home)
    }

    fn titles(s: &mut Rundr) -> Vec<(String, bool)> {
        s.pump_toasts(&mut rune::Tx::default());
        s.shown_toasts().into_iter().map(|t| (t.title, t.error)).collect()
    }

    #[test]
    fn the_spaces_to_watch_are_the_local_ones_in_a_checkout_on_a_branch_and_the_commit_is_part_of_the_question() {
        let (mut s, _home) = window("wants");
        s.model.folder_info.get_mut("t1").unwrap().head = "a1".into();
        let wants = s.request_wants();
        assert_eq!(wants.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
        assert_eq!(wants[0].1, Look { top: "/work/rundr-wt-signatures".into(), branch: "feature/hunk-signatures".into(), head: "a1".into() });
        // A detached head, a folder that is no repository and a space on another machine are not asked about.
        s.model.folder_info.get_mut("t3").unwrap().branch = None;
        s.model.folder_info.get_mut("t1").unwrap().repo.clear();
        assert!(s.request_wants().is_empty());
        s.model.folder_info.get_mut("t1").unwrap().repo = "/work/rundr/.git".into();
        s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
        assert!(s.request_wants().is_empty());
    }

    #[test]
    fn a_commit_a_checkout_or_a_new_space_is_looked_at_at_once_and_nothing_else_before_its_time() {
        let (mut s, _home) = window("starts");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        assert_eq!(started.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"], "both at first sight (two at most)");
        let look = started[0].1.clone();
        s.request_answered("sp1", &look, reply(Ok(None)), at(t0, 1));
        s.request_answered("sp2", &started[1].1, reply(Ok(None)), at(t0, 1));
        assert!(s.request_starts(at(t0, 2)).is_empty(), "nothing is due");
        // The folders look found HEAD elsewhere (a commit, a pull): that space is asked again, at once.
        s.model.folder_info.get_mut("t1").unwrap().head = "b2".into();
        assert_eq!(s.request_starts(at(t0, 3)).iter().map(|(id, l)| (id.as_str(), l.head.as_str())).collect::<Vec<_>>(), [("sp1", "b2")]);
    }

    #[test]
    fn with_watch_requests_off_nothing_is_looked_at_and_what_was_found_goes() {
        let (mut s, _home) = window("off");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        let l = started[0].1.clone();
        s.request_answered("sp1", &l, reply(open(565)), at(t0, 1));
        assert!(s.request_info("sp1").is_some());
        s.settings.watch_requests = false;
        assert!(s.request_starts(at(t0, 1000)).is_empty());
        assert!(s.request_info("sp1").is_none(), "the line goes: a running herdr-mr-watch is read again");
        // An answer that was still on its way is not kept either.
        s.request_answered("sp1", &l, reply(open(565)), at(t0, 1001));
        assert!(s.request_info("sp1").is_none());
        // With no view that reads (Review's diff or the Overview) a refresh has nothing to do with watching off: it says so. Review in front has its threads to read
        // (`change::discuss_tests`).
        s.changes.clear();
        assert!(s.refresh_requests().unwrap_err().contains("Watch requests"));
    }

    #[test]
    fn an_event_raises_one_toast_that_names_the_space_and_the_event_and_the_first_look_raises_none() {
        let (mut s, _home) = window("toasts");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        let l = started[0].1.clone();
        let answer = |s: &mut Rundr, secs: u64, checks| {
            s.requests.slots.get_mut("sp1").unwrap().running = true;
            s.request_answered("sp1", &l, reply(Ok(Some(info(Forge::Gitlab, 565, checks, Review::Pending)))), at(t0, secs));
        };
        s.requests.slots.get_mut("sp1").unwrap().running = true;
        answer(&mut s, 1, Checks::Failing);
        assert!(titles(&mut s).is_empty(), "the first look says nothing, even of a failing request");
        for (secs, checks) in [(100, Checks::Failing), (200, Checks::Running)] {
            answer(&mut s, secs, checks);
        }
        assert!(titles(&mut s).is_empty(), "the same state, and a state that is not worth saying");
        answer(&mut s, 300, Checks::Passing);
        assert_eq!(titles(&mut s), [("rundr-wt-signatures: !565 checks passed".to_owned(), false)]);
        answer(&mut s, 400, Checks::Failing);
        let said = titles(&mut s);
        assert_eq!(said.len(), 2);
        assert_eq!(said[1], ("rundr-wt-signatures: !565 checks failing".to_owned(), true), "a failing check is an error toast");
        assert_eq!(s.shown_toasts()[1].body, "check failed: \"build\"", "and says which check");
    }

    #[test]
    fn a_missing_cli_is_one_quiet_toast_per_forge_for_the_run_and_a_refresh_asks_again_without_another() {
        let (mut s, _home) = window("cli");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        s.request_answered("sp1", &started[0].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
        s.request_answered("sp2", &started[1].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
        assert_eq!(titles(&mut s), [("glab is not installed: requests are not watched".to_owned(), false)]);
        s.refresh_requests().expect("the setting is on");
        let again = s.request_starts(at(t0, 2));
        assert_eq!(again.len(), 2, "both are asked again");
        s.request_answered("sp1", &again[0].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 3));
        assert_eq!(titles(&mut s).len(), 1, "and it is not said a second time");
    }

    #[test]
    fn only_an_https_address_on_the_origins_host_opens_and_a_space_with_no_request_says_so() {
        let (mut s, _home) = window("open");
        let mut good = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
        good.url = "https://gitlab.com/acme/rundr/-/merge_requests/565".into();
        s.requests.found.insert("sp1".into(), good.clone());
        assert_eq!(s.request_url("sp1"), Ok("https://gitlab.com/acme/rundr/-/merge_requests/565".to_owned()));
        for bad in ["http://gitlab.com/a", "https://gitlab.com.evil.example/a", "https://evil.example/gitlab.com", "https://gitlab.com@evil.example/", "file:///etc/passwd", ""] {
            good.url = bad.into();
            s.requests.found.insert("sp1".into(), good.clone());
            assert!(s.request_url("sp1").unwrap_err().contains("not opened"), "{bad:?}");
        }
        assert!(s.request_url("sp2").unwrap_err().contains("no request"));
        // As a command, a refusal is the command's error, and nothing is opened.
        let answer = s.run_as("request.open", serde_json::json!({ "space": "sp1" }), false, &mut Tx::default());
        assert!(answer["error"].as_str().unwrap().contains("not opened"), "{answer}");
        let none = s.run_as("request.open", serde_json::json!({ "space": "sp2" }), false, &mut Tx::default());
        assert!(none["error"].as_str().unwrap().contains("no request"), "{none}");
    }

    // ---- the details of a request, for the Change view's Overview ---------------------------------------------------------------------------

    fn detail_of(number: u64) -> forge::RequestDetails {
        let mut details = crate::change::fixture_overview::details(0);
        details.number = number;
        details
    }

    /// A watcher that has found a request for each of `spaces` (number 565, the head `a1`) and has been told the Overview of each is shown.
    fn watching(spaces: &[&str]) -> (Watcher, Instant) {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let wanted = wants(spaces);
        // The looks start two at a time: each is answered at once, so the next two start.
        loop {
            let started = w.plan(&wanted, t0);
            if started.is_empty() {
                break;
            }
            for (id, l) in &started {
                let mut found = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
                found.head_sha = Some("a1".into());
                answer(&mut w, id, l, Ok(Some(found)), t0, 0);
                w.want_details(id, false);
            }
        }
        (w, t0)
    }

    fn started(w: &mut Watcher, spaces: &[&str], now: Instant, watching: bool) -> Vec<(String, Option<u64>)> {
        w.plan_details(&wants(spaces), now, watching).into_iter().map(|(id, _, number)| (id, number)).collect()
    }

    #[test]
    fn nothing_is_read_until_the_overview_has_been_shown_and_then_once_for_the_request_the_watcher_found() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = wants(&["sp1"]);
        let first = w.plan(&one, t0);
        answer(&mut w, "sp1", &first[0].1, open(565), t0, 0);
        assert!(w.plan_details(&one, at(t0, 1), true).is_empty(), "the Overview was never shown: nothing is asked of the forge");
        w.want_details("sp1", false);
        assert_eq!(started(&mut w, &["sp1"], at(t0, 2), true), [("sp1".to_owned(), Some(565))]);
        assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Loading);
        assert!(started(&mut w, &["sp1"], at(t0, 3), true).is_empty(), "not again while it runs");
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 4));
        let d = w.detail("sp1").unwrap();
        assert_eq!((d.fetch.clone(), d.details.as_ref().map(|d| d.number)), (Fetch::Ready, Some(565)));
        assert!(started(&mut w, &["sp1"], at(t0, 5), true).is_empty(), "read once for what the watcher found: not read on every poll");
    }

    #[test]
    fn a_request_whose_head_checks_or_review_changed_is_read_again_and_one_that_did_not_is_not() {
        let (mut w, t0) = watching(&["sp1"]);
        assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 1));
        // The watcher looks again and finds the same request: nothing to read.
        let mut same = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
        same.head_sha = Some("a1".into());
        for (n, change) in [("head", 0), ("checks", 1), ("review", 2), ("draft", 3), ("conflicts", 4)] {
            let mut found = same.clone();
            match change {
                0 => found.head_sha = Some("b2".into()),
                1 => found.checks = Checks::Failing,
                2 => found.review = Review::Approved,
                3 => found.draft = true,
                _ => found.conflicts = true,
            }
            w.found.insert("sp1".into(), same.clone());
            assert!(started(&mut w, &["sp1"], at(t0, 10), true).is_empty(), "{n}: the same");
            w.found.insert("sp1".into(), found.clone());
            let now = at(t0, 20 + change as u64 * 10);
            assert_eq!(started(&mut w, &["sp1"], now, true).len(), 1, "{n}: read again");
            // What was read is now for the new state, and is kept as it was read, until the new answer lands.
            assert!(w.detail("sp1").unwrap().details.is_some());
            w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), now);
            w.found.insert("sp1".into(), same.clone());
            w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), now);
            // Back to the first state: read once more, to put the details of that state back.
            assert_eq!(started(&mut w, &["sp1"], at(now, 1), true).len(), 1, "{n}: and back");
            w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(now, 2));
        }
    }

    #[test]
    fn reads_share_the_in_flight_cap_with_the_looks_and_back_off_like_them() {
        let (mut w, t0) = watching(&["sp1", "sp2", "sp3"]);
        // Two reads at once at most, whatever the number of spaces; the third waits for one to end.
        let first = started(&mut w, &["sp1", "sp2", "sp3"], t0, true);
        assert_eq!(first.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
        w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::Offline(Forge::Gitlab)), at(t0, 1));
        assert_eq!(started(&mut w, &["sp1", "sp2", "sp3"], at(t0, 2), true).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp3"], "sp1 is backing off, sp2 runs: sp3 takes the free place");
        // A failure waits twice the open interval, as a look does, and then asks again.
        assert!(started(&mut w, &["sp1"], at(t0, 1 + 2 * 90 - 1), true).is_empty());
        w.finish_details("sp3", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 3));
        assert_eq!(started(&mut w, &["sp1"], at(t0, 1 + 2 * 90), true).len(), 1);
        // And a second failure waits four times.
        w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::Timeout(Forge::Gitlab)), at(t0, 200));
        assert!(started(&mut w, &["sp1"], at(t0, 200 + 4 * 90 - 1), true).is_empty());
        assert_eq!(started(&mut w, &["sp1"], at(t0, 200 + 4 * 90), true).len(), 1);
        // The looks count the same places: with two looks running no read starts.
        let (mut busy, t1) = watching(&["sp1", "sp2", "sp3"]);
        let looks = busy.plan(&wants(&["sp1", "sp2", "sp3"]), at(t1, 1000));
        assert_eq!(looks.len(), 2, "two looks run");
        assert!(started(&mut busy, &["sp1", "sp2", "sp3"], at(t1, 1000), true).is_empty(), "so no read does");
    }

    #[test]
    fn a_forge_that_was_given_up_on_is_not_asked_for_details_before_a_refresh_and_a_refresh_asks_anyway() {
        let (mut w, t0) = watching(&["sp1"]);
        assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
        w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
        assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Failed(ForgeError::MissingCli(Forge::Gitlab)));
        assert!(w.is_stopped(Forge::Gitlab), "the looks stop too");
        assert!(started(&mut w, &["sp1"], at(t0, 100_000), true).is_empty());
        w.refresh();
        assert_eq!(started(&mut w, &["sp1"], at(t0, 100_001), true).len(), 1, "a refresh asks again");
    }

    #[test]
    fn with_watching_off_only_a_refresh_reads_and_it_asks_the_forge_for_the_branchs_request_itself() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        w.plan(&wants(&["sp1"]), t0);
        w.want_details("sp1", false);
        assert!(started(&mut w, &["sp1"], at(t0, 1), false).is_empty(), "the Overview alone reads nothing");
        w.want_details("sp1", true);
        assert_eq!(started(&mut w, &["sp1"], at(t0, 2), false), [("sp1".to_owned(), None)], "the watcher has no request, so no number: the lookup finds it");
        assert!(started(&mut w, &["sp1"], at(t0, 3), false).is_empty(), "one read for one refresh");
        w.finish_details("sp1", &look("fix", "a1"), Ok(None), at(t0, 4));
        assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Empty, "no open request for the branch");
        // What a refresh read stays while the watcher is off: the setting clears what the looks found, not that.
        w.want_details("sp1", true);
        w.plan_details(&wants(&["sp1"]), at(t0, 5), false);
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 6));
        w.clear();
        assert_eq!(w.detail("sp1").unwrap().details.as_ref().map(|d| d.number), Some(565));
    }

    #[test]
    fn an_answer_for_a_branch_the_space_has_left_is_dropped_and_what_was_read_goes_with_the_branch() {
        let (mut w, t0) = watching(&["sp1"]);
        assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
        w.plan(&[("sp1".to_owned(), look("other", "c3"))], at(t0, 1));
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 2));
        let d = w.detail("sp1").unwrap();
        assert_eq!((d.details.is_none(), d.wanted), (true, true), "nothing of the old branch's request is kept, and the Overview is still wanted");
        // A space that is gone takes its details with it.
        w.plan(&[], at(t0, 3));
        assert!(w.detail("sp1").is_none());
    }

    #[test]
    fn the_watchers_own_failure_is_kept_for_the_page_and_cleared_by_an_answer() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = wants(&["sp1"]);
        let first = w.plan(&one, t0);
        answer(&mut w, "sp1", &first[0].1, Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())), t0, 0);
        assert_eq!(w.problem("sp1"), Some(&ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())));
        w.refresh();
        let again = w.plan(&one, at(t0, 5));
        answer(&mut w, "sp1", &again[0].1, Ok(None), t0, 6);
        assert_eq!(w.problem("sp1"), None);
    }

    #[test]
    fn a_refresh_with_the_overview_in_front_reads_even_with_watching_off_and_without_it_says_the_setting_is_off() {
        let (mut s, _home) = window("details-refresh");
        s.settings.watch_requests = false;
        s.changes.clear();
        assert!(s.refresh_requests().unwrap_err().contains("Watch requests"), "no view: as before");
        s.changes.insert("sp1".into(), crate::change::ChangeView::new(1));
        s.changes.get_mut("sp1").unwrap().mode = crate::change::Mode::Overview;
        s.ui.change.insert("sp1".into(), crate::change::ChangeUi { open: true, front: true, ..Default::default() });
        s.model.active = Some("sp1".into());
        assert_eq!(s.refresh_requests(), Ok(()), "the Overview is the one thing a refresh can do");
        let starts: Vec<(String, Option<u64>)> = s.details_starts(Instant::now()).into_iter().map(|(id, _, number)| (id, number)).collect();
        assert_eq!(starts, [("sp1".to_owned(), None)], "the watcher has no request, so the read finds the branch's");
    }

    #[test]
    fn the_command_that_refreshes_is_the_one_the_button_runs() {
        let (mut s, _home) = window("details-command");
        let answer = s.run_as("requests.refresh", serde_json::json!({}), false, &mut Tx::default());
        assert!(answer["error"].is_null(), "{answer}");
    }
}
