//! The task's machine: every state against every event.

use crate::command::Hold;
use crate::machine::{ClaimRec, Effect, Event, State, step};
use crate::Actor;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn effect(e: &Effect) -> String {
    match e {
        Effect::ClaimEnded => "ClaimEnded".into(),
        Effect::DependentsMayReady => "DependentsMayReady".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = state.kind().word();
    let effects = step(&mut state, event);
    outcome(before, state.kind().word(), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    s.kind().word()
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Satisfied => "Satisfied",
        Event::Needs { .. } => "Needs",
        Event::Claim { .. } => "Claim",
        Event::Released => "Released",
        Event::Expired => "Expired",
        Event::Complete { .. } => "Complete",
        Event::Fail { .. } => "Fail",
        Event::Block { .. } => "Block",
        Event::Unblock { .. } => "Unblock",
        Event::Reopen => "Reopen",
        Event::Cancel { .. } => "Cancel",
    }
}

fn claim() -> ClaimRec {
    ClaimRec { by: Actor::person("julian"), until: 5, hash: "h".into(), request: None }
}

const I: &str = "ignored";
const ORDER: [&str; 13] =
    ["satisfied", "needs-wait", "needs-none", "claim", "released", "expired", "complete", "fail", "block", "unblock-wait", "unblock-none", "reopen", "cancel"];

#[rustfmt::skip]
const TABLE: &[(&str, &[&str])] = &[
    //                satisfied  needs-wait  needs-none  claim      released                expired                 complete                                 fail                 block                 unblock-wait unblock-none reopen   cancel
    ("waiting",   &["ready",     I,          "ready",    I,         I,                      I,                      I,                                       I,                   "blocked",            I,           I,           I,       "canceled"]),
    ("ready",     &[I,           "waiting",  I,          "claimed", I,                      I,                      I,                                       I,                   "blocked",            I,           I,           I,       "canceled"]),
    ("claimed",   &[I,           I,          I,          I,         "ready [ClaimEnded]",   "ready [ClaimEnded]",   "completed [ClaimEnded, DependentsMayReady]", "failed [ClaimEnded]", "blocked [ClaimEnded]", I,           I,           I,       "canceled [ClaimEnded]"]),
    ("blocked",   &[I,           I,          I,          I,         I,                      I,                      I,                                       I,                   I,                    "waiting",   "ready",     I,       "canceled"]),
    ("completed", &[I,           I,          I,          I,         I,                      I,                      I,                                       I,                   I,                    I,           I,           I,       I]),
    ("failed",    &[I,           I,          I,          I,         I,                      I,                      I,                                       I,                   I,                    I,           I,           "ready", "canceled"]),
    ("canceled",  &[I,           I,          I,          I,         I,                      I,                      I,                                       I,                   I,                    I,           I,           I,       I]),
];

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("waiting", State::Waiting),
        ("ready", State::Ready),
        ("claimed", State::Claimed { claim: claim() }),
        ("blocked", State::Blocked { hold: Hold { kind: None, reason: "r".into() } }),
        ("completed", State::Completed { result: Some("done".into()) }),
        ("failed", State::Failed { reason: "r".into() }),
        ("canceled", State::Canceled { reason: "r".into() }),
    ];
    let events = vec![
        ("satisfied", Event::Satisfied),
        ("needs-wait", Event::Needs { waits: true }),
        ("needs-none", Event::Needs { waits: false }),
        ("claim", Event::Claim { claim: claim() }),
        ("released", Event::Released),
        ("expired", Event::Expired),
        ("complete", Event::Complete { result: Some("done".into()) }),
        ("fail", Event::Fail { reason: "r".into() }),
        ("block", Event::Block { hold: Hold { kind: None, reason: "r".into() } }),
        ("unblock-wait", Event::Unblock { waits: true }),
        ("unblock-none", Event::Unblock { waits: false }),
        ("reopen", Event::Reopen),
        ("cancel", Event::Cancel { reason: "r".into() }),
    ];
    let table = machine_table::matrix(&ORDER, TABLE);
    machine_table::check(Spec {
        what: "a task's state",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["waiting", "ready", "claimed", "blocked", "completed", "failed", "canceled"],
        event_variants: &["Satisfied", "Needs", "Claim", "Released", "Expired", "Complete", "Fail", "Block", "Unblock", "Reopen", "Cancel"],
        run,
        table: &table,
    });
}
