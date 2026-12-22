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

use rundr_explain::forge::events::{Event, Seen};
use rundr_explain::forge::watch::{Fingerprint, Step};
use rundr_explain::forge::{self, ForgeError, Known, RequestInfo};
use rundr_explain::model::Forge;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub mod details;
pub mod discussion;
pub mod fixture;
#[cfg(test)]
mod discussion_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod watch_tests;
pub use details::Detail;
use crate::request::Fetch;

pub use rundr_automations::poll::{FRESH_FOR, FULL_EVERY, MOST_RUNNING, OPEN_EVERY, QUIET_EVERY, backoff, pause_for, quiet_wait};
use rundr_automations::phase;
use rundr_automations::poll::Stop;
/// Nothing runs once the window has been inactive for more than this.
pub const AWAY_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How long the words of the latest event stand in for the request's state on the sidebar and in the Overview.
pub const EVENT_SHOWN: Duration = Duration::from_secs(10 * 60);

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

/// The rate-limit pause of one host: how many in a row, and until when.
#[derive(Clone, Copy, Debug)]
struct Pause {
    attempt: u32,
    until: Instant,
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
    /// When the head commit of the branch was last seen to move: while it is recent a space without a request is polled at the open pace ([`quiet_wait`]).
    head_moved: Option<Instant>,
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
    pub talks: HashMap<String, crate::discuss::Talk>,
    pub talk_seams: discussion::Seams,
    /// While an engine polls (the one poller): the number of the last event of each space's request that was taken from its file, so each is told once.
    adopted: HashMap<String, u64>,
    /// The spaces whose request the engine gave up on, and when the engine last answered for each (`Ms` of the engine's clock): what the views say of how fresh the facts are.
    engine_given_up: std::collections::HashSet<String>,
    checked: HashMap<String, rundr_automations::model::Ms>,
    /// When the window last told the engine which spaces it shows (`Ms`).
    pub said_at: Option<rundr_automations::model::Ms>,
    /// The `at` of the engine's file this watcher last took.
    pub taken: Option<rundr_automations::model::Ms>,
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
            adopted: HashMap::new(),
            engine_given_up: Default::default(),
            checked: HashMap::new(),
            said_at: None,
            taken: None,
        }
    }
}

impl Watcher {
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
                slot.head_moved = None;
                phase::step(&mut slot.health, phase::Event::Elsewhere);
                if let Some(d) = self.details.get_mut(id) {
                    d.forget();
                }
            } else if slot.wanted.as_ref().is_some_and(|w| !w.head.is_empty() && !look.head.is_empty() && w.head != look.head) {
                slot.head_moved = Some(now);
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
                slot.next = Some(now + quiet_wait(slot.head_moved.map(|at| now.saturating_duration_since(at))));
                // A request that ended keeps its words on the sidebar until they have been shown long enough; the memory of it stays, so that
                // reopening it is told apart from a new request. Otherwise the branch was looked at and has none: the request that appears next is
                // news, not a baseline.
                if !slot.seen.as_ref().is_some_and(Seen::ended) {
                    slot.seen = Some(Seen::empty());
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
                    slot.next = Some(now + quiet_wait(slot.head_moved.map(|at| now.saturating_duration_since(at))));
                } else {
                    slot.open = true;
                    slot.known = Some(known);
                    slot.fingerprint = fingerprint;
                    slot.next = Some(now + OPEN_EVERY);
                }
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

    /// Whether `space`'s request is given up on after 8 failures in a row (by this watcher, or by the engine that polls for it).
    pub fn is_given_up(&self, space: &str) -> bool {
        self.slots.get(space).is_some_and(|s| s.health.is_given_up()) || self.engine_given_up.contains(space)
    }

    /// What the engine found for `space` is what a poll of this watcher's own would have found: the request, where it is, the account's login, the events told since the last look (each once; none
    /// of the engine's earlier ones the first time), and how fresh it is. The engine is the one poller while it runs ([`rundr_automations::requests`]).
    pub fn adopt(&mut self, space: &str, fact: &rundr_automations::requests::Fact, now: Instant) -> Vec<Notice> {
        let seen = self.adopted.insert(space.to_owned(), fact.seq).unwrap_or(fact.seq);
        if let Some((host, login)) = &fact.viewer {
            self.viewers.insert(host.clone(), login.clone());
        }
        self.slots.entry(space.to_owned()).or_default().known = fact.known.clone();
        if fact.given_up {
            self.engine_given_up.insert(space.to_owned());
        } else {
            self.engine_given_up.remove(space);
        }
        match fact.polled_at {
            Some(at) => self.checked.insert(space.to_owned(), at),
            None => self.checked.remove(space),
        };
        match &fact.info {
            Some(info) => {
                self.found.insert(space.to_owned(), info.clone());
            }
            // No request: it goes unless its last words are still being shown (a request that ended stays for a while).
            None if !self.latest.get(space).is_some_and(|l| l.ended) => {
                self.found.remove(space);
                self.latest.remove(space);
            }
            None => {}
        }
        let mut notices = Vec::new();
        let Some(info) = &fact.info else { return notices };
        for told in fact.events.iter().filter(|t| t.seq > seen) {
            let event = told.event.clone();
            self.latest.insert(space.to_owned(), Latest { words: event.words(), bad: event.is_bad(), good: is_good(&event), at: now, ended: matches!(event, Event::Ended { .. }) });
            notices.push(Notice::Event { space: space.to_owned(), info: info.clone(), event });
        }
        notices
    }

    /// When the engine last answered for `space` (the engine's clock), while it is the poller.
    pub fn checked_at(&self, space: &str) -> Option<rundr_automations::model::Ms> {
        self.checked.get(space).copied()
    }

    /// Where `space`'s open request is (its project and number), when the watcher has found it.
    pub fn known_of(&self, space: &str) -> Option<&Known> {
        self.slots.get(space).and_then(|s| s.known.as_ref())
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


