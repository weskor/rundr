//! What the window keeps of reaching a workspace's terminals: **a person's own send** (the Ask picker, "Send review", Rewind's Send: one call to herdr-core's `terminal.send`, never `force`) and
//! the words of why a terminal cannot be reached now. Automations are not sent from here: the engine (`rundr-service`) reaches the terminals, whether or not this window is open.
//!
//! A scene or a test with no core stands in for the core's `terminal.send` ([`Rundr::scene_send`]).

use rundr_automations::ask::Agent;
use rundr_automations::gate::{Cause, Why};
use rundr_automations::integration;
use rundr_automations::model::Delivered;
use rundr_automations::report::{self, Report, Rest};
use rundr_core::calls::{CoreError, If, Kind, SendOptions};
use rundr_core::hc::Core;
use serde_json::{Value, json};

use crate::programs;
use crate::state::Rundr;

pub use rundr_service::reach::MAIN_LABEL;

/// Whether a terminal's record is a known agent program that never reported a status (so the core does not call it an agent): an agent CLI without the status integration.
pub(crate) fn silent_record(record: &Value) -> bool {
    rundr_service::reach::silent_record(record, &programs::startable())
}

/// One call to `terminal.send` with `only_if`; never `force`. A person's own send: a call that did not come back is a failure the person is told of, not a send that may have happened.
pub(crate) fn core_send(core: &Core, terminal: &str, text: &str, only_if: Option<If>, caller: &str, name: &str) -> Result<Delivered, Why> {
    let options = SendOptions { only_if, caller: Some(caller.to_owned()), ..SendOptions::default() };
    match core.send(terminal, text, &options) {
        Ok(sent) => Ok(Delivered { status: sent.status, started: sent.started, turn: sent.turn, changed: false, uncertain: false }),
        Err(e) => Err(rundr_service::reach::refusal(&e, name)),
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

    /// The terminal a message waiting in `workspace` waits for, as far as the window can tell: the one a message with no named terminal goes to (the one labelled `rundr.main`, else the focused one,
    /// else the only one), else the first that cannot be sent to, else the first agent.
    pub(crate) fn auto_waiting_terminal(&self, workspace: &str) -> Option<String> {
        let space = self.auto_space(workspace)?;
        let agents = self.ask_agents(&space);
        let focused = self.model.space(&space).and_then(|sp| sp.active_tab()).and_then(|tab| tab.focused_pane());
        let default = agents.iter().find(|a| a.main).or_else(|| agents.iter().find(|a| focused.as_deref().is_some_and(|p| self.pane_key(p) == a.key))).or_else(|| (agents.len() == 1).then(|| &agents[0]));
        if let Some(a) = default {
            return Some(a.address.clone());
        }
        agents.iter().find(|a| self.auto_report_ready(a).is_err()).or(agents.first()).map(|a| a.address.clone())
    }

    /// The name of the program in terminal `address`, for the words of a reason.
    fn program_name(&self, address: &str) -> String {
        self.live.get(address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned()
    }

    /// What a scene or a test with no core does for a send: it answers as the core would from the terminal's record (a blocked program is refused, with `if` a word that is not `idle` is), and the
    /// agent standing in behind the terminal shows what was sent (`scenes::agent`).
    pub(crate) fn scene_send(&mut self, terminal: &str, text: &str, only_if: Option<If>) -> Result<Delivered, Why> {
        let only_if_idle = only_if == Some(If::Idle);
        let name = self.program_name(terminal);
        let word = self.live.get(terminal).and_then(|r| r["status"].as_str()).map(str::to_owned);
        let refused = |kind: Kind, message: String| rundr_service::reach::refusal(&CoreError::Refused { kind, message, hint: None }, &name);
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
        Ok(Delivered { status: word, started: Some(true), turn, changed: false, uncertain: false })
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
