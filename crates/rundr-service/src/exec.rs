//! Carrying out what the engine asks (`rundr_automations::engine::Output`): a look at the terminals, a read of a screen, a send, a start, a wait, a notification, a script or a command on a worker.
//!
//! The engine decides; this does the one call and answers with an [`Input`](rundr_automations::engine::Input). Every run is **claimed again** first ([`Host::confirm`]: the lease may have passed to
//! another process since the tick began); an engine that finds it has lost the lease does not make the call and stands down.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use rundr_automations::deliver::Spawned;
use rundr_automations::asking::Prompt;
use rundr_automations::engine::{Input, Output};
use rundr_automations::gate::{Cause, Why};
use rundr_automations::model::{Action, Event as Auto, Ms, TurnEnd};
use rundr_automations::report::Rest;
use rundr_automations::script::Space;
use rundr_automations::sources::forge as forge_events;
use rundr_automations::work::{self, Asks, Context};
use rundr_core::calls::{If, Start, WaitOptions};
use rundr_explain::forge;
use serde_json::{Value, json};

use crate::log::plain;
use crate::notify::Kind;
use crate::reach;
use crate::run::{Host, Msg};

/// The last `lines` lines of `text`.
fn last_lines(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// What a worker reads for a run: only what the engine's [`work::prepare`] asks of it, all read-only.
pub struct RunContext {
    dir: PathBuf,
    allowlist: Vec<String>,
    request: Value,
    agent: Value,
    asker: Option<Asker>,
}

/// Where a script's questions go: the host (which gives them to the engine, which shows them to the person) and the answers' way back, one channel for each question.
#[derive(Clone)]
pub(crate) struct Asker {
    ticket: u64,
    tx: std::sync::mpsc::Sender<Msg>,
    replies: Replies,
}

/// The workers waiting for an answer, by question id.
pub(crate) type Replies = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, std::sync::mpsc::Sender<Result<Value, String>>>>>;

impl RunContext {
    /// What a run of the workspace in `dir` may read: `request` and `agent` are what the caller knows of the workspace's request and agent (null: nothing).
    pub fn new(dir: PathBuf, allowlist: Vec<String>, request: Value, agent: Value) -> RunContext {
        RunContext { dir, allowlist, request, agent, asker: None }
    }

    fn asking(mut self, asker: Asker) -> RunContext {
        self.asker = Some(asker);
        self
    }
}

impl Asks for RunContext {
    /// Hands the question to the host and blocks this worker until a person answers it, it times out (the engine's deadline) or the run is let go. The place of the run is not held: see [`Host::exec`].
    fn ask(&self, prompt: Prompt) -> Result<Value, String> {
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let asker = self.asker.as_ref().ok_or("this run has no one to ask")?;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let id = format!("q{}-{nanos:09}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        let (reply, answer) = std::sync::mpsc::channel();
        asker.replies.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), reply);
        // The engine has its own deadline and answers at it; this one is the backstop for an engine that went away with the question.
        let backstop = std::time::Duration::from_millis(prompt.wait.max(0) as u64 + 30_000);
        let (ticket, asked) = (asker.ticket, id.clone());
        if asker.tx.send(Msg::Done { counted: false, work: Box::new(move |now| Input::Asked { id: asked, ticket, now, prompt }) }).is_err() {
            return Err("the engine stopped before the question was asked".to_owned());
        }
        let result = answer.recv_timeout(backstop).unwrap_or_else(|_| Err("the engine stopped before the question was answered".to_owned()));
        asker.replies.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        result
    }
}

impl Context for RunContext {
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

/// What a delivery of queued messages needs to leave in the send records: where the working tree is, rundr's home, and which records.
pub(crate) struct Held {
    folder: Option<std::path::PathBuf>,
    home: std::path::PathBuf,
    records: Vec<String>,
}

impl Host {
    /// Carries out one thing the engine asked.
    pub(crate) fn exec(&mut self, out: Output, queue: &mut VecDeque<Input>) {
        let now = self.now();
        match out {
            Output::Changed => self.mark_dirty(),
            Output::Wake(at) => self.wake_at(at),
            Output::NeedView { workspace } => {
                let view = self.space_of(&workspace).map(|space| {
                    let cap = Some(self.engine.settings().fresh_tabs_max);
                    reach::view(&space, &self.records, self.programs(), self.link.is_up(), cap)
                });
                // A workspace the layout does not have (it is known from `workspaces.json`, the core not yet read): nothing to reach, and it says so.
                queue.push_back(Input::View { workspace, now, view: view.unwrap_or_default() });
            }
            Output::Read { workspace, terminal } => {
                let Some(core) = self.core.clone() else {
                    queue.push_back(Input::Screen { workspace, now, terminal, result: Err("there is no connection to herdr-core".to_owned()) });
                    return;
                };
                let tx = self.tx.clone();
                let _ = std::thread::Builder::new().name("rundr-read".into()).spawn(move || {
                    let result = core.read(&terminal, 0).map(|r| r.text).map_err(|e| e.to_string());
                    let _ = tx.send(Msg::Done { counted: false, work: Box::new(move |now| Input::Screen { workspace, now, terminal, result }) });
                });
            }
            Output::Send { workspace, terminal, text, caller, at, .. } => {
                if !self.confirm() {
                    return;
                }
                let only_if = match at {
                    Rest::Idle => Some(If::Idle),
                    Rest::Done => None,
                };
                self.send(workspace, terminal, text, caller, only_if, None, queue);
            }
            Output::SendHeld { workspace, terminal, text, at, records } => {
                if !self.confirm() {
                    return;
                }
                // The queue's own delivery goes as an automation's does (`if: idle` for `idle`, none for `done`, never forced); the person's Send goes with no `if`.
                let only_if = at.and_then(|rest| match rest {
                    Rest::Idle => Some(If::Idle),
                    Rest::Done => None,
                });
                let folder = self.found.iter().find(|f| f.ws.key == workspace).map(|f| std::path::PathBuf::from(&f.ws.directory)).filter(|_| !records.is_empty());
                let after = Some(Held { folder, home: self.cfg.home.clone(), records });
                self.send(workspace, terminal, text, "rundr".to_owned(), only_if, after, queue);
            }
            Output::ReadHeld { workspace, terminal } => {
                let Some(core) = self.core.clone() else {
                    queue.push_back(Input::HeldScreen { workspace, terminal, now, result: Err("there is no connection to herdr-core".to_owned()) });
                    return;
                };
                let tx = self.tx.clone();
                let _ = std::thread::Builder::new().name("rundr-read".into()).spawn(move || {
                    let result = core.read(&terminal, 0).map(|r| r.text).map_err(|e| e.to_string());
                    let _ = tx.send(Msg::Done { counted: false, work: Box::new(move |now| Input::HeldScreen { workspace, terminal, now, result }) });
                });
            }
            Output::DropRecord { workspace, record } => {
                let folder = self.found.iter().find(|f| f.ws.key == workspace).map(|f| std::path::PathBuf::from(&f.ws.directory));
                if let Some(folder) = folder {
                    let _ = rundr_automations::ledger::drop_queued(&folder, &self.cfg.home, now, &record);
                }
            }
            Output::WaitTurn { workspace, automation, terminal, caller } => {
                let Some(core) = self.core.clone() else {
                    queue.push_back(Input::TurnEnded { workspace, automation, terminal, now, result: Err("there is no connection to herdr-core".to_owned()) });
                    return;
                };
                let tx = self.tx.clone();
                let _ = std::thread::Builder::new().name("rundr-wait".into()).spawn(move || {
                    let result = core.wait(&terminal, &WaitOptions { timeout: Some(1800.0), caller: Some(caller), ..WaitOptions::default() }).map(|w| TurnEnd { ended: w.ended, reason: w.reason, status: w.status, turn: w.turn }).map_err(|e| e.to_string());
                    let _ = tx.send(Msg::Done { counted: false, work: Box::new(move |now| Input::TurnEnded { workspace, automation, terminal, now, result }) });
                });
            }
            Output::Spawn { workspace, automation, name, program, task, tell_parent, .. } => {
                if !self.confirm() {
                    return;
                }
                self.spawn(workspace, automation, name, program, task, tell_parent, queue);
            }
            Output::Notify { workspace, automation, title, text, bad } => {
                let wname = self.workspace_name(&workspace);
                self.said("notice", &format!("{wname}: {} {}", plain(&title, 80), plain(&text, 100)));
                self.notify(Kind::Notice, &format!("automation-{automation}"), &title, &text);
                let _ = bad;
                self.mark_dirty();
            }
            Output::Acted { workspace, automation, name, act } => {
                self.acted(&workspace, &automation, &name, act);
                self.mark_dirty();
            }
            Output::Answered { prompt, result } => {
                // The first answer is the only one: the engine took it and removed the question, so there is one entry and one send.
                let reply = self.replies.lock().unwrap_or_else(|e| e.into_inner()).remove(&prompt);
                if let Some(reply) = reply {
                    let _ = reply.send(result);
                }
                self.mark_dirty();
            }
            Output::Prepare { ticket, workspace, begin, allowlist, away_minutes, now: at } => {
                if !self.confirm() {
                    return;
                }
                let begin = *begin;
                let info = Space { name: workspace.name.clone(), repo: workspace.repo.clone(), branch: workspace.branch.clone(), away_minutes };
                let dir = PathBuf::from(&workspace.directory);
                // A plain prompt that names no log, thread or file is only text to fill in: no worker needed.
                let local = matches!(&begin.action, Action::Prompt { prompt, .. } if { let n = rundr_automations::prompt::needs(prompt); !n.log_tail && !n.thread && !n.changed });
                if local {
                    let ctx = RunContext::new(dir, allowlist, Value::Null, Value::Null);
                    let result = work::prepare(&begin, info, Rc::new(ctx), at);
                    queue.push_back(Input::Prepared { ticket, now, result });
                    return;
                }
                let request = self.requests.get(&workspace.key).map_or(Value::Null, |r| json!({ "request": forge::reference(r), "number": r.number, "title": r.title, "state": forge::status(r), "url": r.url, "target": r.target_branch }));
                let agent = self.agent_state_of(&workspace.key);
                let tx = self.tx.clone();
                self.calls += 1;
                // A script a person started may ask them something and then waits for as long as they take: it does not hold one of the pool's four places meanwhile (four questions left open would stop every other run).
                let person = begin.by == rundr_automations::run::Starter::Person && matches!(begin.action, Action::Code { .. });
                let asker = person.then(|| Asker { ticket, tx: tx.clone(), replies: self.replies.clone() });
                let job = move || {
                    let mut ctx = RunContext::new(dir, allowlist, request, agent);
                    if let Some(asker) = asker {
                        ctx = ctx.asking(asker);
                    }
                    let result = work::prepare(&begin, info, Rc::new(ctx), at);
                    let _ = tx.send(Msg::Done { counted: true, work: Box::new(move |now| Input::Prepared { ticket, now, result }) });
                };
                if person {
                    let _ = std::thread::Builder::new().name("rundr-run".into()).spawn(job);
                } else {
                    self.pool.run("rundr-run", job);
                }
            }
            Output::RunShell { ticket, workspace, command } => {
                if !self.confirm() {
                    return;
                }
                let (tx, log) = (self.tx.clone(), self.cfg.log.clone());
                self.said("shell", &format!("{}: {}", self.workspace_name(&workspace.key), plain(&command, 120)));
                self.calls += 1;
                self.pool.run("rundr-shell", move || {
                    let ran = rundr_automations::shell::run(std::path::Path::new(&workspace.directory), &command);
                    log.line("shell", &format!("{} exited {}", workspace.name, ran.exit.map_or("without a code".to_owned(), |c| c.to_string())));
                    let _ = tx.send(Msg::Done { counted: true, work: Box::new(move |now| Input::Shelled { ticket, now, exit: ran.exit, output: ran.output }) });
                });
            }
        }
    }

    /// What the workspace's agent is doing, for a script's `tools.agent.state`: the status of the one a message would go to.
    fn agent_state_of(&self, workspace: &str) -> Value {
        let Some(space) = self.space_of(workspace) else { return Value::Null };
        let view = reach::view(&space, &self.records, self.programs(), self.link.is_up(), None);
        let Some(address) = view.default.or_else(|| view.agents.first().map(|a| a.address.clone())) else { return Value::Null };
        let record = self.records.live.get(&address);
        json!({ "status": record.and_then(|r| r["status"].as_str()), "since": record.and_then(|r| r["status_ms"].as_i64()) })
    }

    /// One `terminal.send` on a worker, answered as an input. `held`: what a person sent from the page (no `if`, as `rundr`).
    #[allow(clippy::too_many_arguments)]
    fn send(&mut self, workspace: String, terminal: String, text: String, caller: String, only_if: Option<If>, held: Option<Held>, queue: &mut VecDeque<Input>) {
        let now = self.now();
        let is_held = held.is_some();
        let name = self.records.live.get(&terminal).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned();
        let answer = move |workspace: String, terminal: String, now: Ms, result| if is_held { Input::HeldSent { workspace, terminal, now, result } } else { Input::Sent { workspace, now, result } };
        let Some(core) = self.core.clone() else {
            queue.push_back(answer(workspace, terminal, now, Err(Why::new(Cause::Away, "waiting for the connection to herdr-core"))));
            return;
        };
        let (tx, log) = (self.tx.clone(), self.cfg.log.clone());
        let wname = self.workspace_name(&workspace);
        self.calls += 1;
        let _ = std::thread::Builder::new().name("rundr-send".into()).spawn(move || {
            // A queued note or question: the tree is kept just before it goes in, and the record learns what the core said.
            let tree = held.as_ref().and_then(|h| h.folder.as_ref().map(|folder| (folder.clone(), h.home.clone(), h.records.clone())));
            let snapshot = tree.as_ref().and_then(|(folder, home, _)| rundr_automations::ledger::snapshot_before_send(folder, home, now));
            let result = reach::send_call(&core, &terminal, &text, only_if, &caller, &name);
            if let (Some((folder, home, records)), Ok(d)) = (&tree, &result) {
                let _ = rundr_automations::ledger::delivered(folder, home, now, records, snapshot, d);
            }
            match &result {
                Ok(d) => log.line("send", &format!("{wname}: {terminal} ({name}): {}", d.words())),
                Err(why) => log.line("refused", &format!("{wname}: {terminal} ({name}): {}", why.words)),
            }
            let _ = tx.send(Msg::Done { counted: true, work: Box::new(move |now| answer(workspace, terminal, now, result)) });
        });
    }

    /// Starts a fresh agent of `program` in a new terminal for the automation, in the workspace's folder: the core starts it (`terminal.run`; a template run waits for the agent to be ready and sends the
    /// first message), labelled `rundr.automation=<id>` so the core's own records say which terminals these are, and `herdr.space`/`herdr.tab` so a window adopts it as a tab of the space.
    #[allow(clippy::too_many_arguments)]
    fn spawn(&mut self, workspace: String, automation: String, name: String, program: String, task: Option<String>, tell_parent: bool, queue: &mut VecDeque<Input>) {
        let now = self.now();
        let fail = |queue: &mut VecDeque<Input>, workspace: String, why: String| queue.push_back(Input::Started { workspace, now, result: Err(why) });
        let Some(found) = self.found.iter().find(|f| f.ws.key == workspace).cloned() else { return fail(queue, workspace, "the workspace went away".to_owned()) };
        let Some(argv) = (self.programs().run_argv)(&program).filter(|argv| !argv.is_empty()) else { return fail(queue, workspace, format!("{program:?} is not an agent rundr knows how to start")) };
        let Some(core) = self.core.clone() else { return fail(queue, workspace, "waiting for the connection to herdr-core".to_owned()) };
        let template = self.templates.iter().find(|t| t.error.is_none() && t.name.eq_ignore_ascii_case(&program)).map(|t| t.name.clone());
        let view = reach::view(&found.space, &self.records, self.programs(), true, None);
        let parent = tell_parent.then(|| view.default.clone().or_else(|| view.agents.first().map(|a| a.address.clone()))).flatten();
        let tab = format!("auto-{}", now);
        let labels = [("herdr.space".to_owned(), found.space.id.clone()), ("herdr.tab".to_owned(), tab), ("rundr.automation".to_owned(), automation.clone())].into();
        let start = Start { cwd: Some(found.ws.directory.clone()).filter(|c| !c.is_empty()), labels, no_notify: !tell_parent, parent, keep: true, ..Start::default() };
        let (tx, log) = (self.tx.clone(), self.cfg.log.clone());
        let (wname, finish) = (found.ws.name.clone(), self.programs().finish);
        self.calls += 1;
        let _ = std::thread::Builder::new().name("rundr-spawn".into()).spawn(move || {
            let started = match (&template, &task) {
                (Some(t), Some(task)) => core.run_template(t, task, start.clone()),
                _ => core.start(&Start { argv: finish(argv), ..start.clone() }),
            };
            let result = started.map_err(|e| e.to_string()).map(|s| {
                let first = reach::first_of(template.is_some(), task.is_some(), s.first_message);
                Spawned { address: s.address, first }
            });
            match &result {
                Ok(s) => log.line("started", &format!("{wname}: \"{name}\" started {program} in {}", s.address)),
                Err(why) => log.line("refused", &format!("{wname}: \"{name}\" could not start {program}: {why}")),
            }
            let _ = tx.send(Msg::Done { counted: true, work: Box::new(move |now| Input::Started { workspace, now, result }) });
        });
    }
}
