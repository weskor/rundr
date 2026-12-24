//! The engine: the definitions, each workspace's automations and what they remember, and the state machines that run them ([`crate::timer`], [`crate::run`], [`crate::deliver`],
//! [`crate::sources`]). It does no I/O but its own files ([`crate::store`]): the app gives it [`Input`]s with the time in them and carries out the [`Output`]s it returns (type into a terminal,
//! start an agent, show a notification, run a prepare job or a shell command on a worker, look at the terminals), and answers them with more inputs. A run waiting for an answer holds a
//! **ticket**; an answer whose ticket is gone (the automation was paused or deleted meanwhile) is dropped.

mod asks;
mod commands;
mod command;
mod holds;
mod info;
mod journal;
pub mod live;
mod manual;
mod route;
mod replay;
mod seed;
mod show;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::definition;
use crate::deliver;
use crate::held;
use crate::model::{Action, Definition, Delivered, Event, File, Mode, Ms, Override, Run, Runtime, Settings, Status, Target, Trigger, TurnEnd, WorkspaceState};
use crate::run::{self, Begin, Fail, Prepared};
use crate::sources::{agent, git};
use rundr_explain::forge::events::Seen;
use rundr_explain::forge::watch::Watched;
use crate::store::{Store, StoreError};
use crate::timer;
use crate::workspace::Workspace;

pub use command::{By, Command, Reply};
pub use commands::Created;
pub use live::{CoreFact, Live, LiveWorkspace};
pub use journal::RECOVERED;
pub use seed::{TELL_PROMPT, Tell};
pub use holds::{HeldAction, HeldPhase, HeldView, stamp};
pub use info::{Shown, info_of};
pub use show::Showing;

/// What the app tells the engine.
#[derive(Debug)]
pub enum Input {
    /// The workspaces that exist now (a new one, a changed branch, the one in front). Each gets the automations that apply to it.
    Workspaces { now: Ms, list: Vec<Workspace> },
    /// The events of one poll of a workspace's merge request, already translated ([`crate::sources::forge::translate`]).
    Forge { workspace: String, now: Ms, events: Vec<Event> },
    /// A look at the agents, each with the workspace it is in.
    Agents { now: Ms, looks: Vec<(String, agent::Seen)> },
    /// What git says of a workspace now; none when it cannot say.
    Git { workspace: String, now: Ms, facts: Option<git::Facts> },
    /// Time passes: timers fire, a message that cannot be delivered is given up on.
    Tick { now: Ms },
    /// A script asked a person (`ui.pick`, `ui.input`): `id` is the one the host made for it and answers to. The run waits.
    Asked { id: String, ticket: u64, now: Ms, prompt: crate::asking::Prompt },
    /// A worker prepared a run.
    Prepared { ticket: u64, now: Ms, result: Result<Prepared, Fail> },
    /// A shell command ended.
    Shelled { ticket: u64, now: Ms, exit: Option<i32>, output: String },
    /// The terminals of a workspace, as the host sees them (the answer to [`Output::NeedView`]).
    View { workspace: String, now: Ms, view: deliver::View },
    /// The answer to [`Output::Send`]: how `terminal.send` went, or the refusal (as the reason it is shown by).
    Sent { workspace: String, now: Ms, result: Result<Delivered, crate::gate::Why> },
    /// The answer to [`Output::Read`]: the terminal's visible screen as text, or why it could not be read.
    Screen { workspace: String, now: Ms, terminal: String, result: Result<String, String> },
    /// The answer to [`Output::Spawn`]: the new terminal's address, and what became of its first message.
    Started { workspace: String, now: Ms, result: Result<deliver::Spawned, String> },
    /// The person is at the keyboard in a workspace (typed in one of its terminals): what `awayFor` reads. Nothing about where a message goes depends on it.
    Present { workspace: String, now: Ms },
    /// What the person did with a message held for them (the Send, Edit and Discard of the pane's header, the row and the page).
    Held { workspace: String, terminal: String, now: Ms, action: HeldAction },
    /// The answer to [`Output::SendHeld`].
    HeldSent { workspace: String, terminal: String, now: Ms, result: Result<Delivered, crate::gate::Why> },
    /// The person queued a message for a terminal ([`crate::held::Origin`]): it goes by itself, in order, when the agent is idle.
    Queue { workspace: String, terminal: String, now: Ms, text: String, origin: crate::held::Origin, record: Option<String> },
    /// The answer to [`Output::ReadHeld`].
    HeldScreen { workspace: String, terminal: String, now: Ms, result: Result<String, String> },
    /// The answer to [`Output::WaitTurn`]: how the turn a message started ended (`Err`: the wait itself failed).
    TurnEnded { workspace: String, automation: String, terminal: String, now: Ms, result: Result<TurnEnd, String> },
    /// A full read of a workspace's request (every poll that read it, with or without events), and the account's own login (its own comments and reviews are not news). The engine keeps the
    /// latest, and each `forge` automation's cursor in it: what an automation that was not listening missed and is still true is delivered once when it listens again (see `replay`).
    Read { workspace: String, now: Ms, read: Box<Watched>, viewer: Option<String> },
    /// The branch of a workspace was looked at and has no open request. Each `forge` automation that listens and has no cursor yet starts one that says so: the request that appears next is news from its
    /// first read, not a baseline (see `replay`).
    Empty { workspace: String, now: Ms },
}

/// What the engine asks the app to do.
#[derive(Debug, PartialEq)]
pub enum Output {
    /// A question was answered, or gave up (`Err`: why): hand it to the worker whose script waits in it.
    Answered { prompt: String, result: Result<serde_json::Value, String> },
    /// Prepare a run on a worker ([`crate::work::prepare`]) and answer with [`Input::Prepared`].
    Prepare { ticket: u64, workspace: Workspace, begin: Box<Begin>, allowlist: Vec<String>, away_minutes: Option<u64>, now: Ms },
    /// `terminal.send` the one plain line `text` to `terminal`, never `force`, as `caller` (so a wait from the same caller follows this send's turn), and answer with [`Input::Sent`]: with
    /// `if: "idle"` for an agent at rest by `idle`, with no `if` for one at rest by `done` (the core has none for it: [`crate::report`]). The core waits for the person's draft first: the call may
    /// take a minute.
    Send { workspace: String, terminal: String, text: String, tickets: Vec<u64>, caller: String, at: crate::report::Rest },
    /// `terminal.send` a held message the person chose to send, with no `if` and never `force`, and answer with [`Input::HeldSent`].
    /// `at`: the queue's own delivery to an agent at rest by that word (`if: "idle"` for `Idle`, none for `Done`); none: the person chose to send it. `records`: the send records of the messages, which get the
    /// core's answer (and a snapshot of the tree just before: [`crate::ledger::snapshot_before_send`]).
    SendHeld { workspace: String, terminal: String, text: String, at: Option<crate::report::Rest>, records: Vec<String> },
    /// Read the visible screen of `terminal` for the queue (`terminal.read`), and answer with [`Input::HeldScreen`].
    ReadHeld { workspace: String, terminal: String },
    /// A queued message was removed or expired before it was sent: its send record goes with it.
    DropRecord { workspace: String, record: String },
    /// Read the visible screen of `terminal` (`terminal.read`, which touches nothing), and answer with [`Input::Screen`].
    Read { workspace: String, terminal: String },
    /// Start a fresh agent of `program` in a new tab of the workspace and answer with [`Input::Started`]. `task`: its first message (a template run sends it; the program alone does not), none: start it
    /// bare. The tab is named after the automation (`name`) and the terminal is labelled `rundr.automation=<id>`, so the host can count the tabs an automation started that are still open; `tell_parent`:
    /// the workspace's agent is told when it finishes.
    Spawn { workspace: String, ticket: u64, automation: String, name: String, program: String, task: Option<String>, tell_parent: bool },
    /// Wait for the turn a message started to end (`terminal.wait` as `caller`) and answer with [`Input::TurnEnded`].
    WaitTurn { workspace: String, automation: String, terminal: String, caller: String },
    /// Show a notification (a toast and a history entry; no agent).
    Notify { workspace: String, automation: String, title: String, text: String, bad: bool },
    /// Run a shell command in the workspace's folder and answer with [`Input::Shelled`].
    RunShell { ticket: u64, workspace: Workspace, command: String },
    /// Look at the terminals of this workspace and answer with [`Input::View`].
    NeedView { workspace: String },
    /// Call [`Input::Tick`] at this time.
    Wake(Ms),
    /// Something the lists show changed.
    Changed,
    /// An automation typed a message, started an agent or paused: what the mark on the workspace, the toast and the notification say.
    Acted { workspace: String, automation: String, name: String, act: Act },
}

/// What an automation did that the person should see.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A message was sent to `terminal` (the core pasted it and pressed Enter: the agent acts on it).
    Sent { terminal: String, text: String },
    /// A message is held for the person for `terminal` (Hold for me): nothing was sent; Send, Edit or Discard.
    Held { terminal: String, text: String },
    /// A fresh agent of `program` was started in a new tab, in terminal `terminal` (`enter`: with the prompt as its first message).
    Started { program: String, enter: bool, terminal: Option<String> },
    /// The automation paused itself, with this reason.
    Paused { reason: String },
}

/// How a message left for its destination, kept until delivery accepts it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Handed {
    Sent { terminal: String, text: String },
    Held { terminal: String, text: String },
    Started { program: String, enter: bool, terminal: Option<String> },
}

pub(crate) struct Instance {
    timer: timer::State,
    runs: BTreeMap<u64, run::State>,
    queue: VecDeque<Event>,
    /// What the list shows as the last output while a run waits (volatile).
    note: Option<String>,
    /// A `forge` automation: whether its cursor is current (it has seen every read since it started listening). False after a pause and at start: the next read replays from the cursor.
    listening: bool,
    /// The cursor as of the latest read, and the one saved ([`crate::model::Runtime::watch`]): saved only when nothing of the automation waits or is in flight.
    mem: Option<Seen>,
    /// A one-shot automation that waits for the turn its message started to end before it is done: it takes no new event meanwhile.
    finishing: bool,
    /// Why its message waits, as the engine that runs it said so ([`Live`]): what a read-only copy shows where it has no run of its own.
    remote_waiting: Option<crate::gate::Why>,
}

impl Instance {
    fn new() -> Instance {
        Instance { timer: timer::State::Idle, runs: BTreeMap::new(), queue: VecDeque::new(), note: None, listening: false, mem: None, finishing: false, remote_waiting: None }
    }
}

pub(crate) struct Slot {
    ws: Workspace,
    state: WorkspaceState,
    /// This workspace's state file cannot be read: nothing of it runs.
    blocked: Option<String>,
    deliver: deliver::State,
    /// Messages held for the person (Hold for me), one machine per terminal ([`crate::held`]).
    holds: BTreeMap<String, held::State>,
    /// When the person last typed in any terminal of the workspace: what `awayFor(minutes)` reads.
    present: Option<Ms>,
    git: git::State,
    instances: BTreeMap<String, Instance>,
    wake: Option<Ms>,
    /// The latest full read of the workspace's request, and the account's login (what a resumed automation replays from).
    read: Option<(Watched, Option<String>)>,
    /// The journal this state file came with has not been settled yet (it waits for the definitions to be readable): see [`Engine::recover`].
    recovery_pending: bool,
    /// What a hold is doing, as the engine that runs it said so ([`Live`]): a read-only copy has no machine to ask.
    phases: BTreeMap<String, HeldPhase>,
}

impl Slot {
    /// Something waits for the host's look at the terminals: a message for an agent ([`deliver::State::busy`]) or a message the person queued for an agent to be idle.
    fn waits(&self) -> bool {
        self.deliver.busy() || self.holds.values().any(|h| h.next_queued().is_some())
    }
}

pub(crate) struct Ticket {
    workspace: String,
    automation: String,
}

pub struct Engine {
    store: Store,
    file: File,
    /// The definitions file cannot be read: the list shows this and nothing runs.
    error: Option<String>,
    slots: BTreeMap<String, Slot>,
    agents: BTreeMap<String, agent::State>,
    tickets: BTreeMap<u64, Ticket>,
    next_ticket: u64,
    default_tz: Option<String>,
    /// The last time the engine was given, for what a command needs a clock for.
    clock: Ms,
    /// The definitions file as this engine last read or wrote it.
    sig: Option<(std::time::SystemTime, u64)>,
    /// The definitions whose content is not what rundr last saved (see [`Engine::is_flagged`]).
    flagged: BTreeSet<String>,
    /// What each ticket's message became when it was handed to a terminal or an agent was started for it, until delivery says it was accepted.
    handed: BTreeMap<u64, Handed>,
    /// The terminal the message being committed was sent or held for (read once by the history entry that follows).
    handed_to: Option<String>,
    next_hold: u64,
    /// A read-only copy of what another engine runs ([`Engine::open_reader`]): nothing it does writes a file, and only the workspaces and what [`Engine::reload`] reads reach it.
    reader: bool,
    /// Settles what a stopped engine left in a workspace's journal when it loads the workspace ([`Engine::recover`]): only the engine does; an editor ([`Engine::open_editor`]) leaves the journal as it found it.
    recovers: bool,
    /// A read-only copy's histories, read when it was made ([`Engine::open_replica`]): what its [`Engine::history`] answers, so that reading them never touches the disk.
    histories: BTreeMap<String, (crate::store::FileSig, Vec<Run>)>,
    /// The request ids of the commands this engine has done ([`crate::once`]): read from the engine's folder the first time a command carries one.
    once: Option<crate::once::Table>,
    /// The questions scripts ask while their runs wait ([`Engine::asking`]).
    asks: BTreeMap<String, asks::Pending>,
    /// What the running engine says waits for a person, in a read-only copy.
    remote_asks: Vec<crate::asking::Waiting>,
    /// What every terminal shows in the Agent panel (docs/agent-panel.md): in memory only, so an engine that starts again shows nothing old.
    show: rundr_show::Panels,
}

/// The last thing an automation did in a workspace ([`Engine::latest_run`]).
pub struct Latest {
    pub at: Ms,
    pub name: String,
    pub failed: bool,
    /// The terminal its message went in, unless the turn that started is known to have ended.
    pub sent_to: Option<String>,
}

/// What an automation is in a workspace, resolved: the definition with that workspace's override applied.
pub(crate) struct Effective {
    pub action: Action,
    pub to: Option<Target>,
    pub mode: Mode,
    pub off: bool,
}

impl Engine {
    /// Opens the store. A definitions file that cannot be read is an error kept in [`Engine::error`]: nothing runs, and nothing is rewritten.
    pub fn open(store: Store, now: Ms, default_tz: Option<String>) -> Engine {
        let (file, error) = match store.load() {
            Ok(f) => (f, None),
            Err(e) => (File::default(), Some(e.0)),
        };
        let sig = store.signature();
        let mut engine = Engine { store, file, error, slots: BTreeMap::new(), agents: BTreeMap::new(), tickets: BTreeMap::new(), next_ticket: 1, default_tz, clock: now, sig, flagged: BTreeSet::new(), handed: BTreeMap::new(), handed_to: None, next_hold: 1 << 40, reader: false, recovers: true, histories: BTreeMap::new(), once: None, asks: BTreeMap::new(), remote_asks: Vec::new(), show: rundr_show::Panels::starting_after(now.max(0) as u64) };
        engine.find_flagged();
        engine
    }

    /// A writer that is not the engine, for a change made over the store while no engine runs ([`crate::edit::edit_store`]): it does what the command says and writes it, and settles nothing the engine
    /// left in a journal (that is the next engine's, when it loads the workspace).
    pub fn open_editor(store: Store, now: Ms, default_tz: Option<String>) -> Engine {
        let mut engine = Engine::open(store, now, default_tz);
        engine.recovers = false;
        engine
    }

    /// A read-only copy over the store, for a window while another process runs the engine: it loads what the files say, takes the workspaces it is given and [`Engine::reload`]s when the files change. Nothing
    /// it does writes a file (so it never overwrites what the running engine saved), no timer is armed and no input but the workspaces is taken.
    pub fn open_reader(store: Store, now: Ms, default_tz: Option<String>) -> Engine {
        let mut engine = Engine::open(store, now, default_tz);
        engine.reader = true;
        engine
    }

    /// A read-only copy over the store, made in one go where reading the files is allowed (a worker): the definitions, the workspaces given, each one's state and history, and what the running engine
    /// says it knows. What a window shows is read from it and nothing it answers reads a file.
    pub fn open_replica(store: Store, now: Ms, default_tz: Option<String>, list: Vec<Workspace>, live: &Live) -> Engine {
        let mut engine = Engine::open_reader(store, now, default_tz);
        engine.with_workspaces(list, now);
        engine.apply_live(live);
        for key in engine.slots.keys().cloned().collect::<Vec<_>>() {
            let path = engine.store.history_path(&key);
            let sig = std::fs::metadata(&path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
            let runs = engine.store.load_history(&key, "").map(|h| h.runs).unwrap_or_default();
            engine.histories.insert(key, (sig, runs));
        }
        engine
    }

    pub fn is_reader(&self) -> bool {
        self.reader
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Why nothing runs, when the definitions file is unreadable.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn settings(&self) -> &Settings {
        &self.file.settings
    }

    pub fn definitions(&self) -> &[Definition] {
        &self.file.automations
    }

    pub fn overrides(&self) -> &[Override] {
        &self.file.overrides
    }

    fn save_file(&mut self) -> Result<(), StoreError> {
        if self.reader {
            return Err(StoreError("this is a read-only copy of the automations: the engine makes the change".to_owned()));
        }
        if self.error.is_some() {
            return Err(StoreError(format!("{} (nothing is written until it is fixed)", self.error.clone().unwrap_or_default())));
        }
        self.seal_all();
        self.store.save(&self.file)?;
        self.sig = self.store.signature();
        Ok(())
    }

    /// Writes what rundr saves of each definition (and of each workspace's override of it): the seals. A definition that was found changed outside rundr keeps the seal it had, so it stays
    /// paused until the person resumes it; the seals of what is gone are dropped.
    fn seal_all(&mut self) {
        let ids: BTreeSet<String> = self.file.automations.iter().map(|d| d.id.clone()).collect();
        let mut seals: BTreeMap<String, String> = BTreeMap::new();
        for def in &self.file.automations {
            if !self.flagged.contains(&def.id) {
                seals.insert(def.id.clone(), definition::seal(def));
            } else if let Some(old) = self.file.seals.get(&def.id) {
                seals.insert(def.id.clone(), old.clone());
            }
        }
        for ov in &self.file.overrides {
            if !ids.contains(&ov.automation) {
                continue;
            }
            let key = definition::override_key(ov);
            if !self.flagged.contains(&ov.automation) {
                seals.insert(key, definition::override_seal(ov));
            } else if let Some(old) = self.file.seals.get(&key) {
                seals.insert(key, old.clone());
            }
        }
        self.file.seals = seals;
    }

    /// The definitions whose content is not what rundr last saved (a hand edit, or one put in the file by something else): they are paused with [`definition::OUTSIDE`].
    fn find_flagged(&mut self) {
        self.flagged = definition::flagged_in(&self.file);
    }

    /// Whether the definition was changed outside rundr and waits for the person.
    pub fn is_flagged(&self, id: &str) -> bool {
        self.flagged.contains(id)
    }

    /// Reads the definitions file again when something else (the command line, an agent's `rundr automation create`, a person with an editor) changed it since this engine wrote or read it. The
    /// commands that change the file call this first, so an outside change is never overwritten.
    pub(crate) fn reload_if_changed(&mut self) -> bool {
        let now = self.store.signature();
        if now == self.sig {
            return false;
        }
        self.sig = now;
        match self.store.load() {
            Ok(f) => {
                self.file = f;
                self.error = None;
                self.find_flagged();
            }
            Err(e) => self.error = Some(e.0),
        }
        true
    }

    /// Looks whether the definitions file changed on disk and, if so, takes the change in. Cheap (one `stat`): the app calls it on its ticks.
    pub fn refresh(&mut self, now: Ms) -> Vec<Output> {
        let mut out = Vec::new();
        if self.reload_if_changed() {
            self.resync(now, &mut out);
        }
        out
    }

    fn ticket(&mut self, workspace: &str, automation: &str) -> u64 {
        let id = self.next_ticket;
        self.next_ticket += 1;
        self.tickets.insert(id, Ticket { workspace: workspace.to_owned(), automation: automation.to_owned() });
        id
    }

    pub(crate) fn definition(&self, id: &str) -> Option<&Definition> {
        self.file.automations.iter().find(|d| d.id == id)
    }

    pub(crate) fn effective(&self, def: &Definition, workspace: &str) -> Effective {
        let ov = self.file.overrides.iter().find(|o| o.automation == def.id && o.workspace == workspace);
        let replaced = ov.and_then(|o| o.action.clone()).filter(|a| a.kind() == def.action.kind() && !matches!(a, Action::Shell { .. }));
        let action = replaced.unwrap_or_else(|| def.action.clone());
        let to = ov.and_then(|o| o.to.clone()).or_else(|| action.to().cloned());
        Effective { to, mode: ov.and_then(|o| o.mode).unwrap_or(def.mode), off: ov.is_some_and(|o| o.disabled), action }
    }

    /// Whether `def` applies to this workspace: global, or its own folder.
    pub(crate) fn applies(def: &Definition, ws: &Workspace) -> bool {
        match def.scope {
            crate::model::Scope::All => true,
            crate::model::Scope::Workspace => def.directory.as_deref().is_some_and(|d| d.trim_end_matches('/') == ws.directory.trim_end_matches('/')),
        }
    }

    /// Why an automation cannot work in this workspace, if it cannot.
    pub(crate) fn unavailable(def: &Definition, ws: &Workspace) -> Option<String> {
        match &def.trigger {
            Trigger::Event { server, .. } if server == "forge" || server == "git" => ws.unavailable(if server == "forge" { "merge requests" } else { "git history" }),
            _ => match &def.action {
                Action::Code { code, .. } if ws.machine.is_some() && crate::script::scan(code).is_ok_and(|t| t.iter().any(|(ns, _)| ns == "forge" || ns == "git")) => ws.unavailable("merge requests and git history"),
                Action::Shell { .. } if ws.machine.is_some() => ws.unavailable("the folder a command runs in"),
                _ => None,
            },
        }
    }

    /// Whether an automation runs now: the master switch is on, it is not paused (by anyone) or changed outside rundr, not off for the workspace, available, and the stores are readable.
    pub(crate) fn active(&self, def: &Definition, slot: &Slot) -> bool {
        let Some(rt) = slot.state.automations.get(&def.id) else { return false };
        self.error.is_none()
            && self.file.settings.run
            && !self.flagged.contains(&def.id)
            && slot.blocked.is_none()
            && def.status == Status::Active
            && rt.status == Status::Active
            && !self.effective(def, &slot.ws.key).off
            && Self::unavailable(def, &slot.ws).is_none()
    }

    pub(crate) fn save_state(&mut self, workspace: &str) -> Option<String> {
        if self.reader {
            return None;
        }
        let slot = self.slots.get(workspace)?;
        self.store.save_state(&slot.state).err().map(|e| e.0)
    }

    pub(crate) fn push_history(&mut self, workspace: &str, run: Run) {
        if self.reader {
            return;
        }
        let Some(slot) = self.slots.get(workspace) else { return };
        let name = slot.ws.name.clone();
        if let Err(e) = self.store.append_history(workspace, &name, run, self.file.settings.history.max(1)) {
            eprintln!("rundr: automations history not written: {e}");
        }
    }

    /// What the history file of `workspace` is now (its time and length, one `stat`): the same signature means the same runs, so a page that shows them reads the file only when it changed.
    pub fn history_signature(&self, workspace: &str) -> Option<(std::time::SystemTime, u64)> {
        if self.reader {
            return self.histories.get(workspace).and_then(|h| h.0);
        }
        let meta = std::fs::metadata(self.store.history_path(workspace)).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    /// The runs a workspace's history keeps, oldest first; empty when it cannot be read.
    pub fn history(&self, workspace: &str) -> Vec<Run> {
        if self.reader {
            return self.histories.get(workspace).map(|h| h.1.clone()).unwrap_or_default();
        }
        self.store.load_history(workspace, "").map(|h| h.runs).unwrap_or_default()
    }

    /// The last run of `workspace` after `after` that did something or failed (a skipped or refused one did nothing), as [`Latest`]. In a window's copy this reads no file and copies no run: the sidebar
    /// asks it for every space at every frame.
    pub fn latest_run(&self, workspace: &str, after: Ms) -> Option<Latest> {
        use crate::model::Outcome;
        let find = |runs: &[Run]| runs.iter().rev().take_while(|r| r.at > after).find(|r| matches!(r.outcome, Outcome::Fired | Outcome::Late | Outcome::Failed)).map(|r| Latest { at: r.at, name: r.name.clone(), failed: r.outcome == Outcome::Failed, sent_to: r.to.clone().filter(|_| r.delivered.is_some() && r.turn_end.is_none()) });
        if self.reader { self.histories.get(workspace).and_then(|h| find(&h.1)) } else { find(&self.history(workspace)) }
    }

    /// What the app should wake the engine at: the next timer slot, retry, give-up or delivery wake. `None`: nothing waits (an idle app draws no frames for the engine).
    pub fn next_wake(&self) -> Option<Ms> {
        let mut at: Option<Ms> = None;
        let mut take = |t: Ms| at = Some(at.map_or(t, |a| a.min(t)));
        for slot in self.slots.values() {
            if let Some(w) = slot.wake {
                take(w);
            }
            for inst in slot.instances.values() {
                if let Some(w) = inst.timer.wake() {
                    take(w);
                }
                for state in inst.runs.values() {
                    if let run::State::Delivering { since, .. } = state {
                        take(since + run::UNDELIVERABLE_AFTER);
                    }
                }
            }
            for hold in slot.holds.values() {
                if let Some(w) = hold.next_expiry() {
                    take(w);
                }
            }
        }
        if let Some(w) = self.next_ask_deadline() {
            take(w);
        }
        at
    }

    /// How many runs are in flight (begun and not finished).
    pub fn in_flight(&self) -> usize {
        self.tickets.len()
    }

    /// The workspaces in which an **active** automation of the event server `server` listens (`forge`, `git`): what the host needs to poll. A paused or changed-outside automation listens to nothing.
    pub fn listening(&self, server: &str) -> Vec<String> {
        let mut keys = Vec::new();
        for (key, slot) in &self.slots {
            let listens = self.file.automations.iter().any(|d| matches!(&d.trigger, Trigger::Event { server: s, .. } if s == server) && Self::applies(d, &slot.ws) && self.active(d, slot));
            if listens {
                keys.push(key.clone());
            }
        }
        keys
    }

    /// Whether any workspace has a message waiting for its moment (the app then answers [`Output::NeedView`] on its ticks).
    pub fn delivering(&self) -> bool {
        self.slots.values().any(|s| s.waits())
    }

    pub(crate) fn runtime_mut(&mut self, workspace: &str, id: &str) -> Option<&mut Runtime> {
        self.slots.get_mut(workspace)?.state.automations.get_mut(id)
    }
}
