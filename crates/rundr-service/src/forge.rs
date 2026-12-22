//! The engine's own watcher of merge requests: which workspaces are polled, when, with what back-off, and what a poll that landed or failed means. The window has a watcher too (the sidebar's request
//! line); this is the one `forge` automations listen to, so it works with no window. They share the pace ([`rundr_automations::poll`]: 90 s with an open request, 5 minutes without (90 s for 10 minutes
//! after the branch's head commit moved), a fingerprint first
//! and a full read when it moved or 30 minutes passed, 30 s doubling to 15 minutes for a rate limit, 8 hard failures in a row give a request up until a refresh) and the health machine
//! ([`rundr_automations::phase`]); what differs is that nothing here is shown (no sidebar words, no details), only read, and a workspace is polled **only while an active automation listens to it**.
//!
//! Read-only, as everything of `forge` is: `gh` and `glab` are asked questions, never told anything. A missing CLI or a missing login stops asking that forge (or host) until a refresh and is said once in the
//! log, the way the window says it in a toast.
//!
//! No I/O of its own but the poll function it is given, and a clock in `Ms`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use rundr_automations::model::Ms;
use rundr_automations::phase;
use rundr_automations::poll::{self, MOST_RUNNING, Stop};
use rundr_explain::forge::events::{Event, Seen};
use rundr_explain::forge::watch::{Fingerprint, Step, Watched};
use rundr_explain::forge::{self, ForgeError, Known, RequestInfo};
use rundr_explain::model::Forge;

fn ms(d: std::time::Duration) -> Ms {
    d.as_millis() as Ms
}

/// What a space's poll is for: its checkout and branch. A change of either is a new question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub top: String,
    pub branch: String,
}

/// What a poll starts from: where the request is, once it is known, and the fingerprint of the last full read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub known: Option<Known>,
    pub last: Option<Fingerprint>,
    /// Read in full whatever the fingerprint says (a refresh, or [`poll::FULL_EVERY`] has passed).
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

/// How a workspace is polled: the fingerprint first, the full read only when it moved ([`forge::watch::step`]); and, the first time a host's request is read, who is asking (so the person's own
/// comments and reviews are left out).
pub fn poll_forge(top: &Path, ask: &Ask) -> Result<Reply, ForgeError> {
    let step = forge::watch::step(top, ask.known.as_ref(), ask.last.as_ref(), ask.force, forge::TIMEOUT)?;
    let viewer = match (&step, &ask.viewer) {
        (Step::Read { known, .. }, None) => forge::watch::viewer(top, &known.origin, forge::TIMEOUT).ok().flatten(),
        _ => None,
    };
    Ok(Reply { step, viewer })
}

#[derive(Clone, Copy, Debug)]
struct Pause {
    attempt: u32,
    until: Ms,
}

#[derive(Debug, Default)]
struct Slot {
    asked: Option<Look>,
    wanted: Option<Look>,
    next: Option<Ms>,
    running: bool,
    open: bool,
    forge: Option<Forge>,
    host: Option<String>,
    known: Option<Known>,
    fingerprint: Option<Fingerprint>,
    read_at: Option<Ms>,
    seen: Option<Seen>,
    health: phase::State,
    force: bool,
    error: Option<ForgeError>,
    /// The commit the branch's head was last seen at (empty: not known), and when it was seen to move: while it is recent a branch without a request is looked at as often as one with a request
    /// ([`poll::quiet_wait`]).
    head: String,
    head_moved: Option<Ms>,
}

/// What a poll that landed gives the engine.
#[derive(Debug)]
pub struct Landed {
    /// The full read, when the poll made one (a read with or without events: what a resumed automation replays from).
    pub read: Option<Box<Watched>>,
    /// What changed since the last read: the events a `forge` automation listens to.
    pub events: Vec<Event>,
    pub viewer: Option<String>,
    pub info: Option<RequestInfo>,
}

/// What is worth a line in the log besides events: a forge that cannot be asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// A CLI is not installed or has no login: asked no more until a refresh.
    Cli { forge: Forge, host: Option<String>, missing: bool },
    /// A request was given up on after 8 hard failures.
    GivenUp { workspace: String },
}

#[derive(Debug, Default)]
pub struct Poller {
    slots: BTreeMap<String, Slot>,
    running: usize,
    stopped: Vec<Stop>,
    told: Vec<Stop>,
    pauses: HashMap<(Forge, String), Pause>,
    viewers: BTreeMap<String, String>,
}

impl Poller {
    /// How many polls are in flight.
    pub fn running(&self) -> usize {
        self.running
    }

    /// `refresh`: every workspace is polled now, in full, and a forge that was given up on, a host that was paused and a request that was given up on are asked again.
    pub fn refresh(&mut self) {
        self.stopped.clear();
        self.pauses.clear();
        for slot in self.slots.values_mut() {
            slot.next = None;
            phase::step(&mut slot.health, phase::Event::Refresh);
            slot.force = true;
        }
    }

    fn stopped_for(&self, forge: Forge, host: Option<&str>) -> bool {
        self.stopped.iter().any(|s| s.covers(forge, host))
    }

    fn paused(&self, slot: &Slot, now: Ms) -> bool {
        let Some(forge) = slot.forge else { return false };
        [slot.host.clone().unwrap_or_default(), String::new()].into_iter().any(|host| self.pauses.get(&(forge, host)).is_some_and(|p| p.until > now))
    }

    /// What a workspace's checkout is at now (`head`, empty where it is not known). A move of it (not its first sight) starts the window in which a branch without a request is looked at at the open pace
    /// ([`poll::quiet_wait`]), and brings forward a look that is waiting out the quiet interval; a look that waits out a failure is left to it.
    pub fn head(&mut self, id: &str, head: &str, now: Ms) {
        if head.is_empty() {
            return;
        }
        let slot = self.slots.entry(id.to_owned()).or_default();
        let moved = !slot.head.is_empty() && slot.head != head;
        slot.head = head.to_owned();
        if !moved {
            return;
        }
        slot.head_moved = Some(now);
        if !slot.open && !slot.running && slot.error.is_none() {
            slot.next = slot.next.map(|due| due.min(now + ms(poll::OPEN_EVERY)));
        }
    }

    /// The wait after a look that found no open request in `slot` at `now`.
    fn quiet_wait(slot: &Slot, now: Ms) -> Ms {
        ms(poll::quiet_wait(slot.head_moved.map(|at| std::time::Duration::from_millis(now.saturating_sub(at).max(0) as u64))))
    }

    /// The polls to start now. `wants`: every workspace some active automation listens to, with what its poll is for; a workspace not in it is forgotten. A workspace is polled when it is new, when its
    /// [`Look`] changed, and when its interval has run out; not while its previous poll runs, not while its forge or host is given up on or paused by a rate limit, not for a request given up on
    /// after 8 failures, and not past [`MOST_RUNNING`] polls.
    pub fn plan(&mut self, wants: &[(String, Look)], now: Ms) -> Vec<(String, Look, Ask)> {
        let keep = |id: &String| wants.iter().any(|(w, _)| w == id);
        self.slots.retain(|id, slot| {
            if keep(id) {
                return true;
            }
            slot.wanted = None;
            slot.running
        });
        let mut start = Vec::new();
        for (id, look) in wants {
            let mut slot = self.slots.remove(id).unwrap_or_default();
            // Another branch is another request: the old one goes at once.
            if slot.wanted.as_ref().is_some_and(|w| w.branch != look.branch) {
                slot.error = None;
                slot.known = None;
                slot.fingerprint = None;
                slot.seen = None;
                slot.read_at = None;
                slot.open = false;
                slot.head_moved = None;
                phase::step(&mut slot.health, phase::Event::Elsewhere);
            }
            slot.wanted = Some(look.clone());
            let blocked = slot.running || self.running >= MOST_RUNNING || slot.health.is_given_up() || slot.forge.is_some_and(|f| self.stopped_for(f, slot.host.as_deref())) || self.paused(&slot, now);
            if !blocked && (slot.asked.as_ref() != Some(look) || slot.next.is_none_or(|due| now >= due)) {
                slot.asked = Some(look.clone());
                slot.running = true;
                self.running += 1;
                let due = slot.known.is_some() && slot.read_at.is_none_or(|at| now.saturating_sub(at) >= ms(poll::FULL_EVERY));
                let force = std::mem::take(&mut slot.force) || due;
                let viewer = slot.host.as_ref().and_then(|h| self.viewers.get(h)).cloned();
                start.push((id.clone(), look.clone(), Ask { known: slot.known.clone(), last: slot.fingerprint.clone(), force, viewer }));
            }
            self.slots.insert(id.clone(), slot);
        }
        start
    }

    /// When the poller wants to be looked at next: the earliest `next` of a workspace that is not running.
    pub fn wake(&self) -> Option<Ms> {
        self.slots.values().filter(|s| !s.running && s.wanted.is_some()).filter_map(|s| s.next).min()
    }

    /// A poll ended. What it found, and what the log should say; an answer for a workspace that has since gone elsewhere is dropped.
    pub fn finish(&mut self, id: &str, look: &Look, result: Result<Reply, ForgeError>, now: Ms) -> (Option<Landed>, Vec<Said>) {
        let Some(mut slot) = self.slots.remove(id) else { return (None, Vec::new()) };
        if !slot.running {
            self.slots.insert(id.to_owned(), slot);
            return (None, Vec::new());
        }
        slot.running = false;
        self.running = self.running.saturating_sub(1);
        match &slot.wanted {
            None => return (None, Vec::new()),
            Some(w) if w.branch != look.branch => {
                slot.next = None;
                self.slots.insert(id.to_owned(), slot);
                return (None, Vec::new());
            }
            Some(_) => {}
        }
        let out = match result {
            Ok(reply) => (self.landed(&mut slot, reply, now), Vec::new()),
            Err(error) => (None, self.failed(id, &mut slot, error, now)),
        };
        self.slots.insert(id.to_owned(), slot);
        out
    }

    fn landed(&mut self, slot: &mut Slot, reply: Reply, now: Ms) -> Option<Landed> {
        slot.error = None;
        phase::step(&mut slot.health, phase::Event::Landed);
        if let (Some(forge), host) = (slot.forge, slot.host.clone().unwrap_or_default())
            && self.pauses.get(&(forge, host.clone())).is_some_and(|p| p.until <= now)
        {
            self.pauses.remove(&(forge, host));
        }
        match reply.step {
            Step::NoRequest => {
                slot.open = false;
                slot.known = None;
                slot.fingerprint = None;
                slot.read_at = None;
                slot.next = Some(now + Self::quiet_wait(slot, now));
                // The branch was looked at and has none: the request that appears next is news, not a baseline. (One that ended keeps its memory, to tell it reopened.)
                if !slot.seen.as_ref().is_some_and(Seen::ended) {
                    slot.seen = Some(Seen::empty());
                }
                None
            }
            Step::Unchanged => {
                slot.next = Some(now + ms(poll::OPEN_EVERY));
                None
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
                    // Merged or closed: watching it ends; the poll goes back to looking for an open request of the branch.
                    slot.open = false;
                    slot.known = None;
                    slot.fingerprint = None;
                    slot.next = Some(now + Self::quiet_wait(slot, now));
                } else {
                    slot.open = true;
                    slot.known = Some(known);
                    slot.fingerprint = fingerprint;
                    slot.next = Some(now + ms(poll::OPEN_EVERY));
                }
                Some(Landed { read: Some(read), events, viewer, info: Some(info) })
            }
        }
    }

    fn failed(&mut self, id: &str, slot: &mut Slot, error: ForgeError, now: Ms) -> Vec<Said> {
        let mut said = Vec::new();
        slot.forge = error.forge().or(slot.forge);
        if let Some(host) = error.host() {
            slot.host = Some(host.to_ascii_lowercase());
        }
        slot.error = Some(error.clone());
        if let (ForgeError::RateLimited(_), Some(forge)) = (&error, slot.forge) {
            let pause = self.pauses.entry((forge, slot.host.clone().unwrap_or_default())).or_insert(Pause { attempt: 0, until: now });
            pause.attempt += 1;
            pause.until = now + ms(poll::pause_for(pause.attempt));
            slot.next = Some(pause.until);
            return said;
        }
        let hard = !matches!(error, ForgeError::Offline(_) | ForgeError::Timeout(_) | ForgeError::RateLimited(_));
        for effect in phase::step(&mut slot.health, if hard { phase::Event::Hard } else { phase::Event::Soft }) {
            if let Some(wait) = phase::wait(effect, slot.open) {
                slot.next = Some(now + ms(wait));
            }
            if effect == phase::Effect::GiveUp {
                said.push(Said::GivenUp { workspace: id.to_owned() });
            }
        }
        if let Some(stop) = Stop::of(&error) {
            if !self.stopped.contains(&stop) {
                self.stopped.push(stop.clone());
            }
            if !self.told.contains(&stop) {
                self.told.push(stop.clone());
                said.push(Said::Cli { forge: stop.forge, host: stop.host, missing: matches!(error, ForgeError::MissingCli(_)) });
            }
        }
        said
    }

    /// Whether the last look at a workspace's branch found it has no open request: what the automations' cursors learn ([`rundr_automations::engine::Input::Empty`]).
    pub fn found_none(&self, id: &str) -> bool {
        self.slots.get(id).is_some_and(|s| s.seen.as_ref().is_some_and(Seen::is_empty))
    }

    /// Where the open request of a workspace is, when it has one.
    pub fn known_of(&self, id: &str) -> Option<Known> {
        self.slots.get(id).and_then(|s| s.known.clone())
    }

    /// Whether the last answer for a workspace found an open request.
    pub fn is_open(&self, id: &str) -> bool {
        self.slots.get(id).is_some_and(|s| s.open)
    }

    /// Whether a workspace's request is given up on after repeated failures.
    pub fn is_given_up(&self, id: &str) -> bool {
        self.slots.get(id).is_some_and(|s| s.health.is_given_up())
    }

    /// The account's login on the host of a workspace's request, as `(host, login)`.
    pub fn viewer_of(&self, id: &str) -> Option<(String, String)> {
        let host = self.slots.get(id)?.host.clone()?;
        self.viewers.get(&host).map(|l| (host, l.clone()))
    }

    /// Why a workspace's request is not being polled, in words, when it is not: given up on after repeated failures, or its forge's CLI is missing or not signed in. What a `forge` automation's
    /// "is it listening" reads ([`rundr_automations::listening`]); written to `live.json`.
    pub fn trouble_of(&self, id: &str) -> Option<String> {
        let slot = self.slots.get(id)?;
        if slot.health.is_given_up() {
            return Some("the request poll was given up on after repeated failures; Refresh asks again".to_owned());
        }
        let forge = slot.forge?;
        self.stopped_for(forge, slot.host.as_deref()).then(|| cli_words(forge, slot.host.as_deref(), matches!(slot.error, Some(ForgeError::MissingCli(_)))))
    }

    /// The error the last poll of a workspace ended with, for `rundr automation why`.
    pub fn error_of(&self, id: &str) -> Option<&ForgeError> {
        self.slots.get(id).and_then(|s| s.error.as_ref())
    }
}

/// The words for a forge that cannot be asked, as the window says them in a toast.
pub fn cli_words(forge: Forge, host: Option<&str>, missing: bool) -> String {
    match (forge, missing) {
        (Forge::Github, true) => "gh is not installed: requests are not watched".into(),
        (Forge::Gitlab, true) => "glab is not installed: requests are not watched".into(),
        (Forge::Github, false) => format!("run `gh auth login{}` to watch requests", host.filter(|h| *h != "github.com").map_or(String::new(), |h| format!(" --hostname {h}"))),
        (Forge::Gitlab, false) => match host {
            Some(host) => format!("glab is not signed in to {host}: run `glab auth login --hostname {host}` to watch its requests"),
            None => "run `glab auth login` to watch requests".into(),
        },
    }
}
