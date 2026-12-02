//! The delivery machine: every state against every event, then the rules of the old "Tell the agent" (a message a minute, nothing while you type, messages join) and what is new
//! (a message is never dropped, a hidden terminal waits, a fresh agent).

use std::collections::BTreeMap;

use crate::deliver::{Dest, Effect, Event, Memory, Offer, Reach, State, View, step};
use crate::machine_table::{self, Spec, outcome};

fn offer(ticket: u64, dest: Dest) -> Offer {
    Offer { ticket, text: format!("message {ticket}"), clause: None, enter: false, dest }
}

fn agent(ticket: u64) -> Offer {
    offer(ticket, Dest::Agent { preferred: None, strict: false })
}

fn view() -> View {
    View { agents: vec![Reach { address: "t1".into(), blocked: None }], default: Some("t1".into()), ..View::default() }
}

fn hidden() -> View {
    View { agents: vec![Reach { address: "t1".into(), blocked: Some("waiting for alpha to be in front".into()) }], default: Some("t1".into()), ..View::default() }
}

fn label(state: &State) -> String {
    let mem = |m: &Memory| format!("{}{}", m.told.map(|t| format!(" told@{}", t / 1000)).unwrap_or_default(), if m.typed.is_empty() { String::new() } else { " typed".into() });
    match state {
        State::Open(m) => format!("Open{}", mem(m)),
        State::Holding { memory, offers, why } => format!("Holding({}{}{})", offers.iter().map(|o| o.ticket.to_string()).collect::<Vec<_>>().join(","), if why.is_empty() { String::new() } else { format!(": {why}") }, mem(memory)),
        State::Typing { sent, rest, memory } => format!("Typing({}; rest {}{})", sent.iter().map(|o| o.ticket.to_string()).collect::<Vec<_>>().join(","), rest.len(), mem(memory)),
        State::Starting { offer, address, rest, .. } => format!("Starting({}, {}, rest {})", offer.ticket, if address.is_empty() { "spawning" } else { address }, rest.len()),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Type { terminal, bytes, tickets } => format!("Type({terminal}, {:?}, {tickets:?})", String::from_utf8_lossy(bytes)),
        Effect::Spawn { ticket, program, first } => format!("Spawn({ticket}, {program}{})", first.as_ref().map(|f| format!(", {f:?}")).unwrap_or_default()),
        Effect::Notify { ticket, text, .. } => format!("Notify({ticket}, {text:?})"),
        Effect::Accepted { ticket, summary } => format!("Accepted({ticket}, {summary})"),
        Effect::Waiting { ticket, why } => format!("Waiting({ticket}, {why})"),
        Effect::Wake(t) => format!("Wake({})", t / 1000),
        Effect::Skipped { ticket, why } => format!("Skipped({ticket}, {why})"),
        Effect::GaveUp { ticket, why } => format!("GaveUp({ticket}, {why})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Open(_) => "Open",
        State::Holding { .. } => "Holding",
        State::Typing { .. } => "Typing",
        State::Starting { .. } => "Starting",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Offer { .. } => "Offer",
        Event::Look { .. } => "Look",
        Event::PersonTyped { .. } => "PersonTyped",
        Event::Sent { .. } => "Sent",
        Event::Started { .. } => "Started",
        Event::Withdraw { .. } => "Withdraw",
        Event::Leave => "Leave",
        Event::Hurry => "Hurry",
    }
}

const T: i64 = 1_000_000;

#[test]
fn every_state_meets_every_event() {
    let told = |ago: i64| Memory { told: Some(T - ago * 1000), typed: BTreeMap::new(), last_typed: None, retry_at: None };
    let claude = || offer(1, Dest::Fresh { program: "claude".into() });
    let states = vec![
        ("open", State::Open(Memory::default())),
        ("open-told-30s-ago", State::Open(told(30))),
        ("holding", State::Holding { memory: Memory::default(), offers: vec![agent(1)], why: String::new() }),
        ("holding-told-30s-ago", State::Holding { memory: told(30), offers: vec![agent(1)], why: "told less than a minute ago".into() }),
        ("holding-fresh", State::Holding { memory: Memory::default(), offers: vec![claude()], why: String::new() }),
        ("typing", State::Typing { memory: Memory::default(), sent: vec![agent(1)], rest: vec![agent(2)] }),
        ("starting-spawning", State::Starting { memory: Memory::default(), offer: claude(), address: String::new(), since: T, rest: vec![] }),
        ("starting-booted", State::Starting { memory: Memory::default(), offer: claude(), address: "t9".into(), since: T, rest: vec![] }),
    ];
    let capped = View { fresh_open: 3, fresh_cap: Some(3), ..view() };
    let events = vec![
        ("offer", Event::Offer { offer: agent(7), now: T }),
        ("look", Event::Look { now: T, view: view() }),
        ("look-hidden", Event::Look { now: T, view: hidden() }),
        ("look-no-agent", Event::Look { now: T, view: View::default() }),
        ("look-ready", Event::Look { now: T, view: View { ready: vec!["t9".into()], ..view() } }),
        ("look-capped", Event::Look { now: T, view: capped }),
        ("look-late", Event::Look { now: T + 100_000, view: view() }),
        ("person-typed", Event::PersonTyped { terminal: "t1".into(), now: T }),
        ("sent", Event::Sent { now: T, result: Ok(()) }),
        ("sent-failed", Event::Sent { now: T, result: Err("gone".into()) }),
        ("started", Event::Started { now: T, result: Ok("t9".into()) }),
        ("started-failed", Event::Started { now: T, result: Err("no such program".into()) }),
        ("withdraw", Event::Withdraw { ticket: 1 }),
        ("hurry", Event::Hurry),
        ("leave", Event::Leave),
    ];
    let order = ["offer", "look", "look-hidden", "look-no-agent", "look-ready", "look-capped", "look-late", "person-typed", "sent", "sent-failed", "started", "started-failed", "withdraw", "hurry", "leave"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the delivery machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Open", "Holding", "Typing", "Starting"],
        event_variants: &["Offer", "Look", "PersonTyped", "Sent", "Started", "Withdraw", "Leave", "Hurry"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";
const TYPE1: &str = "Typing(1; rest 0) [Type(t1, \"message 1\", [1])]";
const HIDDEN: &str = "Holding(1: waiting for alpha to be in front) [Waiting(1, waiting for alpha to be in front)]";
const NO_AGENT: &str = "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]";
const MINUTE_GAP: &str = "Holding(1: told less than a minute ago told@970) [Wake(1030)]";
const SPAWN: &str = "Starting(1, spawning, rest 0) [Spawn(1, claude)]";
const SKIPPED: &str = "Open [Skipped(1, 3 agents started by automations are still open in this workspace (the limit is 3): close one, or raise the limit in Settings)]";
const LATE_TYPE: &str = "Typing(1; rest 0 told@970) [Type(t1, \"message 1\", [1])]";
const GAVE_UP: &str = "Open [GaveUp(1, claude did not report itself as an agent within 90 seconds of starting in t9)]";

/// One line per state, its outcomes in the order of the events. `told@970`: a message was typed at second 970 (a clock of 1000).
const TABLE: &[(&str, &[&str])] = &[
    ("open", &["Holding(7)", I, I, I, I, I, I, "Open typed", I, I, I, I, I, I, I]),
    ("open-told-30s-ago", &["Holding(7 told@970)", I, I, I, I, I, I, "Open told@970 typed", I, I, I, I, I, I, "Open"]),
    ("holding", &["Holding(1,7)", TYPE1, HIDDEN, NO_AGENT, TYPE1, TYPE1, TYPE1, "Holding(1 typed)", I, I, I, I, "Open", I, "Open"]),
    (
        "holding-told-30s-ago",
        &[
            "Holding(1,7: told less than a minute ago told@970)",
            MINUTE_GAP,
            "Holding(1: waiting for alpha to be in front told@970) [Waiting(1, waiting for alpha to be in front)]",
            "Holding(1: no agent terminal in this workspace told@970) [Waiting(1, no agent terminal in this workspace)]",
            MINUTE_GAP,
            MINUTE_GAP,
            LATE_TYPE,
            "Holding(1: told less than a minute ago told@970 typed)",
            I,
            I,
            I,
            I,
            "Open told@970",
            "Holding(1: told less than a minute ago)",
            "Open",
        ],
    ),
    ("holding-fresh", &["Holding(1,7)", SPAWN, SPAWN, SPAWN, SPAWN, SKIPPED, SPAWN, "Holding(1 typed)", I, I, I, I, "Open", I, "Open"]),
    (
        "typing",
        &[
            "Typing(1; rest 2)",
            I,
            I,
            I,
            I,
            I,
            I,
            "Typing(1; rest 1 typed)",
            "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, waiting for you), Wake(1060)]",
            "Holding(1,2: could not type: gone) [Waiting(1, could not type: gone), Wake(1030)]",
            I,
            I,
            I,
            I,
            "Open",
        ],
    ),
    (
        "starting-spawning",
        &[
            "Starting(1, spawning, rest 1)",
            I,
            I,
            I,
            I,
            I,
            I,
            I,
            I,
            I,
            "Starting(1, t9, rest 0) [Wake(1090)]",
            "Holding(1: could not start claude: no such program) [Waiting(1, could not start claude: no such program), Wake(1030)]",
            I,
            I,
            "Open",
        ],
    ),
    (
        "starting-booted",
        &["Starting(1, t9, rest 1)", I, I, I, "Typing(1; rest 0) [Type(t9, \"message 1\", [1])]", I, GAVE_UP, I, I, I, I, I, "Open", I, "Open"],
    ),
];
