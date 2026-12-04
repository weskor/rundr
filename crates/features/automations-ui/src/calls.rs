//! A command to the automation engine that is in flight, as one explicit machine (one per command, by key): idle, pending, timed out (unknown), failed.
//!
//! The window never waits for the engine: a press asks the machine ([`Event::Send`]), which says to send the command off the UI thread ([`Effect::Run`]) and is **pending** at once, so the control that
//! asked is disabled and, after the loading delay, shows the one busy glyph (`rundr_ui::loading`). The answer comes back as an event ([`Event::Answered`]) and a deadline as another ([`Event::Tick`]):
//! a yes is idle again ([`Effect::Done`]: the caller carries on, a toast, a selection, a dialog), a no is **failed** (the engine did nothing), and no answer in [`TIMEOUT`] is **timed out**: the window does
//! not know whether the engine did it. The row says so with "Try again", which is safe: every press has a **request id** that "Try again" sends again ([`Calls::retry`]) and the engine does a command of
//! one id once (`rundr_automations::once`). The window also looks at the store ([`Event::Confirmed`]): the id found among the engine's done requests is the engine saying it did it, and the row stops
//! saying it did not. A late yes does the same.
//!
//! `step` is pure: time and the answer are in the events. [`Calls`] is the keyed set of machines the page keeps, and hands out the tickets that tell an answer's command from an older one's, and the
//! request ids.

use std::collections::BTreeMap;

/// How long the engine has to answer an ordinary command, in seconds: the socket's own read and write timeout (`rundr_automations::client::ASK_WITHIN`), then the failure is the row's.
pub const TIMEOUT: f64 = 2.0;

/// What the row says when the engine did not answer in time.
pub const TIMED_OUT: &str = "The automation engine did not answer in 2 seconds. It may have done it: Try again does it once";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// The command was sent (ticket `ticket`) at `since`: its control is disabled until it is answered or [`TIMEOUT`] passes.
    Pending { ticket: u64, since: f64 },
    /// Not answered in [`TIMEOUT`]: the engine may have done it, and the window does not know. The row says so with "Try again" (the same request id); an answer, or the store showing the id done, ends it.
    TimedOut { ticket: u64 },
    /// It was refused (the engine did nothing): `why`, with the ticket of the command (a late yes still clears it).
    Failed { ticket: u64, why: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The person (or the window) asks for the command at `now`, as command number `ticket`; from a failure it is "Try again".
    Send { now: f64, ticket: u64 },
    /// The worker's answer to command `ticket`.
    Answered { ticket: u64, result: Result<(), String> },
    /// The clock: a pending command that has waited [`TIMEOUT`] is timed out.
    Tick { now: f64 },
    /// The store shows the engine did command `ticket` (its request id is among the engine's done ones): confirmed, as a yes is.
    Confirmed { ticket: u64 },
    /// The person closes the failure.
    Dismiss,
    /// The page or the window was left: nothing is waited for or shown any more.
    Leave,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Send command `ticket` to the engine off the UI thread.
    Run { ticket: u64 },
    /// Ask for a turn at this time (seconds on the window's clock): the deadline.
    WakeAt(f64),
    /// The engine said yes: what follows the command is done.
    Done,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (state.clone(), event) {
        (State::Idle | State::TimedOut { .. } | State::Failed { .. }, Event::Send { now, ticket }) => (State::Pending { ticket, since: now }, vec![Effect::Run { ticket }, Effect::WakeAt(now + TIMEOUT)]),
        (State::Pending { ticket, .. } | State::TimedOut { ticket } | State::Failed { ticket, .. }, Event::Answered { ticket: answered, result: Ok(()) }) if answered == ticket => (State::Idle, vec![Effect::Done]),
        (State::Pending { ticket, .. } | State::TimedOut { ticket }, Event::Answered { ticket: answered, result: Err(why) }) if answered == ticket => (State::Failed { ticket, why }, Vec::new()),
        (State::Pending { ticket, since }, Event::Tick { now }) if now + 1e-9 >= since + TIMEOUT => (State::TimedOut { ticket }, Vec::new()),
        (State::Pending { ticket, .. } | State::TimedOut { ticket }, Event::Confirmed { ticket: seen }) if seen == ticket => (State::Idle, vec![Effect::Done]),
        (State::Failed { .. } | State::TimedOut { .. }, Event::Dismiss) => (State::Idle, Vec::new()),
        (_, Event::Leave) => (State::Idle, Vec::new()),
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}

impl State {
    /// Whether the command waits for an answer: the control that sent it is disabled.
    pub fn is_pending(&self) -> bool {
        matches!(self, State::Pending { .. })
    }

    /// What the row says of a command that did not come to a yes: the engine's refusal, or that it did not answer.
    pub fn failure(&self) -> Option<&str> {
        match self {
            State::Failed { why, .. } => Some(why),
            State::TimedOut { .. } => Some(TIMED_OUT),
            _ => None,
        }
    }

    /// The ticket of a command that was not answered in time and is not known to be done.
    pub fn unknown(&self) -> Option<u64> {
        match self {
            State::TimedOut { ticket } => Some(*ticket),
            _ => None,
        }
    }
}

/// The machines of the commands that are in flight or failed, by key (`pause:<id>`, `held:<terminal>`): a command that is idle has no entry. A failed one keeps its command: "Try again" sends it again.
pub struct Calls<C> {
    entries: BTreeMap<String, State>,
    commands: BTreeMap<String, C>,
    /// The request id of each command in flight or failed: made once for a press, and sent again by "Try again".
    requests: BTreeMap<String, String>,
    next: u64,
    /// What this window's request ids start with: ids of two windows (or two runs of one) never meet.
    session: String,
}

impl<C> Default for Calls<C> {
    fn default() -> Self {
        use std::hash::{BuildHasher, Hasher};
        let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
        Calls { entries: BTreeMap::new(), commands: BTreeMap::new(), requests: BTreeMap::new(), next: 0, session: format!("w{random:016x}").chars().take(9).collect() }
    }
}

impl<C: Clone> Calls<C> {
    /// `command` is asked for under `key` at `now`, as a new thing the person asked for. The ticket to send it under and its request id; none while the same command is still waiting (one at a time).
    pub fn send(&mut self, key: &str, now: f64, command: C) -> Option<(u64, String)> {
        self.next += 1;
        let request = format!("{}-{}", self.session, self.next);
        self.sent(key, now, command, request)
    }

    fn sent(&mut self, key: &str, now: f64, command: C, request: String) -> Option<(u64, String)> {
        self.next += 1;
        let ticket = self.next;
        let state = self.entries.entry(key.to_owned()).or_default();
        let sent = step(state, Event::Send { now, ticket }).into_iter().find_map(|e| match e {
            Effect::Run { ticket } => Some(ticket),
            _ => None,
        });
        if sent.is_some() {
            self.commands.insert(key.to_owned(), command);
            self.requests.insert(key.to_owned(), request.clone());
        }
        sent.map(|ticket| (ticket, request))
    }

    /// "Try again": the failed or unanswered command of `key` is sent again at `now`, as an attempt of its own (a new ticket) of the **same request**: its ticket, the command and the request id the
    /// engine knows it by.
    pub fn retry(&mut self, key: &str, now: f64) -> Option<(u64, C, String)> {
        let command = self.commands.get(key).filter(|_| self.failure(key).is_some())?.clone();
        let request = self.requests.get(key)?.clone();
        self.sent(key, now, command.clone(), request.clone()).map(|(ticket, request)| (ticket, command, request))
    }

    /// The commands that were not answered in time and are not known to be done: `(key, ticket, request id)`. What the window looks for in the store.
    pub fn unknown(&self) -> Vec<(String, u64, String)> {
        self.entries.iter().filter_map(|(k, s)| Some((k.clone(), s.unknown()?, self.requests.get(k)?.clone()))).collect()
    }

    /// The store shows the engine did command `ticket` of `key`. True when the machine was waiting for it: the caller carries on, as for a yes.
    pub fn confirmed(&mut self, key: &str, ticket: u64) -> bool {
        let Some(state) = self.entries.get_mut(key) else { return false };
        let done = step(state, Event::Confirmed { ticket }).contains(&Effect::Done);
        self.forget_idle(key);
        done
    }

    /// Command `ticket` of `key` was answered. True when the answer was a yes the machine was waiting for (or had failed on): the caller carries on.
    pub fn answered(&mut self, key: &str, ticket: u64, result: Result<(), String>) -> bool {
        let Some(state) = self.entries.get_mut(key) else { return false };
        let done = step(state, Event::Answered { ticket, result }).contains(&Effect::Done);
        self.forget_idle(key);
        done
    }

    /// The clock at `now`: the commands that waited [`TIMEOUT`] failed. Whether any did.
    pub fn tick(&mut self, now: f64) -> bool {
        let mut any = false;
        for state in self.entries.values_mut() {
            let was = state.is_pending();
            step(state, Event::Tick { now });
            any |= was && !state.is_pending();
        }
        any
    }

    /// When the first pending command times out, if any waits: what the window asks a turn at.
    pub fn deadline(&self) -> Option<f64> {
        self.entries.values().filter_map(|s| if let State::Pending { since, .. } = s { Some(since + TIMEOUT) } else { None }).min_by(f64::total_cmp)
    }

    /// The failure of `key` is closed.
    pub fn dismiss(&mut self, key: &str) {
        if let Some(state) = self.entries.get_mut(key) {
            step(state, Event::Dismiss);
        }
        self.forget_idle(key);
    }

    /// Nothing is waited for or shown any more (the page was left).
    pub fn leave(&mut self) {
        self.entries.clear();
        self.commands.clear();
        self.requests.clear();
    }

    pub fn is_pending(&self, key: &str) -> bool {
        self.entries.get(key).is_some_and(State::is_pending)
    }

    /// Whether any command whose key starts with `prefix` waits.
    pub fn pending_with(&self, prefix: &str) -> bool {
        self.entries.range(prefix.to_owned()..).take_while(|(k, _)| k.starts_with(prefix)).any(|(_, s)| s.is_pending())
    }

    /// The command of `key` while it waits for its answer: what the row can already show as done where the store is the truth and the engine only has to notice.
    pub fn waiting_for(&self, key: &str) -> Option<&C> {
        self.commands.get(key).filter(|_| self.is_pending(key))
    }

    pub fn failure(&self, key: &str) -> Option<&str> {
        self.entries.get(key).and_then(State::failure)
    }

    /// Every failed command: `(key, why)`.
    pub fn failures(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().filter_map(|(k, s)| s.failure().map(|why| (k.as_str(), why)))
    }

    fn forget_idle(&mut self, key: &str) {
        if self.entries.get(key) == Some(&State::Idle) {
            self.entries.remove(key);
            self.commands.remove(key);
            self.requests.remove(key);
        }
    }
}

/// The keys of the commands the page sends: one control, one key.
pub mod keys {
    pub fn save() -> String {
        "save".to_owned()
    }

    /// The editor's own save of a workspace's version of a global automation (a switch or a reset is [`override_of`]).
    pub fn save_override(id: &str, workspace: &str) -> String {
        format!("save-override:{id}:{workspace}")
    }

    /// The approval of a shell action's exact command, which follows its save.
    pub fn approve(id: &str) -> String {
        format!("approve:{id}")
    }

    pub fn pause(id: &str, workspace: Option<&str>) -> String {
        format!("pause:{id}:{}", workspace.unwrap_or(""))
    }

    pub fn resume(id: &str, workspace: Option<&str>) -> String {
        format!("resume:{id}:{}", workspace.unwrap_or(""))
    }

    pub fn delete(id: &str) -> String {
        format!("delete:{id}")
    }

    pub fn duplicate(id: &str) -> String {
        format!("duplicate:{id}")
    }

    pub fn run_now(id: &str) -> String {
        format!("run:{id}")
    }

    pub fn override_of(id: &str, workspace: &str) -> String {
        format!("override:{id}:{workspace}")
    }

    pub fn skip(id: &str, workspace: &str) -> String {
        format!("skip:{id}:{workspace}")
    }

    pub fn deliver(workspace: &str) -> String {
        format!("deliver:{workspace}")
    }

    pub fn forget(workspace: &str) -> String {
        format!("forget:{workspace}")
    }

    pub fn settings() -> String {
        "settings".to_owned()
    }

    pub fn defaults() -> String {
        "defaults".to_owned()
    }

    /// What the person does with the messages held for (or queued for) one terminal.
    pub fn held(terminal: &str) -> String {
        format!("held:{terminal}")
    }

    /// The "Edit" of a held message, which opens its dialog once the engine has marked the message as being edited.
    pub fn held_edit(terminal: &str) -> String {
        format!("held-edit:{terminal}")
    }

    /// The edit dialog's Send: the edited text goes in place of what was held.
    pub fn held_send(terminal: &str) -> String {
        format!("held-send:{terminal}")
    }

    /// The edit dialog was cancelled: the messages are put back as they were.
    pub fn held_cancel(terminal: &str) -> String {
        format!("held-cancel:{terminal}")
    }

    /// A message the person queues for an agent.
    pub fn queue(terminal: &str) -> String {
        format!("queue:{terminal}")
    }

    /// The old "Tell the agent" switches carried over once.
    pub fn migrate() -> String {
        "migrate".to_owned()
    }

    /// Whether the key is one the Automations page shows the failure of: the commands of the page itself. A held message's and a queue's are shown where the message is (the pane's strip, the queue's dialog).
    pub fn is_page(key: &str) -> bool {
        matches!(key.split(':').next(), Some("save" | "save-override" | "override" | "approve" | "pause" | "resume" | "delete" | "duplicate" | "run" | "skip" | "deliver" | "forget" | "settings" | "defaults" | "migrate"))
    }

    /// The id an automation's keys end in (`pause:<id>:`, `delete:<id>`), for the row that shows their failure.
    pub fn automation_of(key: &str) -> Option<&str> {
        let mut parts = key.split(':');
        match parts.next()? {
            "pause" | "resume" | "delete" | "duplicate" | "run" | "override" | "save-override" | "approve" | "skip" => parts.next(),
            _ => None,
        }
    }
}
