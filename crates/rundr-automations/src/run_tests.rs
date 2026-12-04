//! The run machine: every state against every event, then the rules that tell a story (failure pauses, undeliverable pauses and keeps the event, quiet runs, shell).

use serde_json::json;

use crate::deliver::Dest;
use crate::gate::{Cause, Why};
use rundr_testkit::machine_table::{self, Spec, outcome};
use crate::model::{Action, Event as Auto, Mode, Outcome, Target};
use crate::run::{Begin, Effect, Event, Fail, Outgoing, Plan, Prepared, State, step};

const MIN: i64 = 60_000;

fn begin(action: Action, failures: u32) -> Begin {
    Begin {
        id: "aut_1".into(),
        name: "watch".into(),
        event: Some(Auto { id: "ev1".into(), server: "forge".into(), event: "checks.failed".into(), time: 0, data: json!({}) }),
        slot: None,
        late: false,
        action,
        mode: Mode::Hold,
        to: None,
        creator: Some("t3".into()),
        state: None,
        runs: 0,
        failures,
        shell: Ok(()),
        wait_turn: false,
        tell_parent: false,
        by: Default::default(),
    }
}

fn prompt() -> Action {
    Action::Prompt { prompt: "go".into(), to: None }
}

fn code() -> Action {
    Action::Code { code: "return".into(), args: None, to: None }
}

fn shell() -> Action {
    Action::Shell { command: "make".into() }
}

fn plan() -> Plan {
    Plan { state: Some(json!(1)), done: false, logs: None, text: "typed".into() }
}

fn label(state: &State) -> String {
    match state {
        State::Idle => "Idle".into(),
        State::Preparing { ticket, begin } => format!("Preparing({ticket}{})", if begin.failures > 0 { format!(", {} failed", begin.failures) } else { String::new() }),
        State::Asking { ticket, .. } => format!("Asking({ticket})"),
        State::Delivering { ticket, why, .. } => format!("Delivering({ticket}{})", why.as_ref().map(|w| format!(", {}", w.words)).unwrap_or_default()),
        State::Shelling { ticket, .. } => format!("Shelling({ticket})"),
    }
}

fn dest(d: &Dest) -> String {
    match d {
        Dest::Agent { preferred, strict } => format!("agent {}{}", preferred.clone().unwrap_or_else(|| "own".into()), if *strict { "!" } else { "" }),
        Dest::Fresh { program, .. } => format!("fresh {program}"),
        Dest::Notify { .. } => "notify".into(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Prepare { ticket, .. } => format!("Prepare({ticket})"),
        Effect::Offer { ticket, enter, dest: d, .. } => format!("Offer({ticket}, {}{})", dest(d), if *enter { ", enter" } else { "" }),
        Effect::Withdraw { ticket } => format!("Withdraw({ticket})"),
        Effect::RunShell { ticket, .. } => format!("RunShell({ticket})"),
        Effect::Commit(c) => format!("Commit({}, {}{}{})", c.key, c.outcome.word(), if c.done { ", done" } else { "" }, if c.state.is_some() { ", state" } else { "" }),
        Effect::Record { record, failed } => format!("Record({}, {}{})", record.key, record.outcome.word(), if *failed { ", failed" } else { "" }),
        Effect::Pause { reason, keep } => format!("Pause({}{})", reason, if *keep { ", keep" } else { "" }),
        Effect::Note(n) => format!("Note({n})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Preparing { .. } => "Preparing",
        State::Asking { .. } => "Asking",
        State::Delivering { .. } => "Delivering",
        State::Shelling { .. } => "Shelling",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Begin { .. } => "Begin",
        Event::Prepared { .. } => "Prepared",
        Event::Accepted { .. } => "Accepted",
        Event::Waiting { .. } => "Waiting",
        Event::Shelled { .. } => "Shelled",
        Event::Tick { .. } => "Tick",
        Event::Cancel => "Cancel",
        Event::Asked { .. } => "Asked",
        Event::Answered { .. } => "Answered",
        Event::Skipped { .. } => "Skipped",
    }
}

fn sends() -> Prepared {
    Prepared { send: Some(Outgoing { text: "fix it".into(), clause: None, subagent: None }), state: Some(json!(1)), done: false, logs: None }
}

fn quiet() -> Prepared {
    Prepared { send: None, state: Some(json!(2)), done: true, logs: None }
}

#[test]
fn every_state_meets_every_event() {
    let preparing = |failures| State::Preparing { begin: begin(code(), failures), ticket: 1 };
    let delivering = |why: Option<&str>| State::Delivering { begin: begin(prompt(), 0), ticket: 1, plan: plan(), since: 1000, why: why.map(|w| Why::new(Cause::Gap, w)) };
    let states = vec![
        ("idle", State::Idle),
        ("preparing", preparing(0)),
        ("preparing-third-failure", preparing(2)),
        ("asking", State::Asking { begin: begin(code(), 0), ticket: 1, title: "Which range?".into() }),
        ("delivering", delivering(None)),
        ("delivering-waiting", delivering(Some("sent less than a minute ago"))),
        ("shelling", State::Shelling { begin: begin(shell(), 0), ticket: 1 }),
    ];
    let events = vec![
        ("begin-prompt", Event::Begin { begin: Box::new(begin(prompt(), 0)), ticket: 1, now: 1000 }),
        ("begin-code", Event::Begin { begin: Box::new(begin(code(), 0)), ticket: 1, now: 1000 }),
        ("begin-shell", Event::Begin { begin: Box::new(begin(shell(), 0)), ticket: 1, now: 1000 }),
        ("begin-shell-off", Event::Begin { begin: Box::new(Begin { shell: Err("shell actions are off".into()), ..begin(shell(), 0) }), ticket: 1, now: 1000 }),
        ("begin-notify", Event::Begin { begin: Box::new(Begin { to: Some(Target::Notify { notify: true }), ..begin(prompt(), 0) }), ticket: 1, now: 1000 }),
        ("prepared-send", Event::Prepared { ticket: 1, now: 2000, result: Ok(sends()) }),
        ("prepared-quiet", Event::Prepared { ticket: 1, now: 2000, result: Ok(quiet()) }),
        ("prepared-skip", Event::Prepared { ticket: 1, now: 2000, result: Err(Fail::Skip { words: "Event prompt exceeds 32 KiB".into() }) }),
        ("prepared-fail", Event::Prepared { ticket: 1, now: 2000, result: Err(Fail::Failed { words: "Error: bad\n at x".into() }) }),
        ("prepared-other-ticket", Event::Prepared { ticket: 9, now: 2000, result: Ok(sends()) }),
        ("accepted", Event::Accepted { ticket: 1, now: 3000, summary: "Sent".into(), delivered: None, held: false }),
        ("waiting", Event::Waiting { ticket: 1, why: Why::new(Cause::Gap, "sent less than a minute ago") }),
        ("waiting-new", Event::Waiting { ticket: 1, why: Why::new(Cause::Away, "waiting for alpha to be in front") }),
        ("shelled-ok", Event::Shelled { ticket: 1, now: 3000, exit: Some(0), output: "ran".into() }),
        ("shelled-fail", Event::Shelled { ticket: 1, now: 3000, exit: Some(2), output: "bad".into() }),
        ("tick-soon", Event::Tick { now: 2000 }),
        ("tick-late", Event::Tick { now: 1000 + 10 * MIN }),
        ("skipped-by-you", Event::Skipped { ticket: 1, why: "skipped by you".into(), withdraw: true }),
        ("skipped-cap", Event::Skipped { ticket: 1, why: "3 agents are open".into(), withdraw: false }),
        ("cancel", Event::Cancel),
        ("asked", Event::Asked { ticket: 1, title: "Which range?".into() }),
        ("answered", Event::Answered { ticket: 1 }),
    ];
    let order = ["begin-prompt", "begin-code", "begin-shell", "begin-shell-off", "begin-notify", "prepared-send", "prepared-quiet", "prepared-skip", "prepared-fail", "prepared-other-ticket", "accepted", "waiting", "waiting-new", "shelled-ok", "shelled-fail", "tick-soon", "tick-late", "skipped-by-you", "skipped-cap", "cancel", "asked", "answered"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the run machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Preparing", "Asking", "Delivering", "Shelling"],
        event_variants: &["Begin", "Prepared", "Accepted", "Waiting", "Shelled", "Tick", "Cancel", "Skipped", "Asked", "Answered"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

const P: &str = "Preparing(1) [Prepare(1)]";
const SEND: &str = "Delivering(1) [Offer(1, agent t3)]";
const QUIET: &str = "Idle [Commit(ev1, fired, done, state)]";
const SKIP: &str = "Idle [Record(ev1, skipped)]";
const FAIL: &str = "Idle [Record(ev1, failed, failed)]";
const THIRD: &str = "Idle [Record(ev1, failed, failed), Pause(paused after 3 failed runs in a row: Error: bad)]";
const COMMIT: &str = "Idle [Commit(ev1, fired, state)]";
const ASKED: &str = "Asking(1) [Note(waiting for your answer: Which range?)]";
const WAIT1: &str = "Delivering(1, sent less than a minute ago) [Note(waiting: sent less than a minute ago)]";
const WAIT2: &str = "Delivering(1, waiting for alpha to be in front) [Note(waiting: waiting for alpha to be in front)]";
const BY_YOU: &str = "Idle [Withdraw(1), Record(ev1, skipped)]";
const SKIP_CAP: &str = "Idle [Record(ev1, skipped)]";

/// One line per state, its outcomes in the order of the events.
const TABLE: &[(&str, &[&str])] = &[
    ("idle", &[P, P, "Shelling(1) [RunShell(1)]", "Idle [Record(ev1, disabled)]", P, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I]),
    ("preparing", &[I, I, I, I, I, SEND, QUIET, SKIP, FAIL, I, I, I, I, I, I, I, I, I, I, "Idle", ASKED, I]),
    ("preparing-third-failure", &[I, I, I, I, I, SEND, QUIET, SKIP, THIRD, I, I, I, I, I, I, I, I, I, I, "Idle", ASKED, I]),
    // Waiting for a person: the worker is blocked in the script. The run ends only as the script does (or is let go); answering runs it on.
    ("asking", &[I, I, I, I, I, SEND, QUIET, SKIP, FAIL, I, I, I, I, I, I, I, I, I, I, "Idle", I, "Preparing(1) [Note()]"]),
    (
        "delivering",
        &[I, I, I, I, I, I, I, I, I, I, COMMIT, WAIT1, WAIT2, I, I, I, "Idle [Withdraw(1), Pause(could not be delivered for 10 minutes: nothing took it, keep)]", BY_YOU, SKIP_CAP, "Idle [Withdraw(1)]", I, I],
    ),
    (
        "delivering-waiting",
        &[I, I, I, I, I, I, I, I, I, I, COMMIT, I, WAIT2, I, I, I, "Idle [Withdraw(1), Pause(could not be delivered for 10 minutes: sent less than a minute ago, keep)]", BY_YOU, SKIP_CAP, "Idle [Withdraw(1)]", I, I],
    ),
    ("shelling", &[I, I, I, I, I, I, I, I, I, I, I, I, I, "Idle [Commit(ev1, fired)]", "Idle [Commit(ev1, failed)]", I, I, I, I, "Idle", I, I]),
];

#[allow(dead_code)]
fn unused() -> (&'static str, Mode, Outcome) {
    (I, Mode::Hold, Outcome::Fired)
}
