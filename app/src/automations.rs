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

use rundr_automations::client::{Client, News};
use rundr_automations::engine::{Tell, live::EngineState};
use rundr_automations::model::{Ms, Outcome, Status};
use rundr_automations::store::Store;
use rundr_automations::workspace::Workspace;
use rundr_feature_automations_ui::start;
use rundr_service::ensure::Ensured;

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
}

impl Automations {
    fn new(client: Client) -> Automations {
        Automations { client, given: Vec::new(), key_of: HashMap::new(), space_of: HashMap::new(), present: HashMap::new(), wake: None, launched: false, was_running: false, noticed: false }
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
    /// Opens the store for reading (the window calls this once the app is up): the shipped defaults (once, paused) where no engine runs to seed them, and a definitions file that does not read is said in a
    /// toast and left alone.
    pub fn automations_open(&mut self) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let mut client = Client::open(Store::at_home(&rundr_settings::home_dir()), now, Some(rundr_automations::time::system_zone()), cli::this_build());
        if let Err(why) = client.seed_defaults(now) {
            self.toast("Automations", format!("The shipped automations could not be saved: {why}"), true, None);
        }
        if let Some(error) = client.error().map(str::to_owned) {
            self.toast("Automations", error, true, None);
        }
        self.automations = Some(Automations::new(client));
        self.autos.last_here = self.ui.autos_seen;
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

    /// The migration of the old per-space "Tell the agent" switches (`ui.json`), once the spaces exist; and whether it is done.
    fn auto_migrate(&mut self, now: Ms) {
        let Some(a) = self.automations.as_ref() else { return };
        if a.client.migrated_tell() {
            return;
        }
        let have: Vec<(String, bool, bool)> = self.ui.tell.iter().filter(|(_, s)| s.on).map(|(id, s)| (id.clone(), s.on, s.enter)).collect();
        // Spaces arrive with the layout: with switches to carry over, wait for it.
        if !have.is_empty() && self.model.spaces.is_empty() {
            return;
        }
        let tells: Vec<Tell> = have.into_iter().filter_map(|(id, on, enter)| self.model.space(&id).map(|sp| Tell { workspace: self.auto_workspace(sp), on, enter })).collect();
        let Some(a) = self.automations.as_mut() else { return };
        if let Err(why) = a.client.migrate_tell(tells, now) {
            self.toast("Automations", format!("\"Tell the agent\" could not be carried over: {why}"), true, None);
        }
    }

    /// The window's turn for Automations (once a second): the spaces are given to the client, what the engine wrote since the last turn is read (a `stat` of two files and the lease), and what it did while
    /// this window looked on is shown. True when what the lists show changed.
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
        changed |= a.client.poll(now);
        let news = a.client.take_news();
        let running = a.client.engine().is_running();
        let stopped = std::mem::replace(&mut a.was_running, running) && !running;
        let state = a.client.engine().clone();
        let notice = running && !std::mem::replace(&mut a.noticed, true);
        let launch = !a.launched && self.core.is_some() && !crate::scenes::requested() && !rundr_perf::startup::measuring();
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
        if launch {
            if let Some(a) = self.automations.as_mut() {
                a.launched = true;
            }
            self.engine_ask();
            changed = true;
        }
        changed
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
            (format!("An automation has a message for an agent in {wname}"), format!("\u{201c}{name}\u{201d}: nothing was typed. Send it, edit it or discard it."), run.to.clone())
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
        self.toasts.show(crate::toasts::ToastView { title, body, error: false, agent: None, show, open: None, changes: None });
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
            self.engine_answered(Err("herdr-core is not connected: the engine lives in it".to_owned()));
            return;
        };
        self.host.spawn("rundr-engine-start", move |host: crate::state::Host| {
            let result = cli::ensure_over(&core).map(|e| match e {
                Ensured::Found { pid, .. } => format!("running, pid {pid}"),
                Ensured::Started { address } => format!("started in {address}"),
                Ensured::Replaced { address, .. } => format!("replaced; started in {address}"),
            });
            host.post(move |s: &mut Rundr, _tx: &mut rune::Tx| s.engine_answered(result));
        });
    }

    /// The worker's answer: the machine takes it, and the client looks at the lease at once.
    fn engine_answered(&mut self, result: Result<String, String>) {
        let effects = start::step(&mut self.autos.start, start::Event::Answered(result));
        self.engine_effects(effects);
        let now = rundr_feature_automations_ui::autos_now(self);
        if let Some(a) = self.automations.as_mut() {
            a.client.poll(now);
        }
    }
}
