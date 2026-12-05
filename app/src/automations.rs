//! Automations in the window: a **client** of the automation engine, which is a process of its own (`rundr automation serve`, a terminal in herdr-core: `rundr-service`).
//!
//! The engine owns the timers, the forge poller, the `git` and `agent` sources, the cursors, the runs and the history, and it does the sending, whether or not this window is open. The window reads the
//! store the engine writes (and watches it: two `stat`s of a turn), shows it, and sends it the person's commands over one channel (`rundr_automations::client::Client`: the engine's socket, else the store
//! itself where no engine runs and the command needs none). What the window tells the engine is only what it alone knows: that the person is at the keyboard in a workspace (`Present`) and the old
//! "Tell the agent" switches to carry over (`MigrateTell`).
//!
//! The window **ensures** an engine at launch (starts one in herdr-core if none runs, hands over from an older build) and the Automations page says first whether one runs. It never starts a core for it.
//!
//! The window may open the store of a scene or a test (`automations_adopt`); the real window opens `$RUNDR_HOME/automations`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rundr_automations::client::{Client, Done, Looked, News};
use rundr_automations::engine::{Command, Reply, Tell, live::EngineState};
use rundr_automations::model::{Ms, Outcome, Status};
use rundr_automations::store::Store;
use rundr_automations::workspace::Workspace;
use rundr_feature_automations_ui::{calls, start};
use rundr_service::ensure::Ensured;

use rune::Tx;

use crate::state::Rundr;

mod held;
mod queue;
mod keep;
mod reach;
pub mod cli;
pub(crate) use held::HeldEdit;
pub(crate) use queue::{QueueAct, QueueDialog};
pub(crate) use reach::{core_send, silent_record};
#[cfg(test)]
mod reach_tests;

/// What the window keeps for delivering a person's own sends and the held messages' "Edit" dialog: the open dialog ([`HeldEdit`]), and what a scene or a test with no core was last sent for each
/// space (the stand-in for the core's `terminal.send`).
#[derive(Default)]
pub struct Delivery {
    pub held_edit: Option<HeldEdit>,
    /// The open dialog of the person's queue for one agent ([`QueueDialog`]).
    pub queue: Option<QueueDialog>,
    pub sent: crate::requests::tell::Teller,
    /// The "Edit" of a held message that waits for the engine to say yes before its dialog opens: whose, and the one queued message, if it is one.
    pub opening_edit: Option<(String, String, Option<rundr_automations::held::Item>)>,
    /// Messages on their way into the queue that wait for the engine's answer, by the key of the command ([`Rundr::queue_to_agent`]).
    pub queuing: HashMap<String, crate::requests::records::Queued>,
}

/// How often the engine is told the person is at the keyboard in a workspace: it only needs to know they were there lately.
const PRESENT_EVERY: Duration = Duration::from_secs(20);
/// How long the worker that tells the engine waits to reach its socket.
const PRESENT_REACH: Duration = Duration::from_secs(2);

/// What the window keeps of the engine.
pub struct Automations {
    pub client: Client,
    /// The workspaces as last given to the client.
    given: Vec<Workspace>,
    /// The workspace key of each space, and the space of each key.
    pub(crate) key_of: HashMap<String, String>,
    /// The workspace of each closed space that is still held (undoable), what its end forgets.
    forgetting: HashMap<String, String>,
    space_of: HashMap<String, String>,
    /// When the in-process engine of a scene asked to be ticked (`scenes::automations_pump`).
    pub(crate) wake: Option<Ms>,
    /// When each workspace was last reported present to the engine.
    present: HashMap<String, Instant>,
    /// The window asked for an engine at launch (once the core was there).
    launched: bool,
    /// An engine was seen running: if it goes while the window is open, the person is told once.
    was_running: bool,
    /// The first-quit notice owed by an earlier close was looked at (once an engine ran).
    noticed: bool,
    /// The Board page's state: it lives with the engine's client, whose files it shows.
    pub(crate) board: rundr_feature_board::Page,
}

impl Automations {
    fn new(client: Client) -> Automations {
        Automations { client, given: Vec::new(), key_of: HashMap::new(), forgetting: HashMap::new(), space_of: HashMap::new(), present: HashMap::new(), wake: None, launched: false, was_running: false, noticed: false, board: Default::default() }
    }

    /// The workspace key of a space, as the client was last given it.
    pub fn workspace_key(&self, space: &str) -> Option<String> {
        self.key_of.get(space).cloned()
    }

    /// Whether any automation is active in any workspace.
    pub fn any_active(&self) -> bool {
        self.client.workspaces().iter().any(|w| self.client.list(&w.key).iter().any(|i| i.status == Status::Active))
    }
}

impl Rundr {
    /// A space is being closed: its workspace is noted, to be forgotten when the close ends (Undo brings the space back with its automations), not before.
    pub(crate) fn auto_forget_when_ended(&mut self, space: &str) {
        let key = rundr_feature_automations_ui::autos_space_key(self, space);
        let Some(a) = self.automations.as_mut() else { return };
        a.forgetting.remove(space);
        a.forgetting.extend(key.map(|k| (space.to_owned(), k)));
    }

    /// The close of a space ended: its workspace's overrides, own automations, state and history are deleted, unless a space has its folder again.
    pub(crate) fn auto_forget_ended(&mut self, space: &str) {
        let Some(key) = self.automations.as_mut().and_then(|a| a.forgetting.remove(space)) else { return };
        if !self.automations.as_ref().is_some_and(|a| a.key_of.iter().any(|(sp, k)| sp != space && *k == key)) {
            rundr_feature_automations_ui::autos_forget(self, &key);
        }
    }

    /// Opens the store for reading (the window calls this once the app is up: the one bounded read of the engine's files at the start; every later look is a worker's). The shipped defaults (once,
    /// paused) are seeded by a worker where no engine runs to seed them, and a definitions file that does not read is said in a toast and left alone.
    pub fn automations_open(&mut self) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let mut client = Client::open(Store::at_home(&rundr_settings::home_dir()), now, Some(rundr_automations::time::system_zone()), cli::this_build());
        let seeded = if crate::scenes::requested() { client.seed_defaults(now) } else { Ok(()) };
        if let Err(why) = seeded {
            self.toast("Automations", format!("The shipped automations could not be saved: {why}"), true, None);
        }
        if let Some(error) = client.error().map(str::to_owned) {
            self.toast("Automations", error, true, None);
        }
        let call = client.call();
        self.automations = Some(Automations::new(client));
        self.autos.last_here = self.ui.autos_seen;
        if !crate::scenes::requested() {
            self.host.spawn("rundr-automations-seed", move |host| {
                let seeded = call.seed_defaults(now);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.automations_seeded(seeded));
            });
        }
    }

    /// A worker seeded the shipped automations where no engine runs: the files are looked at again, and a refusal is said.
    fn automations_seeded(&mut self, seeded: Result<(), String>) {
        if let Some(a) = self.automations.as_mut() {
            a.client.stale();
        }
        if let Err(why) = seeded {
            self.toast("Automations", format!("The shipped automations could not be saved: {why}"), true, None);
        }
    }

    /// Puts `client` in place of the one opened over the config folder: what a scene or a test seeds over a store of its own.
    pub(crate) fn automations_adopt(&mut self, client: Client) {
        self.automations = Some(Automations::new(client));
    }

    /// The workspace of a space: its checkout's top folder on its machine.
    pub(crate) fn auto_workspace(&self, sp: &rundr_core::model::Space) -> Workspace {
        let info = self.model.space_info(sp);
        let machine = self.machine_of(&sp.id);
        let directory = info.as_ref().map(|i| i.top.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| self.folder_for(&sp.id));
        Workspace {
            key: Workspace::key_of(machine.as_deref(), &directory),
            name: self.model.space_name(sp, &self.home()),
            directory,
            repo: info.as_ref().map(|i| i.repo.clone()).unwrap_or_default(),
            branch: info.as_ref().and_then(|i| i.branch.clone()).unwrap_or_default(),
            machine,
            front: self.model.active.as_deref() == Some(sp.id.as_str()),
        }
    }

    /// The migration of the old per-space "Tell the agent" switches (`ui.json`), once the spaces exist and an engine of this build runs; and whether it is done. It is a command like any other: sent off the
    /// UI thread, the page saying "Updating the automation engine\u{2026}" while it is out, and a refusal said once (it is not sent again until the person starts the engine again).
    fn auto_migrate(&mut self, now: Ms) {
        let Some(a) = self.automations.as_ref() else { return };
        // Only an engine of this build knows the command: an older one is handed over from first (the page says it is updating while that happens).
        let current = matches!(a.client.engine(), EngineState::Running { older: false, .. }) || a.client.is_local() || matches!(a.client.engine(), EngineState::NotRunning(_));
        if a.client.migrated_tell() || !current || self.autos.calls.is_pending(&calls::keys::migrate()) || self.autos.calls.failure(&calls::keys::migrate()).is_some() {
            return;
        }
        let have: Vec<(String, bool, bool)> = self.ui.tell.iter().filter(|(_, s)| s.on).map(|(id, s)| (id.clone(), s.on, s.enter)).collect();
        // Spaces arrive with the layout: with switches to carry over, wait for it.
        if !have.is_empty() && self.model.spaces.is_empty() {
            return;
        }
        let tells: Vec<Tell> = have.into_iter().filter_map(|(id, on, enter)| self.model.space(&id).map(|sp| Tell { workspace: self.auto_workspace(sp), on, enter })).collect();
        let _ = now;
        rundr_feature_automations_ui::autos_send(self, calls::keys::migrate(), Command::MigrateTell { tells });
    }

    /// The window's turn for Automations (once a second): the spaces are given to the client, a worker is sent to look at what the engine wrote since the last turn (stats and reads happen there, never
    /// here) and what it found earlier is shown. True when what the lists show changed.
    pub fn poll_automations(&mut self) -> bool {
        if self.automations.is_none() {
            return false;
        }
        let now = rundr_feature_automations_ui::autos_now(self);
        self.auto_migrate(now);
        let list: Vec<Workspace> = self.model.spaces.iter().map(|sp| self.auto_workspace(sp)).collect();
        let key_of: HashMap<String, String> = self.model.spaces.iter().zip(&list).map(|(sp, w)| (sp.id.clone(), w.key.clone())).collect();
        let Some(a) = self.automations.as_mut() else { return false };
        a.space_of = key_of.iter().map(|(s, k)| (k.clone(), s.clone())).collect();
        a.key_of = key_of;
        let given = a.given != list;
        if given {
            a.given = list.clone();
            a.client.set_workspaces(now, list);
        }
        let local = a.client.is_local();
        let mut changed = given;
        if local {
            changed |= self.local_pump(now);
        }
        let Some(a) = self.automations.as_mut() else { return changed };
        if let Some(look) = a.client.look_if_due(now) {
            self.host.spawn("rundr-engine-look", move |host| {
                let looked = look.run(now);
                if looked.changed() {
                    host.post(move |s: &mut Rundr, _tx: &mut Tx| s.automations_looked(looked));
                }
            });
        }
        changed |= self.automations_after();
        changed
    }

    /// A worker's look found something: it is taken in, and what it means is shown.
    fn automations_looked(&mut self, looked: Looked) {
        if let Some(a) = self.automations.as_mut() {
            a.client.adopt(looked);
        }
        self.automations_after();
    }

    /// What the engine's state and what it did mean for the window: the news, the engine that went, the first-quit notice, the engine this window asked for at launch. True when the lists changed.
    fn automations_after(&mut self) -> bool {
        let Some(a) = self.automations.as_mut() else { return false };
        let mut changed = false;
        let news = a.client.take_news();
        let running = a.client.engine().is_running();
        let stopped = std::mem::replace(&mut a.was_running, running) && !running;
        let state = a.client.engine().clone();
        let notice = running && !std::mem::replace(&mut a.noticed, true);
        let launch = !a.launched && self.core.is_some() && !crate::scenes::requested() && !crate::dev::measuring();
        for n in news {
            changed |= self.auto_news(n);
        }
        if stopped && let EngineState::NotRunning(why) = state {
            self.toast("The automation engine stopped", format!("Automations do not run until it is started again: {}.", rundr_feature_automations_ui::words::capital(&why.words())), true, None);
            changed = true;
        }
        if notice {
            self.keep_launch();
        }
        // What is run by hand is a command each (the ones the engine would run: active, not awaiting review), and a question a script asks is told of, or opened where the person waits for it.
        if let Some(a) = self.automations.as_ref() {
            let by_hand: Vec<(String, String)> = a.client.definitions().iter().filter(|d| d.trigger == rundr_automations::model::Trigger::Manual && d.status == rundr_automations::model::Status::Active && d.approval.is_none()).map(|d| (d.id.clone(), d.name.clone())).collect();
            changed |= crate::commands::set_by_hand(by_hand);
        }
        use rundr_feature_automations_ui::ask::Arrived;
        let overlays = (!self.overlays.is_empty(), self.overlays.iter().any(|o| matches!(o, crate::state::Overlay::Palette)));
        match rundr_feature_automations_ui::ask::sync(self, overlays) {
            Some(Arrived::Open) => {
                self.open_overlay(crate::state::Overlay::Palette);
                changed = true;
            }
            Some(Arrived::Notice(title)) => {
                self.ask_notice(title);
                changed = true;
            }
            Some(Arrived::Gone) => {
                self.finish_overlay(crate::overlay::machine::Kind::Palette);
                changed = true;
            }
            None => {}
        }
        if launch {
            if let Some(a) = self.automations.as_mut() {
                a.launched = true;
            }
            self.engine_ask();
            changed = true;
        }
        changed
    }

    /// A question waits that did not open by itself: a quiet notice with an Answer button (and the command "Answer the waiting question"). It takes nothing from the keyboard.
    fn ask_notice(&mut self, title: String) {
        use opencode_ui::toast::{self, Entry, ToastAction};
        let entry = Entry { action: Some(ToastAction::Custom(crate::change::host::ToastAct::Answer)), ..Entry::new(title, Some("The run waits for your answer.".to_owned()), false) };
        toast::show(self, entry, Some(20.0));
    }

    /// "Answer the waiting question": the oldest question that waits is opened in the palette; a toast says so when none does.
    pub(crate) fn ask_answer(&mut self) {
        if rundr_feature_automations_ui::ask::open(self) {
            self.open_overlay(crate::state::Overlay::Palette);
        } else {
            self.toast("No question is waiting", "No script of an automation is asking anything now.", false, None);
        }
    }

    /// Sends `command` to the engine **off the UI thread**, as command `ticket` of the control `key`: a worker waits for the engine (two seconds at most) and posts the answer back
    /// ([`Rundr::engine_answered_call`]). An engine of this process (a scene) answers at once.
    pub(crate) fn engine_ask_send(&mut self, key: &str, ticket: u64, command: Command, request: String) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let Some(a) = self.automations.as_mut() else {
            return self.engine_answered(key, ticket, Err("automations are not open".to_owned()), &mut Tx::default());
        };
        if a.client.is_local() {
            let result = a.client.run_once(command, Some(request), now);
            return self.engine_answered(key, ticket, result, &mut Tx::default());
        }
        let (call, key) = (a.client.call(), key.to_owned());
        self.host.spawn("rundr-engine-ask", move |host| {
            let done = call.run(command, Some(request), now);
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.engine_answered_call(key, ticket, done, tx));
        });
    }

    fn engine_answered_call(&mut self, key: String, ticket: u64, done: Done, tx: &mut Tx) {
        let result = match self.automations.as_mut() {
            Some(a) => a.client.answered(done),
            None => Err("automations are not open".to_owned()),
        };
        self.engine_answered(&key, ticket, result, tx);
    }

    /// The answer to a command: the page's machine takes it (and does what follows a yes), then what the window sends for itself (a held message's Edit, a queued note) carries on.
    fn engine_answered(&mut self, key: &str, ticket: u64, result: Result<Reply, String>, tx: &mut Tx) {
        // "Run: <name>" from the palette or a key has no row in front to say why it was refused.
        if let (Some(id), Err(why)) = (key.strip_prefix("run:"), &result) {
            let name = self.automations.as_ref().and_then(|a| a.client.definition_of(id)).map_or_else(|| id.to_owned(), |d| d.name.clone());
            self.toast(format!("Could not run \u{201c}{name}\u{201d}"), why.clone(), true, None);
        } else if let (Some(_), Err(why)) = (key.strip_prefix("answer:"), &result) {
            self.toast("The answer was not taken", why.clone(), false, None);
        }
        rundr_feature_automations_ui::autos_answered(self, key, ticket, result.clone(), tx);
        self.engine_answered_here(key, result.map(|_| ()), tx);
    }

    /// The window's key of a workspace's space.
    pub(crate) fn auto_space(&self, workspace: &str) -> Option<String> {
        self.automations.as_ref()?.space_of.get(workspace).cloned()
    }

    /// What the engine did that the person is shown here: a toast when its workspace is not in front (a press on it shows the terminal). The system notification is the engine's own.
    fn auto_news(&mut self, news: News) -> bool {
        let run = &news.run;
        let space = self.auto_space(&news.workspace);
        let front = space.as_deref().is_some_and(|s| self.model.active.as_deref() == Some(s));
        let wname = news.workspace_name;
        let name = &run.name;
        let (title, body, show) = if run.event.as_deref() == Some("paused") {
            self.toast("Automation paused", format!("\u{201c}{name}\u{201d} in {wname}: {}", run.output), true, None);
            return true;
        } else if run.outcome != Outcome::Fired && run.outcome != Outcome::Late {
            return false;
        } else if run.held && run.output.starts_with("Held for you") {
            (format!("An automation has a message for an agent in {wname}"), format!("\u{201c}{name}\u{201d}: held for you. Send it, edit it or discard it."), run.to.clone())
        } else if run.output.starts_with("Started ") {
            (format!("Automation started an agent in {wname}"), format!("\u{201c}{name}\u{201d}: {}", run.output.to_lowercase()), run.to.clone())
        } else if run.delivered.is_some() && !run.held {
            let how = if run.delivered.as_ref().is_some_and(|d| d.uncertain) { "it may have been sent" } else { "sent" };
            (format!("Automation sent a message in {wname}"), format!("\u{201c}{name}\u{201d}: {how}"), run.to.clone())
        } else {
            return false;
        };
        if front {
            return false;
        }
        self.toasts.show(crate::toasts::ToastView { title, body, error: false, agent: None, show, open: None, changes: None, lead: None });
        true
    }

    /// The person typed in the terminal `key` (a keystroke or a paste, never what rundr sent): the engine's `awayFor` knows the workspace had the person at the keyboard. Nothing about where or when a
    /// message goes depends on it: the core waits for a draft by itself. Said at most every [`PRESENT_EVERY`], on a worker: the window never waits for the engine to hear it.
    pub fn auto_person_typed(&mut self, key: &str) {
        let Some(address) = self.terms.get(key).map(|t| t.address.clone()) else { return };
        let pane = key.strip_suffix(crate::terms::SWAP).unwrap_or(key);
        let space = self.model.space_of(pane).or_else(|| self.model.pane_of(&address).and_then(|p| self.model.space_of(&p))).map(|sp| sp.id.clone());
        let Some(space) = space else { return };
        let Some(a) = self.automations.as_mut() else { return };
        let Some(workspace) = a.key_of.get(&space).cloned() else { return };
        if !a.client.engine().is_running() || a.present.get(&workspace).is_some_and(|t| t.elapsed() < PRESENT_EVERY) {
            return;
        }
        a.present.insert(workspace.clone(), Instant::now());
        let root = a.client.store().root().to_path_buf();
        let now = rundr_feature_automations_ui::autos_now(self);
        self.host.spawn("rundr-automation-present", move |_host| {
            #[cfg(unix)]
            if let Ok((mut ipc, _)) = rundr_automations::ipc::Client::to_running(&root, now, PRESENT_REACH) {
                let _ = ipc.command(rundr_automations::engine::By::Window, rundr_automations::engine::Command::Present { workspace });
            }
            #[cfg(not(unix))]
            let _ = (root, workspace, now);
        });
    }

    // ---- the engine's own life: asking for one ----------------------------------------------------------------------------------------------

    /// Asks for an engine (at launch, on the page's button): one that runs is left alone, none or an older build is started over herdr-core on a worker ([`start`]).
    pub fn engine_ask(&mut self) {
        let needed = self.automations.as_ref().is_some_and(|a| match a.client.engine() {
            EngineState::NotRunning(_) => true,
            EngineState::Running { older, .. } => *older,
        });
        let effects = start::step(&mut self.autos.start, start::Event::Ask { needed });
        self.engine_effects(effects);
    }

    fn engine_effects(&mut self, effects: Vec<start::Effect>) {
        for effect in effects {
            match effect {
                start::Effect::Begin => self.engine_begin(),
                start::Effect::Toast(why) => self.toast("Automations", why, true, None),
            }
        }
    }

    fn engine_begin(&mut self) {
        let Some(core) = self.core.clone() else {
            self.engine_started(Err("herdr-core is not connected: the engine lives in it".to_owned()));
            return;
        };
        self.host.spawn("rundr-engine-start", move |host: crate::state::Host| {
            let result = cli::ensure_over(&core).map(|e| match e {
                Ensured::Found { pid, .. } => format!("running, pid {pid}"),
                Ensured::Started { address } => format!("started in {address}"),
                Ensured::Replaced { address, .. } => format!("replaced; started in {address}"),
            });
            host.post(move |s: &mut Rundr, _tx: &mut rune::Tx| s.engine_started(result));
        });
    }

    /// The worker's answer: the machine takes it, and the client looks at the lease at once.
    fn engine_started(&mut self, result: Result<String, String>) {
        let effects = start::step(&mut self.autos.start, start::Event::Answered(result));
        self.engine_effects(effects);
        if let Some(a) = self.automations.as_mut() {
            a.client.stale();
        }
    }
}
