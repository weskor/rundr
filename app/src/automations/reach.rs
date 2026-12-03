//! Reaching the terminals of a workspace for Automations, whether or not the window shows them: **herdr-core does the sending** (`terminal.send`), and this file is the window's half of the engine's
//! asks (`rundr_automations::engine::Output`).
//!
//! **Sending** is one call to the core on a worker ([`core_send`]) as `rundr-<ticket>`, never `force`: with `if: "idle"` for an agent that says `idle`, with none for one that says `done` (the core has no `if`
//! for it; its answer says whether the agent had changed). The core pastes the text, waits for the person's own draft, refuses a blocked program, and answers with the status the text went in on, whether
//! the agent started working and the turn: the history keeps that. The window does not attach, resize or focus: a workspace that is not in front is reached like the one that is. A person's Send of a held
//! message is the same call without `if` ([`Rundr::auto_send_held`]); wait mode types nothing.
//!
//! **When it waits, each reason named** ([`Rundr::auto_ready`] for the engine's `View`, [`Rundr::auto_read`] for the screen): the terminal's machine is not connected, the core is not, the record does
//! not put it at rest (working, a question, no report at all: [`report::judge`]; `idle` and `done` are at rest), or its screen asks something ([`rundr_automations::screen`]); and the core's own
//! refusals, mapped to the same words ([`refusal`]). The screen is read with `terminal.read` (lines 0: it touches nothing).
//!
//! **A fresh agent** is a new tab named after the automation, started by the core on a worker ([`Rundr::auto_spawn`]): `terminal.run` with the program's template and the task where the core has one (it
//! sends the first message once the agent is ready), else the program's own command; labelled `rundr.automation=<id>`, added without selecting it, in the workspace in front or not.

use std::collections::VecDeque;

use rundr_automations::ask::Agent;
use rundr_automations::deliver::{First, Reach, Spawned, View};
use rundr_automations::engine::Input;
use rundr_automations::gate::{Ask, Cause, Why};
use rundr_automations::integration;
use rundr_automations::model::{Delivered, TurnEnd};
use rundr_automations::report::{self, Report, Rest};
use rundr_core::calls::{CoreError, If, Kind, SendOptions, Start, WaitOptions};
use rundr_core::hc::Core;
use rundr_core::model::Tab;
use serde_json::{Value, json};

use crate::state::Rundr;
use crate::{launch, programs};

/// The label a person puts on the terminal that is a workspace's agent for good ("Always use this agent for this workspace").
pub const MAIN_LABEL: &str = "rundr.main";

/// Whether a terminal's record is a known agent program that never reported a status (so the core does not call it an agent): an agent CLI without the status integration.
pub(crate) fn silent_record(record: &Value) -> bool {
    let known = programs::startable();
    record["program"]["agent"] != true && record["program"]["key"].as_str().is_some_and(|key| known.iter().any(|(k, _)| k == key))
}

/// What a person's or an automation's refusal by the core is, in the words of a row: `name` is the program ("Claude Code"). A blocked program, a status that is not idle, a terminal that is gone or
/// away, a core that is too old (the error says to update it) and a call that failed are each a reason; none is retried here.
pub(crate) fn refusal(error: &CoreError, name: &str) -> Why {
    match error {
        CoreError::Missing { .. } => Why::new(Cause::Away, error.to_string()),
        CoreError::Lost(why) => Why::new(Cause::Retry, why.clone()),
        CoreError::Refused { kind, message, .. } => match kind {
            Kind::Blocked => {
                let ask = match message.rsplit_once('(').map(|(_, k)| k.trim_end_matches(')')) {
                    Some("permission") => Ask::Permission,
                    Some("question") => Ask::Question,
                    Some("auth") => Ask::SignIn,
                    _ => Ask::Answer,
                };
                let word = report::judge(&Report { name: name.to_owned(), word: Some("blocked".into()), kind: Some(match ask { Ask::Permission => "permission", Ask::Question => "question", Ask::SignIn => "auth", _ => "" }.into()) }).err();
                word.unwrap_or_else(|| Why::new(Cause::Asks(Ask::Answer), format!("{name} is blocked")))
            }
            // "t1 is working, not idle" / "t1 is silent, not idle": the core's word, in the words the rows have for it.
            Kind::StatusMismatch => {
                let word = message.split_once(" is ").and_then(|(_, rest)| rest.split_once(", not")).map(|(w, _)| w.trim().to_owned());
                match word.as_deref() {
                    Some("silent") => Why::new(Cause::Unknown, format!("{name} has not reported a status, so rundr cannot tell that it is at its input line")),
                    Some("working") => Why::new(Cause::Working, format!("{name} is working")),
                    Some(other) => Why::new(Cause::Working, format!("{name} is {other}, not idle")),
                    None => Why::new(Cause::Working, message.clone()),
                }
            }
            Kind::NotFound | Kind::Finished | Kind::MachineUnknown => Why::new(Cause::Away, format!("the terminal is gone: {message}")),
            Kind::Unavailable => Why::new(Cause::Away, message.clone()),
            _ => Why::new(Cause::Retry, error.to_string()),
        },
    }
}

/// One call to `terminal.send` with `only_if` (`if: "idle"` for an automation's message to an agent that says `idle`; none for a person's, and for an agent that says `done`, which the core has no `if` for); never
/// `force`. As `caller`, so a wait from the same caller follows this send's turn.
pub(crate) fn core_send(core: &Core, terminal: &str, text: &str, only_if: Option<If>, caller: &str, name: &str) -> Result<Delivered, Why> {
    let options = SendOptions { only_if, caller: Some(caller.to_owned()), ..SendOptions::default() };
    match core.send(terminal, text, &options) {
        Ok(sent) => Ok(Delivered { status: sent.status, started: sent.started, turn: sent.turn, changed: false }),
        Err(e) => Err(refusal(&e, name)),
    }
}

impl Rundr {
    /// Why the machine of `address` cannot be sent to now, in the words the app has for it: the machine's list entry, and the connection's own error where its layout cannot be read.
    fn auto_machine_why(&self, machine: &str) -> Option<String> {
        let listed = self.machines.iter().find(|m| m["name"] == machine).and_then(|m| m["state"].as_str()).filter(|s| *s != "connected").map(str::to_owned);
        match (self.require_document(Some(machine)), listed) {
            (Err(why), _) => Some(format!("not available on {machine}: {why}")),
            (Ok(()), Some(state)) => Some(format!("not available on {machine}: it is {state}")),
            (Ok(()), None) => None,
        }
    }

    /// What the core's record says of `a`: the program's word and the kind of a block.
    pub(crate) fn auto_report(&self, a: &Agent) -> Report {
        let record = self.live.get(&a.address);
        let text = |pointer: &str| record.and_then(|r| r.pointer(pointer)).and_then(Value::as_str).map(str::to_owned);
        Report { name: a.name.clone(), word: text("/status"), kind: text("/report/kind") }
    }

    /// By which word the core's record puts `a` at rest (`idle` or `done`), or why it does not, with what to do about it where it never reported: [`report::judge`], and for a program that has not said
    /// anything, the one sentence of [`integration::hint`] (rundr has no installer; where a setting exists it is named).
    pub(crate) fn auto_report_ready(&self, a: &Agent) -> Result<Rest, Why> {
        let report = self.auto_report(a);
        report::judge(&report).map_err(|why| {
            if why.cause == Cause::Unknown && report.word.is_none() {
                let key = self.live.get(&a.address).and_then(|r| r["program"]["key"].as_str()).unwrap_or_default();
                return why.hinted(Some(integration::hint(key, &a.name)));
            }
            why
        })
    }

    /// Why `a` cannot be reached at all now: its machine is not connected, or there is no core.
    pub(crate) fn auto_unreachable(&self, a: &Agent) -> Option<Why> {
        if let Some((machine, _)) = a.address.split_once('/')
            && let Some(why) = self.auto_machine_why(machine)
        {
            return Some(Why::new(Cause::Away, why));
        }
        if self.core.is_none() && !crate::scenes::seams_allowed() {
            return Some(Why::new(Cause::Away, "waiting for the connection to the core"));
        }
        None
    }

    /// Whether `a` can be sent to by an automation now, and by which word it is at rest, or why not: [`Rundr::auto_unreachable`], or the core's record does not put it at rest
    /// ([`Rundr::auto_report_ready`]). The screen is the one other check, made by the delivery machine just before it sends.
    pub(crate) fn auto_ready(&self, a: &Agent) -> Result<Rest, Why> {
        match self.auto_unreachable(a) {
            Some(why) => Err(why),
            None => self.auto_report_ready(a),
        }
    }

    /// How many tabs automations started for a fresh agent are still open in the space, from the core's own records (the label `rundr.automation` and a terminal that still lives).
    pub(super) fn auto_fresh_open(&self, space: &str) -> usize {
        let on = self.machine_of(space);
        let label = rundr_core::mirror::local(space, on.as_deref());
        self.live
            .values()
            .filter(|r| r["state"] == "live" && r.pointer("/labels/rundr.automation").and_then(Value::as_str).is_some_and(|a| !a.is_empty()) && r.pointer("/labels/herdr.space").and_then(Value::as_str) == Some(label))
            .count()
    }

    /// The agent terminals of `space` whose core record carries the label [`MAIN_LABEL`] ("Always use this agent for this workspace"). A label on a terminal that is gone is not here: it falls back to asking.
    pub(crate) fn main_agent(&self, space: &str) -> Option<Agent> {
        self.ask_agents(space).into_iter().find(|a| a.main)
    }

    /// What the engine sees of a workspace's terminals: every agent and whether it can be sent to now, which one a message goes to when it names none (the one labelled `rundr.main`, else the focused
    /// one, else the only one), and how many fresh-agent tabs are open against how many may be. A terminal that runs an agent program but reports no status (an agent CLI without the status
    /// integration) is listed too, as one that cannot be sent to, so the row says why instead of "no agent terminal".
    pub(super) fn auto_view(&self, space: &str) -> View {
        let agents = self.ask_agents(space);
        let silent = self.auto_silent(space);
        let focused = self.model.space(space).and_then(|sp| sp.active_tab()).and_then(|tab| tab.focused_pane());
        let all: Vec<&Agent> = agents.iter().chain(&silent).collect();
        let default = self
            .main_agent(space)
            .map(|a| a.address)
            .or_else(|| all.iter().find(|a| focused.as_deref().is_some_and(|p| self.pane_key(p) == a.key)).map(|a| a.address.clone()))
            .or_else(|| (all.len() == 1).then(|| all[0].address.clone()));
        let mut reach: Vec<Reach> = agents.iter().map(|a| Reach { address: a.address.clone(), name: a.name.clone(), ready: self.auto_ready(a) }).collect();
        reach.extend(silent.iter().map(|a| Reach {
            address: a.address.clone(),
            name: a.name.clone(),
            ready: Err(self.auto_report_ready(a).err().unwrap_or_else(|| Why::new(Cause::Unknown, format!("{} has not reported a status, so rundr cannot tell that it is at its input line", a.name)))),
        }));
        let cap = self.automations.as_ref().map(|a| a.engine.settings().fresh_tabs_max);
        View { agents: reach, default, fresh_open: self.auto_fresh_open(space), fresh_cap: cap }
    }

    /// The terminal a message waiting in `workspace` waits for, as far as the window can tell: the one a message with no named terminal goes to, else the first that cannot be sent to, else the first agent.
    pub(crate) fn auto_waiting_terminal(&self, workspace: &str) -> Option<String> {
        let view = self.auto_view(&self.auto_space(workspace)?);
        view.default.clone().or_else(|| view.agents.iter().find(|r| r.ready.is_err()).or(view.agents.first()).map(|r| r.address.clone()))
    }

    /// The terminals of `space` that run a known agent program and have never reported a status: not agents as far as the window can tell (`ask_agents` lists the ones that did).
    fn auto_silent(&self, space: &str) -> Vec<Agent> {
        self.ask_agents_where(space, silent_record)
    }

    /// The name of the program in terminal `address`, for the words of a reason.
    fn program_name(&self, address: &str) -> String {
        self.live.get(address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned()
    }

    /// Reads the visible screen of `terminal` of the workspace, read-only (`terminal.read`, lines 0), and answers the engine with it. A scene or a test with no core reads the window's own copy.
    pub(super) fn auto_read(&mut self, workspace: String, terminal: String, queue: &mut VecDeque<Input>) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let Some(core) = self.core.clone() else {
            let space = self.auto_space(&workspace);
            let key = space.as_deref().and_then(|s| self.ask_agents(s).into_iter().chain(self.auto_silent(s)).find(|a| a.address == terminal)).map(|a| a.key);
            let result = key.and_then(|k| self.terms.get(&k)).map(|slot| slot.term.snapshot().lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")).ok_or_else(|| "the window has no copy of its screen".to_owned());
            queue.push_back(Input::Screen { workspace, now, terminal, result });
            return;
        };
        self.auto_work("rundr-automation-read", move || {
            let result = core.read(&terminal, 0).map(|r| r.text).map_err(|e| e.to_string());
            Box::new(move |now| Input::Screen { workspace, now, terminal, result })
        });
    }

    /// Sends `text` to `terminal` for an automation (as `caller`, never `force`; with `if: "idle"` where the agent says `idle`, and with none where it says `done`: the core has no `if` for it, and the
    /// engine reads what it answers) and answers the engine with how it went.
    pub(super) fn auto_send(&mut self, workspace: String, terminal: String, text: String, caller: String, at: Rest, queue: &mut VecDeque<Input>) {
        let only_if = match at {
            Rest::Idle => Some(If::Idle),
            Rest::Done => None,
        };
        let name = self.program_name(&terminal);
        let now = rundr_feature_automations_ui::autos_now(self);
        let Some(core) = self.core.clone() else {
            let result = self.scene_send(&terminal, &text, only_if);
            queue.push_back(Input::Sent { workspace, now, result });
            return;
        };
        self.auto_work("rundr-automation-send", move || {
            let result = core_send(&core, &terminal, &text, only_if, &caller, &name);
            Box::new(move |now| Input::Sent { workspace, now, result })
        });
    }

    /// Sends what the person chose to send of the messages held for `terminal` (no `if`, never `force`) and answers the engine with how it went.
    pub(super) fn auto_send_held(&mut self, workspace: String, terminal: String, text: String, queue: &mut VecDeque<Input>) {
        let name = self.program_name(&terminal);
        let now = rundr_feature_automations_ui::autos_now(self);
        let Some(core) = self.core.clone() else {
            let result = self.scene_send(&terminal, &text, None);
            queue.push_back(Input::HeldSent { workspace, terminal, now, result });
            return;
        };
        self.auto_work("rundr-automation-send-held", move || {
            let result = core_send(&core, &terminal, &text, None, "rundr", &name);
            Box::new(move |now| Input::HeldSent { workspace, terminal, now, result })
        });
    }

    /// Waits for the turn the message sent as `caller` started to end (`terminal.wait`), and answers the engine with how it ended: the fact, with no retry.
    pub(super) fn auto_wait_turn(&mut self, workspace: String, automation: String, terminal: String, caller: String, queue: &mut VecDeque<Input>) {
        let Some(core) = self.core.clone() else {
            let now = rundr_feature_automations_ui::autos_now(self);
            queue.push_back(Input::TurnEnded { workspace, automation, terminal, now, result: Err("there is no core to wait on".to_owned()) });
            return;
        };
        self.auto_work("rundr-automation-wait", move || {
            let result = core.wait(&terminal, &WaitOptions { timeout: Some(1800.0), caller: Some(caller), ..WaitOptions::default() }).map(|w| TurnEnd { ended: w.ended, reason: w.reason, status: w.status, turn: w.turn }).map_err(|e| e.to_string());
            Box::new(move |now| Input::TurnEnded { workspace, automation, terminal, now, result })
        });
    }

    /// What a scene or a test with no core does for a send: it answers as the core would from the terminal's record (a blocked program is refused, with `if` a word that is not `idle` is), and the
    /// agent standing in behind the terminal shows what was sent (`scenes::agent`).
    pub(crate) fn scene_send(&mut self, terminal: &str, text: &str, only_if: Option<If>) -> Result<Delivered, Why> {
        let only_if_idle = only_if == Some(If::Idle);
        let name = self.program_name(terminal);
        let word = self.live.get(terminal).and_then(|r| r["status"].as_str()).map(str::to_owned);
        let refused = |kind: Kind, message: String| refusal(&CoreError::Refused { kind, message, hint: None }, &name);
        match word.as_deref() {
            Some("blocked") => {
                let kind = self.live.get(terminal).and_then(|r| r.pointer("/report/kind")).and_then(Value::as_str).filter(|k| !k.is_empty());
                return Err(refused(Kind::Blocked, kind.map_or_else(|| format!("{terminal} is blocked"), |k| format!("{terminal} is blocked ({k})"))));
            }
            Some(w) if only_if_idle && w != "idle" => return Err(refused(Kind::StatusMismatch, format!("{terminal} is {w}, not idle"))),
            None if only_if_idle => return Err(refused(Kind::StatusMismatch, format!("{terminal} is silent, not idle"))),
            _ => {}
        }
        let key = self.terms.iter().find(|(_, t)| t.address == terminal).map(|(k, _)| k.clone());
        let bytes = [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~", b"\r"].concat();
        if let Some(key) = key {
            crate::scenes::agent::echo(self, &key, &bytes);
        }
        let space = self.model.pane_of(terminal).and_then(|p| self.model.space_of(&p)).map(|sp| sp.id.clone()).unwrap_or_default();
        let turn = self.delivery.sent.sent(&space, text.to_owned());
        Ok(Delivered { status: word, started: Some(true), turn, changed: false })
    }

    /// Starts a fresh agent of `program` for the automation in a new tab of the space (named after it) and answers the engine with its terminal's address and what became of its first message. The core
    /// is asked on a worker (a template run waits for the agent to be ready); the tab is added without being selected, and the space is not brought to the front, whichever it is.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn auto_spawn(&mut self, workspace: String, automation: String, name: String, program: String, task: Option<String>, tell_parent: bool, queue: &mut VecDeque<Input>) {
        let now = rundr_feature_automations_ui::autos_now(self);
        let fail = |queue: &mut VecDeque<Input>, workspace: String, why: String| queue.push_back(Input::Started { workspace, now, result: Err(why) });
        let Some(space) = self.auto_space(&workspace) else { return fail(queue, workspace, "the workspace went away".to_owned()) };
        let Some(argv) = programs::run_argv(&program) else { return fail(queue, workspace, format!("{program:?} is not an agent rundr knows how to start")) };
        let folder = self.folder_for(&space);
        let on = self.machine_of(&space);
        if let Err(why) = self.require_document(on.as_deref()) {
            return fail(queue, workspace, format!("cannot start a terminal: {why}"));
        }
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        // A scene has no core: its new terminals are names only.
        let Some(core) = self.core.clone() else {
            let result = self.spawn_with(Some(argv), folder, &space, &ctx, on.as_deref(), json!({ "rundr.automation": automation })).map(|address| Spawned { address, first: First::None });
            if let Ok(spawned) = &result {
                self.auto_add_tab(&space, &ctx, &pane, &name, &spawned.address);
            }
            queue.push_back(Input::Started { workspace, now, result });
            return;
        };
        let template = self.delivery.templates.iter().find(|t| t.error.is_none() && t.name.eq_ignore_ascii_case(&program)).map(|t| t.name.clone());
        let parent = tell_parent.then(|| self.main_agent(&space).map(|a| a.address).or_else(|| self.auto_view(&space).default)).flatten();
        let labels = [
            ("herdr.space".to_owned(), rundr_core::mirror::local(&space, on.as_deref()).to_owned()),
            ("herdr.tab".to_owned(), rundr_core::mirror::local(&ctx, on.as_deref()).to_owned()),
            ("rundr.automation".to_owned(), automation.clone()),
        ]
        .into();
        let start = Start { cwd: Some(folder).filter(|c| !c.is_empty()), labels, on: on.clone(), no_notify: !tell_parent, parent, ..Start::default() };
        let run_argv = launch::agent_argv(Some(argv), None, on.as_deref());
        let Some((results, tabs)) = self.automations.as_ref().map(|a| (a.results.clone(), a.tabs.clone())) else { return };
        self.host.spawn("rundr-automation-spawn", move |host: crate::state::Host| {
            let started = match (&template, &task) {
                (Some(t), Some(task)) => core.run_template(t, task, start.clone()),
                _ => core.start(&Start { argv: run_argv.clone().unwrap_or_default(), ..start.clone() }),
            };
            let result = started.map_err(|e| e.to_string()).map(|s| {
                let first = match (&template, &task, s.first_message) {
                    (Some(_), Some(_), Some(m)) if m.sent => First::Sent(Delivered { status: None, started: m.started, turn: m.turn.unwrap_or(0), changed: false }),
                    (Some(_), Some(_), Some(m)) => First::NotSent(m.reason.unwrap_or_default()),
                    (Some(_), Some(_), None) => First::NotSent("the core said nothing of its first message".to_owned()),
                    _ => First::None,
                };
                Spawned { address: s.address, first }
            });
            // The tab is the window's: added on its own thread at the next poll, before the engine hears that the agent started.
            if let Ok(spawned) = &result {
                let _ = tabs.send((space, ctx, pane, name, spawned.address.clone()));
            }
            let _ = results.send(Box::new(move |now| Input::Started { workspace, now, result }));
            host.post(|s: &mut Rundr, _tx: &mut rune::Tx| {
                s.poll_automations();
            });
        });
    }

    /// Adds the tab of a fresh agent without selecting it: where it is, the space's active tab is as it was. The core's own listing may have adopted the terminal first (it carries the space's labels):
    /// then it is only named.
    pub(crate) fn auto_add_tab(&mut self, space: &str, ctx: &str, pane: &str, name: &str, address: &str) {
        if let Some(existing) = self.model.pane_of(address) {
            if let Some(id) = self.model.tab_of(&existing).map(|t| t.id.clone())
                && let Some(tab) = self.model.tab_mut(&id)
            {
                tab.name = name.to_owned();
            }
            return;
        }
        let keep = self.model.space(space).and_then(|p| p.active.clone());
        self.model.add_tab(space, Tab::new(ctx, name, pane, address));
        if let Some(p) = self.model.space_mut(space) {
            p.active = keep;
        }
    }
}

impl Rundr {
    /// "Always use this agent for this workspace": `agent` gets the core label [`MAIN_LABEL`]`=1` (`terminal.label`) and loses it from the workspace's other terminals. From then on a send or an
    /// automation for the workspace goes to it without asking ([`Rundr::main_agent`], [`rundr_automations::ask::choose`]). A label on a terminal that is gone is not found: the picker asks again.
    pub fn set_main_agent(&mut self, space: &str, agent: &Agent) {
        let others: Vec<String> = self.ask_agents(space).into_iter().filter(|a| a.main && a.address != agent.address).map(|a| a.address).collect();
        for address in others.iter().chain([&agent.address]) {
            // The record carries it at once; the core's next listing says the same.
            let on = *address == agent.address;
            if let Some(labels) = self.live.get_mut(address).and_then(|r| r.get_mut("labels")).and_then(Value::as_object_mut) {
                if on { labels.insert(MAIN_LABEL.to_owned(), json!("1")); } else { labels.remove(MAIN_LABEL); }
            } else if on && let Some(record) = self.live.get_mut(address).and_then(Value::as_object_mut) {
                record.insert("labels".to_owned(), json!({ MAIN_LABEL: "1" }));
            }
        }
        let Some(core) = self.core.clone() else { return };
        let target = agent.address.clone();
        self.host.spawn("rundr-main-agent", move |_host| {
            for address in &others {
                let _ = core.label(address, &[(MAIN_LABEL, "")]);
            }
            let _ = core.label(&target, &[(MAIN_LABEL, "1")]);
        });
    }
}
