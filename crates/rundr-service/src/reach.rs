//! Reaching the terminals of a workspace without a window: **herdr-core does the sending** (`terminal.send`), and this file is the engine's half of the delivery machine's asks
//! (`rundr_automations::engine::Output`): what the core's record says of each terminal, the call, and its refusals in the words of a row.
//!
//! **Sending** is one call to the core on a worker ([`send_call`]) as `rundr-<ticket>`, never `force`: with `if: "idle"` for an agent that says `idle`, none for one that says `done` (the core has no `if`
//! for it; its answer says whether the agent had changed). The core pastes the text, waits for the person's own draft, refuses a blocked program, and answers with the status the text went in on, whether
//! the agent started working and the turn: the history keeps that. A call that did not come back (the connection to the core was lost while it was made) is **not retried**: the text may have gone in, so
//! the answer is [`Delivered::uncertain`](rundr_automations::model::Delivered), which the engine records as "may have been sent" and never sends again.
//!
//! **When it waits, each reason named**: the connection to the core is down, the core's record does not put the terminal at rest (working, a question, no report at all:
//! [`report::judge`]; `idle` and `done` are at rest), or its screen asks something ([`rundr_automations::screen`], read with `terminal.read`, lines 0, only when the delivery machine is about to send);
//! and the core's own refusals, mapped to the same words ([`refusal`]).

use std::collections::BTreeMap;

use rundr_automations::deliver::{First, Reach, Spawned, View};
use rundr_automations::gate::{Ask, Cause, Why};
use rundr_automations::integration;
use rundr_automations::model::Delivered;
use rundr_automations::report::{self, Rest, Report};
use rundr_core::calls::{CoreError, If, Kind, SendOptions};
use rundr_core::hc::Core;
use serde_json::Value;

use crate::Programs;

/// The label a person puts on the terminal that is a workspace's agent for good ("Always use this agent for this workspace").
pub const MAIN_LABEL: &str = "rundr.main";

/// Whether a terminal's record is a known agent program that never reported a status (so the core does not call it an agent): an agent CLI without the status integration.
pub fn silent_record(record: &Value, known: &[(String, String)]) -> bool {
    record["program"]["agent"] != true && record["program"]["key"].as_str().is_some_and(|key| known.iter().any(|(k, _)| k == key))
}

/// What a person's or an automation's refusal by the core is, in the words of a row: `name` is the program ("Claude Code"). A blocked program, a status that is not idle, a terminal that is gone or
/// away, a core that is too old (the error says to update it) and a call that failed are each a reason.
pub fn refusal(error: &CoreError, name: &str) -> Why {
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

/// One call to `terminal.send` with `only_if` (`if: "idle"` for an automation's message to an agent that says `idle`; none for a person's, and for an agent that says `done`, which the core has no `if`
/// for); never `force`. As `caller`, so a wait from the same caller follows this send's turn. A call that did not come back is not an error to retry: see the module's words.
pub fn send_call(core: &Core, terminal: &str, text: &str, only_if: Option<If>, caller: &str, name: &str) -> Result<Delivered, Why> {
    let options = SendOptions { only_if, caller: Some(caller.to_owned()), ..SendOptions::default() };
    match core.send(terminal, text, &options) {
        Ok(sent) => Ok(Delivered { status: sent.status, started: sent.started, turn: sent.turn, changed: false, uncertain: false }),
        Err(CoreError::Lost(_)) => Ok(Delivered { uncertain: true, ..Delivered::default() }),
        Err(e) => Err(refusal(&e, name)),
    }
}

/// The terminals of one space as the engine knows them: the document's, and the ones the core labels as the space's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub id: String,
    pub terminals: Vec<String>,
}

/// What the engine knows of the core's terminals.
#[derive(Clone, Debug, Default)]
pub struct Records {
    /// The live terminals by address, each shaped the way the window shapes a core record (`status` is the word, `report` the program's own report, `program` what rundr makes of it): see [`crate::Programs::shape`].
    pub live: BTreeMap<String, Value>,
}

fn name_of(record: &Value) -> String {
    record["program"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("agent").to_owned()
}

/// The addresses of every live terminal that is the space's: the document's first (in its order), then those the core labels `herdr.space` with the space's id and the document does not have.
pub fn terminals_of(space: &Space, records: &Records) -> Vec<String> {
    let mut out: Vec<String> = space.terminals.iter().filter(|a| records.live.contains_key(*a)).cloned().collect();
    for (address, record) in &records.live {
        if !out.contains(address) && record.pointer("/labels/herdr.space").and_then(Value::as_str) == Some(space.id.as_str()) {
            out.push(address.clone());
        }
    }
    out
}

/// By which word the core's record puts the agent at rest (`idle` or `done`), or why it does not, with what to do about it where it never reported ([`integration::hint`]).
pub fn ready(record: &Value) -> Result<Rest, Why> {
    let text = |pointer: &str| record.pointer(pointer).and_then(Value::as_str).map(str::to_owned);
    let name = name_of(record);
    let report = Report { name: name.clone(), word: text("/status"), kind: text("/report/kind") };
    report::judge(&report).map_err(|why| {
        if why.cause == Cause::Unknown && report.word.is_none() {
            let key = record["program"]["key"].as_str().unwrap_or_default();
            return why.hinted(Some(integration::hint(key, &name)));
        }
        why
    })
}

/// What the engine sees of a workspace's terminals: every agent and whether it can be sent to now, which one a message goes to when it names none (the one labelled `rundr.main`, else the only
/// one: with several and none chosen nobody is focused to say, so it waits and says so), and how many fresh-agent tabs are open against how many may be. A terminal that runs an agent program but
/// reports no status is listed too, as one that cannot be sent to, so the row says why instead of "no agent terminal". `up`: the connection to the core is there; else every agent is away.
pub fn view(space: &Space, records: &Records, programs: &Programs, up: bool, fresh_cap: Option<usize>) -> View {
    let known = (programs.known)();
    let mut reach = Vec::new();
    let mut default = None;
    let mut candidates = 0;
    for address in terminals_of(space, records) {
        let Some(record) = records.live.get(&address) else { continue };
        let silent = silent_record(record, &known);
        if record["program"]["agent"] != true && !silent {
            continue;
        }
        candidates += 1;
        if record.pointer(&format!("/labels/{MAIN_LABEL}")).and_then(Value::as_str) == Some("1") && default.is_none() {
            default = Some(address.clone());
        }
        let name = name_of(record);
        let ready = if let Some((machine, _)) = address.split_once('/') {
            // The engine has the core of this computer only: a terminal on another machine is the window's to reach.
            Err(Why::new(Cause::Away, format!("not available on {machine}: the automation engine reaches this computer's terminals only")))
        } else if !up {
            Err(Why::new(Cause::Away, "waiting for the connection to herdr-core"))
        } else if silent {
            Err(ready(record).err().unwrap_or_else(|| Why::new(Cause::Unknown, format!("{name} has not reported a status, so rundr cannot tell that it is at its input line"))))
        } else {
            ready(record)
        };
        reach.push(Reach { address, name, ready });
    }
    if default.is_none() && candidates == 1 {
        default = reach.first().map(|r| r.address.clone());
    }
    let fresh_open = records
        .live
        .values()
        .filter(|r| r["state"] == "live" && r.pointer("/labels/rundr.automation").and_then(Value::as_str).is_some_and(|a| !a.is_empty()) && r.pointer("/labels/herdr.space").and_then(Value::as_str) == Some(space.id.as_str()))
        .count();
    let turns = reach.iter().filter_map(|r| records.live.get(&r.address).and_then(|rec| rec["turn"].as_u64()).map(|t| (r.address.clone(), t))).collect();
    View { agents: reach, default, fresh_open, fresh_cap, turns }
}

/// What a fresh agent's start made of its first message, from the core's answer (`first_message`), for a run through a template; none for a program started alone.
pub fn first_of(template: bool, task: bool, first: Option<rundr_core::calls::FirstMessage>) -> First {
    match (template, task, first) {
        (true, true, Some(m)) if m.sent => First::Sent(Delivered { status: None, started: m.started, turn: m.turn.unwrap_or(0), changed: false, uncertain: false }),
        (true, true, Some(m)) => First::NotSent(m.reason.unwrap_or_default()),
        (true, true, None) => First::NotSent("the core said nothing of its first message".to_owned()),
        _ => First::None,
    }
}

/// The answer of a start, for the engine.
pub fn spawned(address: String, first: First) -> Spawned {
    Spawned { address, first }
}
