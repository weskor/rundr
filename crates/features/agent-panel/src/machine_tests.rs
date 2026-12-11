//! The form's phases: every state against every event.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Filling => "Filling",
        State::Sent => "Sent",
        State::Refused(_) => "Refused",
        State::Answered => "Answered",
        State::Ended => "Ended",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Send => "Send",
        Event::Refused(_) => "Refused",
        Event::Snapshot { .. } => "Snapshot",
        Event::Shown => "Shown",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = format!("{s:?}");
    let effects = step(&mut s, e);
    outcome(&before, &format!("{s:?}"), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const EVENTS: [&str; 6] = ["send", "refused", "snapshot says nothing new", "snapshot says answered", "snapshot says ended", "shown again"];

#[test]
fn every_state_meets_every_event() {
    let table = matrix(&EVENTS, &[
        ("filling", &["Sent [SendAnswer]", "ignored", "ignored", "Answered", "Ended", "ignored"]),
        ("sent", &["ignored", "Refused(\"no\")", "ignored", "Answered", "Ended", "Filling"]),
        ("refused", &["Sent [SendAnswer]", "ignored", "ignored", "Answered", "Ended", "Filling"]),
        ("answered", &["ignored", "ignored", "ignored", "ignored", "Ended", "Filling"]),
        ("ended", &["ignored", "ignored", "ignored", "ignored", "ignored", "Filling"]),
    ]);
    machine_table::check(Spec {
        what: "the Agent panel's form",
        states: vec![("filling", State::Filling), ("sent", State::Sent), ("refused", State::Refused("the agent was replaced".into())), ("answered", State::Answered), ("ended", State::Ended)],
        events: vec![
            ("send", Event::Send),
            ("refused", Event::Refused("no".into())),
            ("snapshot says nothing new", Event::Snapshot { answered: false, ended: false }),
            ("snapshot says answered", Event::Snapshot { answered: true, ended: false }),
            ("snapshot says ended", Event::Snapshot { answered: false, ended: true }),
            ("shown again", Event::Shown),
        ],
        state_variant,
        event_variant,
        state_variants: &["Filling", "Sent", "Refused", "Answered", "Ended"],
        event_variants: &["Send", "Refused", "Snapshot", "Shown"],
        run,
        table: &table,
    });
}
