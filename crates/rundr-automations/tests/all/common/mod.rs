//! A fake app around the engine: it carries out what the engine asks (a prepare job, a send, a new agent, a notification, a shell command, a look at the terminals) with fakes, records
//! it, and feeds the answers back, so a test reads "event in, exact text sent". The clock is the test's. The fake terminals answer as herdr-core does: a blocked one is refused first, with `if: "idle"`
//! (an agent that said `idle`) anything but an idle word is refused, and with none (an agent that said `done`: the core has no `if` for it) the text goes in whatever the word is now.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use rundr_automations::deliver::{First, Reach, Spawned, View};
use rundr_automations::engine::{Act, Engine, Input, Output};
use rundr_automations::gate::{Ask, Cause, Why};
use rundr_automations::report::Rest;
use rundr_automations::model::{Delivered, Event, Ms, TurnEnd};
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
    /// What a person answers to the questions a script asks, in order (none left: nobody answers), and the questions asked.
    pub answers: RefCell<std::collections::VecDeque<Result<Value, String>>>,
    pub asked: RefCell<Vec<rundr_automations::asking::Prompt>>,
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

impl rundr_automations::work::Asks for Fake {
    fn ask(&self, prompt: rundr_automations::asking::Prompt) -> Result<Value, String> {
        self.asked.borrow_mut().push(prompt);
        self.answers.borrow_mut().pop_front().unwrap_or_else(|| Err("nobody answered".to_owned()))
    }
}

/// One `terminal.send` the engine asked for.
#[derive(Debug, PartialEq)]
pub struct Typed {
    pub workspace: String,
    pub terminal: String,
    pub text: String,
    /// Who it was sent as (a wait from the same caller follows its turn).
    pub caller: String,
    /// The word the record had when the call was made: `idle` was sent with `if: "idle"`, `done` with none.
    pub at: Rest,
}

/// What a terminal of the fake app is like: the status word the core has for it (`idle` unless a test says), whether its screen asks a question (`question`: a dialog under an `idle` word), or cannot be
/// read (`unreadable`), and what it refuses.
#[derive(Clone, Debug)]
pub struct Term {
    pub word: String,
    pub question: bool,
    pub unreadable: Option<String>,
}

impl Default for Term {
    fn default() -> Term {
        Term { word: "idle".to_owned(), question: false, unreadable: None }
    }
}

impl Term {
    pub fn screen(&self) -> String {
        if self.question {
            "╭──────────────────────────────╮\n│ Do you want to proceed?      │\n│ ❯ 1. Yes                     │\n│   2. No                      │\n╰──────────────────────────────╯".to_owned()
        } else {
            "⏺ Done.\n\n╭──────────────────────────────────────╮\n│ > Try \"fix lint\"                     │\n╰──────────────────────────────────────╯\n  ? for shortcuts".to_owned()
        }
    }
}

pub struct Harness {
    pub engine: Engine,
    pub now: Ms,
    pub dir: TempDir,
    pub fake: Rc<Fake>,
    pub typed: Vec<Typed>,
    /// What the person sent from a held message (workspace, terminal, the text).
    pub held_sent: Vec<(String, String, String)>,
    /// The turns the engine waited for (automation, terminal, caller).
    pub waited: Vec<(String, String, String)>,
    pub notified: Vec<(String, String, String)>,
    pub spawned: Vec<(String, String, Option<String>)>,
    /// The tab name and the automation of each fresh agent started, in the order of `spawned`.
    pub spawned_as: Vec<(String, String)>,
    pub shells: Vec<(String, String)>,
    /// What automations did that the person is shown: a message typed, an agent started, a pause (workspace, automation name, what).
    pub acted: Vec<(String, String, Act)>,
    /// What each workspace's terminals look like to the delivery machine.
    pub views: BTreeMap<String, View>,
    /// A send fails (the call itself, not a refusal) with this reason while it is set.
    pub type_fails: Option<String>,
    /// A held message that is sent is not answered (the core is still waiting for the person's draft).
    pub send_unanswered: bool,
    /// An unattended send is made and its answer never comes (the engine stopped between the call and its commit): the calls made, for the test to read.
    pub lose_sends: Vec<Typed>,
    pub lose_next_send: bool,
    /// How the turn a message started ends, when an automation waits for it.
    pub turn_end: TurnEnd,
    /// What the core said of a fresh agent's first message (none: the program was started alone).
    pub first: First,
    /// The fake terminals by workspace and address (`workspace|terminal`; see [`Harness::term`]); one that is not here is an empty Claude Code.
    pub terms: BTreeMap<String, Term>,
    /// When the engine asked to be woken (the ones within a settle of now are carried out at once, after a look at a screen).
    pub wakes: Vec<Ms>,
    /// A screen was just looked at.
    pub looking: bool,
    pub spawn_fails: Option<String>,
    pub shell_exit: i32,
    pub prepared: usize,
}

pub fn ws(name: &str) -> Workspace {
    let directory = format!("/work/{name}");
    Workspace { key: format!("local:{directory}"), name: name.to_owned(), directory, repo: "rundr".into(), branch: "feat".into(), machine: None, front: true }
}

pub fn agent_view() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], default: Some("t1".into()), ..View::default() }
}

impl Harness {
    pub fn new() -> Harness {
        let dir = tempfile::tempdir_in(std::env::var_os("TMPDIR").unwrap_or_else(|| "/var/tmp".into())).expect("a temp dir");
        let engine = Engine::open(Store::at_home(dir.path()), T0, Some("UTC".into()));
        Harness { engine, now: T0, dir, fake: Rc::new(Fake::default()), typed: Vec::new(), held_sent: Vec::new(), waited: Vec::new(), notified: Vec::new(), spawned: Vec::new(), spawned_as: Vec::new(), shells: Vec::new(), acted: Vec::new(), views: BTreeMap::new(), type_fails: None, send_unanswered: false, lose_sends: Vec::new(), lose_next_send: false, turn_end: TurnEnd { ended: true, reason: "status".into(), status: Some("idle".into()), turn: 1 }, first: First::None, terms: BTreeMap::new(), wakes: Vec::new(), looking: false, spawn_fails: None, shell_exit: 0, prepared: 0 }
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

    /// The fake terminal `terminal` of workspace `w`.
    pub fn term(&mut self, w: &Workspace, terminal: &str) -> &mut Term {
        self.terms.entry(format!("{}|{terminal}", w.key)).or_default()
    }

    pub fn run(&mut self, outputs: Vec<Output>) {
        let mut queue = outputs;
        loop {
            while !queue.is_empty() {
                let batch = std::mem::take(&mut queue);
                for output in batch {
                    queue.extend(self.carry_out(output));
                }
            }
            // The second look at a screen is a settle (under a second) after the first: it is carried out at once, as the app's own poll would, so a test sees the message typed when it
            // asks. Longer waits (a minute, a retry) are for the test to advance.
            if !std::mem::take(&mut self.looking) {
                return;
            }
            let Some(at) = self.wakes.iter().copied().filter(|w| *w > self.now && *w - self.now <= 1_000).min() else { return };
            self.wakes.retain(|w| *w != at);
            self.now = at;
            queue = self.engine.handle(Input::Tick { now: at });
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
            Output::Read { workspace, terminal } => {
                self.looking = true;
                let term = self.terms.entry(format!("{workspace}|{terminal}")).or_default().clone();
                let result = match term.unreadable {
                    Some(why) => Err(why),
                    None => Ok(term.screen()),
                };
                self.engine.handle(Input::Screen { workspace, now, terminal, result })
            }
            Output::Send { workspace, terminal, text, caller, at, .. } if self.lose_next_send => {
                self.lose_sends.push(Typed { workspace, terminal, text, caller, at });
                Vec::new()
            }
            Output::Send { workspace, terminal, text, caller, at, .. } => {
                // The core's own answer: a blocked program is refused first, then (with `if: "idle"`) a status that is not idle, whatever else.
                assert!(!text.chars().any(char::is_control), "a control character was sent: {text:?}");
                let word = self.terms.entry(format!("{workspace}|{terminal}")).or_default().word.clone();
                let result = match (&self.type_fails, word.as_str()) {
                    (Some(reason), _) => Err(Why::new(Cause::Retry, reason.clone())),
                    (None, "blocked") => Err(Why::new(Cause::Asks(Ask::Permission), "Claude Code is blocked")),
                    (None, _) if at == Rest::Done || word == "idle" => {
                        self.typed.push(Typed { workspace: workspace.clone(), terminal, text, caller, at });
                        Ok(Delivered { status: Some(word), started: Some(true), turn: self.typed.len() as u64, changed: false, uncertain: false })
                    }
                    (None, other) => Err(Why::new(Cause::Working, format!("Claude Code is {other}, not idle"))),
                };
                self.engine.handle(Input::Sent { workspace, now, result })
            }
            Output::SendHeld { .. } if self.send_unanswered => Vec::new(),
            Output::ReadHeld { workspace, terminal } => {
                let term = self.terms.entry(format!("{workspace}|{terminal}")).or_default().clone();
                let result = match term.unreadable {
                    Some(why) => Err(why),
                    None => Ok(term.screen()),
                };
                self.engine.handle(Input::HeldScreen { workspace, terminal, now, result })
            }
            Output::DropRecord { .. } | Output::Answered { .. } => Vec::new(),
            Output::SendHeld { workspace, terminal, text, .. } => {
                assert!(!text.chars().any(char::is_control), "a control character was sent: {text:?}");
                let word = self.terms.entry(format!("{workspace}|{terminal}")).or_default().word.clone();
                let result = match word.as_str() {
                    "blocked" => Err(Why::new(Cause::Asks(Ask::Permission), "Claude Code is blocked")),
                    _ => {
                        self.held_sent.push((workspace.clone(), terminal.clone(), text));
                        Ok(Delivered { status: Some(word), started: Some(true), turn: 1, changed: false, uncertain: false })
                    }
                };
                self.engine.handle(Input::HeldSent { workspace, terminal, now, result })
            }
            Output::WaitTurn { workspace, automation, terminal, caller } => {
                self.waited.push((automation.clone(), terminal.clone(), caller));
                self.engine.handle(Input::TurnEnded { workspace, automation, terminal, now, result: Ok(self.turn_end.clone()) })
            }
            Output::Spawn { workspace, ticket, automation, name, program, task, .. } => {
                let _ = ticket;
                self.spawned_as.push((name, automation));
                self.spawned.push((workspace.clone(), program, task));
                let result = match &self.spawn_fails {
                    Some(r) => Err(r.clone()),
                    None => Ok(Spawned { address: format!("t{}", 100 + self.spawned.len()), first: self.first.clone() }),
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
            Output::Wake(at) => {
                self.wakes.push(at);
                Vec::new()
            }
            Output::Changed => Vec::new(),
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

    /// The poller looked at the workspace's branch and found no open request.
    pub fn empty(&mut self, workspace: &Workspace) {
        self.feed(Input::Empty { workspace: workspace.key.clone(), now: self.now });
    }

    pub fn last_text(&self) -> Option<&str> {
        self.typed.last().map(|t| t.text.as_str())
    }

    /// What was last said for a workspace: what was sent, else what is held for the person.
    pub fn said(&self, w: &Workspace) -> Option<String> {
        self.typed.last().filter(|t| t.workspace == w.key).map(|t| t.text.clone()).or_else(|| self.engine.held_in(&w.key).last().map(|h| h.text.clone()))
    }

    /// The messages held for the person in a workspace, as the lists show them: `(terminal, text)`.
    pub fn held(&self, w: &Workspace) -> Vec<(String, String)> {
        self.engine.held_in(&w.key).into_iter().map(|h| (h.terminal, h.text)).collect()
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
