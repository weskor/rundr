//! Automations in the window: the engine of `rundr-automations`, driven by the app's own loop.
//!
//! The engine is pure: it is told what happened (a poll's events, a look at the agents, git's facts, the time, what a worker prepared, how a send went) and answers with what to do
//! ([`Output`]). This file is the other half: it feeds the engine from what the app already reads (the request watcher's polls, the agents' tracker, `git`), and carries the answers out through
//! the app's own seams: a worker thread for what waits (a forge call, a script, a shell command, a call to herdr-core: `terminal.send`, `terminal.read`, `terminal.run`, `terminal.wait`; see `reach`),
//! the toast and the system notification for a notice. What the window shows of a message held for the person is read from the engine (`Engine::held`).
//!
//! The engine is opened by the real window (and by a scene that asks for it), never by a test of another feature: it writes under `$RUNDR_HOME/automations`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use rundr_automations::engine::{Act, Engine, Input, Output, Tell};
use rundr_automations::model::{Action, Event as Auto, Ms, Trigger};
use rundr_automations::run::{Begin, Fail};
use rundr_automations::script::Space;
use rundr_automations::sources::{agent, forge as forge_events, git};
use rundr_automations::store::Store;
use rundr_automations::work::{self, Context};
use rundr_automations::workspace::Workspace;
use rundr_explain::forge;
use serde_json::{Value, json};

use crate::state::{Host, Rundr};

mod held;
mod reach;
pub(crate) use held::HeldEdit;
pub(crate) use reach::{core_send, silent_record};
#[cfg(test)]
mod reach_tests;

/// What the window keeps for delivering to terminals through herdr-core, apart from the engine: the core's templates (`templates.list`, read once when it connects: a fresh agent whose program has one is
/// started from it), the open "Edit" dialog of a held message ([`HeldEdit`]), and what a scene or a test with no core was last sent for each space (the stand-in for the core's `terminal.send`).
#[derive(Default)]
pub struct Delivery {
    pub templates: Vec<rundr_core::calls::Template>,
    pub held_edit: Option<HeldEdit>,
    pub sent: crate::requests::tell::Teller,
}

/// How often git is asked about a workspace (only where an automation listens to `git` events).
const GIT_EVERY: Duration = Duration::from_secs(30);

/// What the window keeps of the engine.
pub struct Automations {
    pub engine: Engine,
    /// When the engine asked to be ticked.
    wake: Option<Ms>,
    /// The workspaces as last given to the engine.
    given: Vec<Workspace>,
    /// The workspace key of each space, and the space of each key.
    key_of: HashMap<String, String>,
    space_of: HashMap<String, String>,
    git_asked: HashMap<String, Instant>,
    git_running: HashSet<String>,
    /// What the workers send when they finish ([`Rundr::auto_work`]), read by the next poll.
    results: Sender<Done>,
    done: Receiver<Done>,
    /// The tabs of fresh agents a worker started, to be added to the window's layout on its own thread at the next poll: `(space, tab, pane, name, address)`.
    tabs: Sender<NewTab>,
    new_tabs: Receiver<NewTab>,
}

/// A tab for a terminal the core started for an automation: `(space, tab, pane, name, address)`.
type NewTab = (String, String, String, String, String);

/// What a worker finished, made into an input of the engine on the window's thread with the time then.
type Done = Box<dyn FnOnce(Ms) -> Input + Send>;

impl Automations {
    fn new(engine: Engine) -> Automations {
        let (results, done) = std::sync::mpsc::channel();
        let (tabs, new_tabs) = std::sync::mpsc::channel();
        Automations { engine, wake: None, given: Vec::new(), key_of: HashMap::new(), space_of: HashMap::new(), git_asked: HashMap::new(), git_running: HashSet::new(), results, done, tabs, new_tabs }
    }

    /// The workspace key of a space, as the engine was last given it.
    pub fn workspace_key(&self, space: &str) -> Option<String> {
        self.key_of.get(space).cloned()
    }
}

/// The last `lines` lines of `text`.
fn last_lines(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// What a worker reads for a run: only what the engine's [`work::prepare`] asks of it, all read-only.
struct AppContext {
    dir: PathBuf,
    allowlist: Vec<String>,
    request: Value,
    agent: Value,
}

impl Context for AppContext {
    fn log_tail(&self, event: Option<&Auto>, job: Option<&str>, lines: usize) -> Result<String, String> {
        let event = event.ok_or("this run has no event")?;
        let jobs = event.data.get("jobs").or_else(|| event.data.get("failing")).and_then(Value::as_array).cloned().unwrap_or_default();
        let picked = jobs.iter().find(|j| job.is_none_or(|n| j["name"] == n)).or_else(|| jobs.first()).ok_or("the event names no job")?;
        let url = picked["url"].as_str().ok_or("the job has no page address")?;
        let log = forge::job_log_within(&self.dir, url, forge::TIMEOUT).map_err(|e| e.to_string())?;
        Ok(last_lines(&log, lines))
    }

    fn thread(&self, event: Option<&Auto>) -> Result<Value, String> {
        let event = event.ok_or("this run has no event")?;
        let number = event.data["number"].as_u64().ok_or("the event names no request")?;
        let logins: Vec<String> = event.data["logins"].as_array().map(|l| l.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        let found = forge::discussions_within(&self.dir, number, forge::TIMEOUT).map_err(|e| e.to_string())?;
        Ok(forge_events::thread_view(&found, &logins, &self.allowlist))
    }

    fn changed(&self) -> Result<(String, Vec<String>), String> {
        let out = rundr_explain::git::run_git(&["diff-index", "--name-only", "HEAD"], rundr_explain::git::RunOptions::new(&self.dir)).map_err(|e| e.to_string())?;
        Ok(("the working tree against the last commit".to_owned(), out.text().lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()))
    }

    fn request(&self) -> Result<Value, String> {
        if self.request.is_null() { Err("this workspace has no request".to_owned()) } else { Ok(self.request.clone()) }
    }

    fn git_status(&self) -> Result<Value, String> {
        let f = rundr_explain::change::target_facts(&self.dir).map_err(|e| e.to_string())?;
        Ok(json!({ "branch": f.branch, "head": f.head, "target": f.target, "behindTarget": f.behind, "dirty": f.dirty }))
    }

    fn agent_state(&self) -> Result<Value, String> {
        if self.agent.is_null() { Err("this workspace has no agent".to_owned()) } else { Ok(self.agent.clone()) }
    }
}

impl Rundr {
    /// Opens the engine (the window calls this once the app is up): the store under the config folder, the shipped defaults (once, paused), a definitions file that does not read is said in a toast
    /// and left alone.
    pub fn automations_open(&mut self) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let zone = Some(rundr_automations::time::system_zone());
        let mut engine = Engine::open(Store::at_home(&rundr_settings::home_dir()), now, zone);
        if let Err(why) = engine.seed_defaults(now) {
            self.toast("Automations", format!("The shipped automations could not be saved: {why}"), true, None);
        }
        if let Some(error) = engine.error().map(str::to_owned) {
            self.toast("Automations", error, true, None);
        }
        self.automations = Some(Automations::new(engine));
    }

    /// Puts `engine` in place of the one opened over the config folder: what a scene or a test seeds over a store of its own.
    pub(crate) fn automations_adopt(&mut self, engine: Engine) {
        self.automations = Some(Automations::new(engine));
    }

    /// The workspace of a space, for the engine: its checkout's top folder on its machine.
    fn auto_workspace(&self, sp: &rundr_core::model::Space) -> Workspace {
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

    /// The agents of every space, as the engine's agent machine reads them.
    fn auto_looks(&self, key_of: &HashMap<String, String>) -> Vec<(String, agent::Seen)> {
        self.agent_rows()
            .into_iter()
            .filter_map(|row| {
                let workspace = key_of.get(&row.space)?.clone();
                let name = self.live.get(&row.address).and_then(|r| r["program"]["name"].as_str()).unwrap_or("agent").to_owned();
                let since = self.tracker.changed.get(&row.address).map_or(0, |s| s.at as Ms);
                Some((workspace, agent::Seen { address: row.address, name, status: row.status, since }))
            })
            .collect()
    }

    /// The migration of the old per-space "Tell the agent" switches (`ui.json`), once the spaces exist; and whether it is done.
    fn auto_migrate(&mut self, now: Ms) {
        let Some(a) = self.automations.as_ref() else { return };
        if a.engine.migrated_tell() {
            return;
        }
        let have: Vec<(String, bool, bool)> = self.ui.tell.iter().filter(|(_, s)| s.on).map(|(id, s)| (id.clone(), s.on, s.enter)).collect();
        // Spaces arrive with the layout: with switches to carry over, wait for it.
        if !have.is_empty() && self.model.spaces.is_empty() {
            return;
        }
        let tells: Vec<Tell> = have.into_iter().filter_map(|(id, on, enter)| self.model.space(&id).map(|sp| Tell { workspace: self.auto_workspace(sp), on, enter })).collect();
        let Some(a) = self.automations.as_mut() else { return };
        if let Err(why) = a.engine.migrate_tell(&tells, now) {
            self.toast("Automations", format!("\"Tell the agent\" could not be carried over: {why}"), true, None);
        }
    }

    /// The window's turn for Automations (twice a second): what the app read is given to the engine, time passes, and what the engine asks is done. True when what the lists show changed.
    pub fn poll_automations(&mut self) -> bool {
        let reads = self.requests.take_reads();
        if self.automations.is_none() {
            return false;
        }
        let now = rundr_feature_automations_ui::autos_now(self);
        self.auto_migrate(now);
        let list: Vec<Workspace> = self.model.spaces.iter().map(|sp| self.auto_workspace(sp)).collect();
        let key_of: HashMap<String, String> = self.model.spaces.iter().zip(&list).map(|(sp, w)| (sp.id.clone(), w.key.clone())).collect();
        let mut inputs = Vec::new();
        if let Some(a) = self.automations.as_mut() {
            a.space_of = key_of.iter().map(|(s, k)| (k.clone(), s.clone())).collect();
            a.key_of = key_of.clone();
            if a.given != list {
                a.given = list.clone();
                inputs.push(Input::Workspaces { now, list });
            }
        }
        // The tabs of the fresh agents the core started, in the layout before the engine hears that they started.
        let tabs: Vec<NewTab> = self.automations.as_ref().map(|a| a.new_tabs.try_iter().collect()).unwrap_or_default();
        for (space, ctx, pane, name, address) in tabs {
            self.auto_add_tab(&space, &ctx, &pane, &name, &address);
        }
        // What the workers finished since the last turn (a call to the core, a prepared run, a command), as inputs with the time now.
        if let Some(a) = self.automations.as_mut() {
            let done: Vec<Done> = a.done.try_iter().collect();
            inputs.extend(done.into_iter().map(|work| work(now)));
        }
        for r in reads {
            if let Some(workspace) = key_of.get(&r.space) {
                if !r.events.is_empty() {
                    let events = forge_events::translate(&r.read, &r.events, now);
                    inputs.push(Input::Forge { workspace: workspace.clone(), now, events });
                }
                inputs.push(Input::Read { workspace: workspace.clone(), now, read: Box::new(r.read), viewer: r.viewer });
            }
        }
        let looks = self.auto_looks(&key_of);
        if !looks.is_empty() {
            inputs.push(Input::Agents { now, looks });
        }
        self.auto_ask_git();
        if let Some(a) = self.automations.as_mut()
            && (a.wake.is_some_and(|w| w <= now) || a.engine.delivering())
        {
            a.wake = None;
            inputs.push(Input::Tick { now });
        }
        let mut changed = false;
        if let Some(a) = self.automations.as_mut() {
            let outs = a.engine.refresh(now);
            let mut queue: VecDeque<Input> = VecDeque::new();
            for out in outs {
                changed |= self.auto_do(out, &mut queue);
            }
            inputs.extend(queue);
        }
        changed | self.auto_run(inputs)
    }

    /// Asks git about each local workspace now and then, where a `git` automation listens; the facts come back on the window's thread.
    fn auto_ask_git(&mut self) {
        let Some(a) = self.automations.as_mut() else { return };
        let listens = a.engine.definitions().iter().any(|d| matches!(&d.trigger, Trigger::Event { server, .. } if server == "git"));
        if !listens || crate::scenes::seams_allowed() {
            return;
        }
        let at = Instant::now();
        let due: Vec<Workspace> = a.given.iter().filter(|w| w.machine.is_none() && !a.git_running.contains(&w.key) && a.git_asked.get(&w.key).is_none_or(|t| at.duration_since(*t) >= GIT_EVERY)).cloned().collect();
        for w in due {
            a.git_asked.insert(w.key.clone(), at);
            a.git_running.insert(w.key.clone());
            self.host.spawn("rundr-automation-git", move |host: Host| {
                let facts = rundr_explain::change::target_facts(Path::new(&w.directory)).ok().map(|f| git::Facts { head: f.head, branch: f.branch, target: f.target, target_sha: f.target_sha, behind: f.behind, dirty: f.dirty });
                let key = w.key;
                host.post(move |s: &mut Rundr, _tx: &mut rune::Tx| {
                    if let Some(a) = s.automations.as_mut() {
                        a.git_running.remove(&key);
                    }
                    s.auto_run(vec![Input::Git { workspace: key, now: rundr_feature_automations_ui::autos_now(s), facts }]);
                });
            });
        }
    }

    /// Gives the engine `inputs` and carries out what it asks, and what the answers to that ask in turn.
    pub fn auto_run(&mut self, inputs: Vec<Input>) -> bool {
        let mut queue: VecDeque<Input> = inputs.into();
        let mut changed = false;
        while let Some(input) = queue.pop_front() {
            let Some(a) = self.automations.as_mut() else { return changed };
            let outs = a.engine.handle(input);
            for out in outs {
                changed |= self.auto_do(out, &mut queue);
            }
        }
        changed
    }

    pub(crate) fn auto_space(&self, workspace: &str) -> Option<String> {
        self.automations.as_ref()?.space_of.get(workspace).cloned()
    }

    /// What an automation did that the person is shown: the mark on the terminal it typed into, a toast when its workspace is not in front (a press on it shows the terminal), and the system
    /// notification the Settings allow for its kind.
    fn auto_acted(&mut self, workspace: &str, automation: &str, name: &str, act: Act) {
        use rundr_settings::alerts::Kind;
        let space = self.auto_space(workspace);
        let front = space.as_deref().is_some_and(|s| self.model.active.as_deref() == Some(s));
        let wname = space.as_deref().and_then(|s| self.model.space(s)).map(|sp| self.model.space_name(sp, &self.home())).unwrap_or_default();
        let id = format!("automation-{automation}");
        match act {
            Act::Sent { terminal, .. } => {
                let title = format!("Automation sent a message in {wname}");
                let body = format!("\u{201c}{name}\u{201d}: sent, the agent is working on it");
                if !front {
                    self.toasts.show(crate::toasts::ToastView { title: title.clone(), body: body.clone(), error: false, agent: None, show: Some(terminal), open: None });
                }
                self.auto_notify(Kind::AutomationTyped, &id, &title, &body);
            }
            Act::Held { terminal, .. } => {
                let title = format!("An automation has a message for an agent in {wname}");
                let body = format!("\u{201c}{name}\u{201d}: nothing was typed. Send it, edit it or discard it.");
                if !front {
                    self.toasts.show(crate::toasts::ToastView { title: title.clone(), body: body.clone(), error: false, agent: None, show: Some(terminal), open: None });
                }
                self.auto_notify(Kind::AutomationTyped, &id, &title, &body);
            }
            Act::Started { program, enter, terminal } => {
                let (title, body) = (format!("Automation started an agent in {wname}"), format!("\u{201c}{name}\u{201d} started {program} in a new tab{}", if enter { ": it is working on the message" } else { "" }));
                if !front {
                    self.toasts.show(crate::toasts::ToastView { title: title.clone(), body: body.clone(), error: false, agent: None, show: terminal, open: None });
                }
                self.auto_notify(Kind::AutomationTyped, &id, &title, &body);
            }
            Act::Paused { reason } => {
                let title = "Automation paused".to_owned();
                let body = format!("\u{201c}{name}\u{201d} in {wname}: {reason}");
                self.toast(title.clone(), body.clone(), true, None);
                self.auto_notify(Kind::AutomationPaused, &id, &title, &body);
            }
        }
    }

    /// The system notification of an automation's kind, where Notifications and that kind's own switch are on.
    fn auto_notify(&self, kind: rundr_settings::alerts::Kind, id: &str, title: &str, body: &str) {
        if self.settings.notifications && self.settings.alert_choice(kind.id()).notify {
            crate::alerts::notify(id, title, body, "");
        }
    }

    /// Carries out what the engine asked of a command of the page (pause, resume, run now, a new automation): the same loop the window's poll runs. True when what the lists show changed.
    pub fn auto_apply(&mut self, outs: Vec<Output>) -> bool {
        let mut queue: VecDeque<Input> = VecDeque::new();
        let mut changed = false;
        for out in outs {
            changed |= self.auto_do(out, &mut queue);
        }
        changed | self.auto_run(queue.into())
    }

    /// Runs `work` on a worker thread. What it returns is made into an input of the engine by the next poll, which the worker asks the window for at once: a poll of the window's own clock
    /// (twice a second) and a test's `poll_automations` find the same answers.
    pub(crate) fn auto_work(&self, name: &str, work: impl FnOnce() -> Done + Send + 'static) {
        let Some(a) = self.automations.as_ref() else { return };
        let results = a.results.clone();
        self.host.spawn(name, move |host: Host| {
            let _ = results.send(work());
            host.post(|s: &mut Rundr, _tx: &mut rune::Tx| {
                s.poll_automations();
            });
        });
    }

    /// Carries out one thing the engine asked. True when something visible changed.
    fn auto_do(&mut self, out: Output, queue: &mut VecDeque<Input>) -> bool {
        match out {
            Output::Changed => return true,
            Output::Wake(at) => {
                if let Some(a) = self.automations.as_mut() {
                    a.wake = Some(a.wake.map_or(at, |w| w.min(at)));
                }
            }
            Output::NeedView { workspace } => {
                if let Some(space) = self.auto_space(&workspace) {
                    let view = self.auto_view(&space);
                    queue.push_back(Input::View { workspace, now: rundr_feature_automations_ui::autos_now(self), view });
                }
            }
            Output::Read { workspace, terminal } => self.auto_read(workspace, terminal, queue),
            Output::Send { workspace, terminal, text, caller, at, .. } => self.auto_send(workspace, terminal, text, caller, at, queue),
            Output::SendHeld { workspace, terminal, text } => self.auto_send_held(workspace, terminal, text, queue),
            Output::WaitTurn { workspace, automation, terminal, caller } => self.auto_wait_turn(workspace, automation, terminal, caller, queue),
            Output::Spawn { workspace, automation, name, program, task, tell_parent, .. } => self.auto_spawn(workspace, automation, name, program, task, tell_parent, queue),
            Output::Notify { workspace, automation, title, text, bad } => {
                let id = format!("automation-{automation}");
                if self.settings.notifications && self.settings.alert_choice(rundr_settings::alerts::Kind::AutomationNotice.id()).notify {
                    crate::alerts::notify(&id, &title, &text, "");
                }
                let _ = workspace;
                self.toast(title, text, bad, None);
                return true;
            }
            Output::Acted { workspace, automation, name, act } => {
                self.auto_acted(&workspace, &automation, &name, act);
                return true;
            }
            Output::Prepare { ticket, workspace, begin, allowlist, away_minutes, now } => {
                let begin = *begin;
                // A plain prompt that names no log, thread or file is only text to fill in: no worker needed. A scene or a test starts no worker either (it reads no forge and runs no process): its scripts are prepared here.
                let local = matches!(&begin.action, Action::Prompt { prompt, .. } if { let n = rundr_automations::prompt::needs(prompt); !n.log_tail && !n.thread && !n.changed }) || (crate::scenes::seams_allowed() && matches!(&begin.action, Action::Code { .. }));
                if local {
                    let info = Space { name: workspace.name.clone(), repo: workspace.repo.clone(), branch: workspace.branch.clone(), away_minutes };
                    let ctx = AppContext { dir: PathBuf::from(&workspace.directory), allowlist, request: Value::Null, agent: Value::Null };
                    let result = work::prepare(&begin, info, Rc::new(ctx), now);
                    queue.push_back(Input::Prepared { ticket, now: rundr_feature_automations_ui::autos_now(self), result });
                } else {
                    self.auto_prepare(ticket, workspace, begin, allowlist, away_minutes, now);
                }
            }
            Output::RunShell { ticket, workspace, command } => {
                self.auto_work("rundr-automation-shell", move || {
                    let ran = rundr_automations::shell::run(Path::new(&workspace.directory), &command);
                    Box::new(move |now| Input::Shelled { ticket, now, exit: ran.exit, output: ran.output })
                });
            }
        }
        false
    }

    /// Prepares a run on a worker: the context a prompt names or the script's answer, and posts the result back.
    fn auto_prepare(&mut self, ticket: u64, workspace: Workspace, begin: Begin, allowlist: Vec<String>, away_minutes: Option<u64>, now: Ms) {
        let space = self.auto_space(&workspace.key);
        let request = space.as_deref().and_then(|s| self.requests.found.get(s)).map_or(Value::Null, |r| json!({ "request": forge::reference(r), "number": r.number, "title": r.title, "state": forge::status(r), "url": r.url, "target": r.target_branch }));
        let agent = space
            .as_deref()
            .and_then(|s| self.ask_agents(s).into_iter().next())
            .and_then(|a| self.agent_rows().into_iter().find(|r| r.address == a.address))
            .map_or(Value::Null, |r| json!({ "status": r.status, "since": self.tracker.changed.get(&r.address).map(|s| s.at) }));
        let ctx = AppContext { dir: PathBuf::from(&workspace.directory), allowlist, request, agent };
        let info = Space { name: workspace.name.clone(), repo: workspace.repo.clone(), branch: workspace.branch.clone(), away_minutes };
        self.auto_work("rundr-automation-run", move || {
            let result: Result<_, Fail> = work::prepare(&begin, info, Rc::new(ctx), now);
            Box::new(move |at| Input::Prepared { ticket, now: at, result })
        });
    }

    /// The person typed in the terminal `key` (a keystroke or a paste, never what rundr sent): the engine's `awayFor` knows the workspace had the person at the keyboard. Nothing about where or when a
    /// message goes depends on it: the core waits for a draft by itself.
    pub fn auto_person_typed(&mut self, key: &str) {
        let Some(address) = self.terms.get(key).map(|t| t.address.clone()) else { return };
        let pane = key.strip_suffix(crate::terms::SWAP).unwrap_or(key);
        let space = self.model.space_of(pane).or_else(|| self.model.pane_of(&address).and_then(|p| self.model.space_of(&p))).map(|sp| sp.id.clone());
        let Some(space) = space else { return };
        let Some(a) = self.automations.as_ref() else { return };
        let Some(workspace) = a.key_of.get(&space).cloned() else { return };
        self.auto_run(vec![Input::Present { workspace, now: rundr_feature_automations_ui::autos_now(self) }]);
    }
}
