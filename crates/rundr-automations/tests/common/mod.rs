//! A fake app around the engine: it carries out what the engine asks (a prepare job, typing, a new agent, a notification, a shell command, a look at the terminals) with fakes, records
//! it, and feeds the answers back, so a test reads "event in, exact text typed". The clock is the test's.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use rundr_automations::deliver::{Reach, View};
use rundr_automations::engine::{Act, Engine, Input, Output};
use rundr_automations::model::{Event, Ms};
use rundr_automations::script::Space;
use rundr_automations::store::Store;
use rundr_automations::work::{self, Context};
use rundr_automations::workspace::Workspace;
use rundr_explain::forge::watch::Watched;
use serde_json::{Value, json};
use tempfile::TempDir;

pub const T0: Ms = 1_800_000_000_000;

/// What the fake forge, git and agent say.
#[derive(Default)]
pub struct Fake {
    pub log: RefCell<Option<String>>,
    pub thread: RefCell<Option<Value>>,
    pub calls: RefCell<Vec<String>>,
}

impl Context for Fake {
    fn log_tail(&self, _: Option<&Event>, job: Option<&str>, lines: usize) -> Result<String, String> {
        self.calls.borrow_mut().push(format!("log_tail {job:?} {lines}"));
        self.log.borrow().clone().ok_or_else(|| "no log".to_owned())
    }
    fn thread(&self, _: Option<&Event>) -> Result<Value, String> {
        self.calls.borrow_mut().push("thread".into());
        self.thread.borrow().clone().ok_or_else(|| "no thread".to_owned())
    }
    fn changed(&self) -> Result<(String, Vec<String>), String> {
        self.calls.borrow_mut().push("changed".into());
        Ok(("Since agent stopped".to_owned(), vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()]))
    }
    fn request(&self) -> Result<Value, String> {
        Ok(json!({ "number": 565, "state": "open" }))
    }
    fn git_status(&self) -> Result<Value, String> {
        Ok(json!({ "branch": "feat", "dirty": 0 }))
    }
    fn agent_state(&self) -> Result<Value, String> {
        Ok(json!({ "status": "idle" }))
    }
}

#[derive(Debug, PartialEq)]
pub struct Typed {
    pub workspace: String,
    pub terminal: String,
    pub text: String,
    pub enter: bool,
}

pub struct Harness {
    pub engine: Engine,
    pub now: Ms,
    pub dir: TempDir,
    pub fake: Rc<Fake>,
    pub typed: Vec<Typed>,
    pub notified: Vec<(String, String, String)>,
    pub spawned: Vec<(String, String, Option<String>)>,
    /// The tab name and the automation of each fresh agent started, in the order of `spawned`.
    pub spawned_as: Vec<(String, String)>,
    pub shells: Vec<(String, String)>,
    /// What automations did that the person is shown: a message typed, an agent started, a pause (workspace, automation name, what).
    pub acted: Vec<(String, String, Act)>,
    /// What each workspace's terminals look like to the delivery machine.
    pub views: BTreeMap<String, View>,
    /// Typing fails with this reason while it is set.
    pub type_fails: Option<String>,
    pub spawn_fails: Option<String>,
    pub shell_exit: i32,
    pub prepared: usize,
}

pub fn ws(name: &str) -> Workspace {
    let directory = format!("/work/{name}");
    Workspace { key: format!("local:{directory}"), name: name.to_owned(), directory, repo: "rundr".into(), branch: "feat".into(), machine: None, front: true }
}

pub fn agent_view() -> View {
    View { agents: vec![Reach { address: "t1".into(), blocked: None }], default: Some("t1".into()), ..View::default() }
}

impl Harness {
    pub fn new() -> Harness {
        let dir = tempfile::tempdir_in(std::env::var_os("TMPDIR").unwrap_or_else(|| "/var/tmp".into())).expect("a temp dir");
        let engine = Engine::open(Store::at_home(dir.path()), T0, Some("UTC".into()));
        Harness { engine, now: T0, dir, fake: Rc::new(Fake::default()), typed: Vec::new(), notified: Vec::new(), spawned: Vec::new(), spawned_as: Vec::new(), shells: Vec::new(), acted: Vec::new(), views: BTreeMap::new(), type_fails: None, spawn_fails: None, shell_exit: 0, prepared: 0 }
    }

    /// A new engine over the same files, as after a restart.
    pub fn restart(&mut self) {
        self.engine = Engine::open(Store::at_home(self.dir.path()), self.now, Some("UTC".into()));
    }

    pub fn store(&self) -> Store {
        Store::at_home(self.dir.path())
    }

    pub fn workspaces(&mut self, list: &[Workspace]) {
        for w in list {
            self.views.entry(w.key.clone()).or_insert_with(agent_view);
        }
        let out = self.engine.handle(Input::Workspaces { now: self.now, list: list.to_vec() });
        self.run(out);
    }

    pub fn feed(&mut self, input: Input) {
        let out = self.engine.handle(input);
        self.run(out);
    }

    pub fn run(&mut self, outputs: Vec<Output>) {
        let mut queue = outputs;
        while !queue.is_empty() {
            let batch = std::mem::take(&mut queue);
            for output in batch {
                queue.extend(self.carry_out(output));
            }
        }
    }

    fn carry_out(&mut self, output: Output) -> Vec<Output> {
        let now = self.now;
        match output {
            Output::Prepare { ticket, workspace, begin, allowlist, away_minutes, now: at } => {
                self.prepared += 1;
                let _ = allowlist;
                let space = Space { name: workspace.name.clone(), repo: workspace.repo.clone(), branch: workspace.branch.clone(), away_minutes };
                let result = work::prepare(&begin, space, self.fake.clone(), at);
                self.engine.handle(Input::Prepared { ticket, now, result })
            }
            Output::Type { workspace, terminal, bytes, tickets } => {
                let _ = tickets;
                let result = match &self.type_fails {
                    Some(reason) => Err(reason.clone()),
                    None => {
                        let enter = bytes.last() == Some(&b'\r');
                        let text = String::from_utf8(if enter { bytes[..bytes.len() - 1].to_vec() } else { bytes }).expect("utf-8");
                        self.typed.push(Typed { workspace: workspace.clone(), terminal, text, enter });
                        Ok(())
                    }
                };
                self.engine.handle(Input::Sent { workspace, now, result })
            }
            Output::Spawn { workspace, ticket, automation, name, program, first } => {
                let _ = ticket;
                self.spawned_as.push((name, automation));
                self.spawned.push((workspace.clone(), program, first));
                let result = match &self.spawn_fails {
                    Some(r) => Err(r.clone()),
                    None => Ok(format!("t{}", 100 + self.spawned.len())),
                };
                self.engine.handle(Input::Started { workspace, now, result })
            }
            Output::Notify { workspace, automation, title, text, bad } => {
                let _ = (automation, bad);
                self.notified.push((workspace, title, text));
                Vec::new()
            }
            Output::RunShell { ticket, workspace, command } => {
                self.shells.push((workspace.directory.clone(), command));
                self.engine.handle(Input::Shelled { ticket, now, exit: Some(self.shell_exit), output: "ran".into() })
            }
            Output::NeedView { workspace } => {
                let view = self.views.get(&workspace).cloned().unwrap_or_default();
                self.engine.handle(Input::View { workspace, now, view })
            }
            Output::Acted { workspace, name, act, .. } => {
                self.acted.push((workspace, name, act));
                Vec::new()
            }
            Output::Wake(_) | Output::Changed => Vec::new(),
        }
    }

    /// Time passes; the engine is ticked.
    pub fn advance(&mut self, secs: i64) {
        self.now += secs * 1000;
        let out = self.engine.handle(Input::Tick { now: self.now });
        self.run(out);
    }

    pub fn at(&mut self, ms: Ms) {
        self.now = ms;
        let out = self.engine.handle(Input::Tick { now: self.now });
        self.run(out);
    }

    pub fn forge(&mut self, workspace: &Workspace, events: Vec<Event>) {
        self.feed(Input::Forge { workspace: workspace.key.clone(), now: self.now, events });
    }

    /// A full read of the workspace's request, as the watcher gives it (the account is `me`).
    pub fn read(&mut self, workspace: &Workspace, read: Watched) {
        self.feed(Input::Read { workspace: workspace.key.clone(), now: self.now, read: Box::new(read), viewer: Some("me".into()) });
    }

    pub fn last_text(&self) -> Option<&str> {
        self.typed.last().map(|t| t.text.as_str())
    }
}

pub fn forge_event(name: &str, id: &str, data: Value) -> Event {
    Event { id: format!("forge/{name}/{id}"), server: "forge".into(), event: name.into(), time: T0, data }
}

/// A request's reference and number in every forge event's data.
pub fn base(extra: Value) -> Value {
    let mut data = json!({ "request": "!565", "number": 565, "title": "Fix the thing", "branch": "fix", "target": "main", "head": "a1", "forge": "gitlab" });
    if let (Some(m), Some(e)) = (data.as_object_mut(), extra.as_object()) {
        m.extend(e.clone());
    }
    data
}

pub fn failed_event(job: &str, stage: &str, id: &str) -> Event {
    forge_event("checks.failed", id, base(json!({ "jobs": [{ "name": job, "stage": stage }], "job": job, "stage": stage, "count": 1, "clause": format!("check failed: \"{job}\" (stage {stage})") })))
}

/// A request as one read of it shows it: `failing` jobs (name, stage) on the head commit `head`, the comments (id, login) and how many discussions are unresolved.
pub fn watched(head: &str, failing: &[(&str, &str)], comments: &[(&str, &str)], unresolved: Option<u32>) -> Watched {
    use rundr_explain::forge::watch::Remark;
    use rundr_explain::forge::{Check, CheckStatus, RequestDetails, RequestState, Review};
    use rundr_explain::model::Forge;
    Watched {
        details: RequestDetails {
            number: 565,
            forge: Forge::Gitlab,
            host: "gitlab.com".into(),
            url: "https://gitlab.com/acme/widget/-/merge_requests/565".into(),
            state: RequestState::Open,
            title: "Fix the thing".into(),
            description: String::new(),
            description_cut: false,
            author: "me".into(),
            draft: false,
            source_branch: "fix".into(),
            target_branch: "main".into(),
            head_sha: Some(head.into()),
            diff_refs: None,
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            conflicts: false,
            mergeable: Some(true),
            checks: failing.iter().map(|(n, s)| Check { name: (*n).into(), status: CheckStatus::Failing, url: Some(format!("https://gitlab.com/acme/widget/-/jobs/{n}")), external_url: None, duration: None, group: Some((*s).into()) }).collect(),
            checks_more: false,
        },
        review: Review::Pending,
        remarks: comments.iter().map(|(id, login)| Remark { id: (*id).into(), login: (*login).into(), at: None }).collect(),
        unresolved,
        reads: None,
    }
}
