//! The lifecycle of one target being added: every state against every event, then the ways it went wrong before.

use super::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn mac() -> (String, String) {
    ("m1".to_owned(), "core1".to_owned())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Adding => "Adding",
        State::Terminal { .. } => "Terminal",
        State::Failed { .. } => "Failed",
        State::Listing => "Listing",
        State::Asking => "Asking",
        State::Mac { .. } => "Mac",
        State::MacOpened { .. } => "MacOpened",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Add { .. } => "Add",
        Event::Answered { .. } => "Answered",
        Event::Listed(_) => "Listed",
        Event::Asked(_) => "Asked",
        Event::OpenSetting => "OpenSetting",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Terminal { address } => format!("Terminal({address})"),
        State::Failed { why } => format!("Failed({why})"),
        State::Mac { name, .. } => format!("Mac({name})"),
        State::MacOpened { name, .. } => format!("MacOpened({name})"),
        other => state_variant(other).to_owned(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Run => "Run".to_owned(),
        Effect::Peek(a) => format!("Peek {a}"),
        Effect::ClearInput => "ClearInput".to_owned(),
        Effect::Ask => "Ask".to_owned(),
        Effect::OpenSetting { name } => format!("OpenSetting {name}"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(effect).collect::<Vec<_>>())
}

const COULD_NOT_OPEN: &str = "Failed(Couldn\u{2019}t open a terminal for it. Run `hc machine add box` in one.)";

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("idle", "add", "Adding [Run]"),
    ("idle", "add a target that is not one", "Failed(bad)"),
    ("idle", "answer: added", IGNORED),
    ("idle", "answer: needs the person", IGNORED),
    ("idle", "answer: needs the person, no terminal", IGNORED),
    ("idle", "answer: failed", IGNORED),
    ("idle", "listed", IGNORED),
    ("idle", "not listed", IGNORED),
    ("idle", "asked: a Mac", IGNORED),
    ("idle", "asked: not a Mac", IGNORED),
    ("idle", "open the setting", IGNORED),
    ("adding", "add", IGNORED),
    ("adding", "add a target that is not one", IGNORED),
    ("adding", "answer: added", "Listing [ClearInput]"),
    ("adding", "answer: needs the person", "Terminal(t1) [Peek t1]"),
    ("adding", "answer: needs the person, no terminal", COULD_NOT_OPEN),
    ("adding", "answer: failed", "Failed(no)"),
    ("adding", "listed", IGNORED),
    ("adding", "not listed", IGNORED),
    ("adding", "asked: a Mac", IGNORED),
    ("adding", "asked: not a Mac", IGNORED),
    ("adding", "open the setting", IGNORED),
    ("in a terminal", "add", IGNORED),
    ("in a terminal", "add a target that is not one", IGNORED),
    ("in a terminal", "answer: added", IGNORED),
    ("in a terminal", "answer: needs the person", IGNORED),
    ("in a terminal", "answer: needs the person, no terminal", IGNORED),
    ("in a terminal", "answer: failed", IGNORED),
    ("in a terminal", "listed", "Asking [Ask]"),
    ("in a terminal", "not listed", IGNORED),
    ("in a terminal", "asked: a Mac", IGNORED),
    ("in a terminal", "asked: not a Mac", IGNORED),
    ("in a terminal", "open the setting", IGNORED),
    ("failed", "add", "Adding [Run]"),
    ("failed", "add a target that is not one", "Failed(bad)"),
    ("failed", "answer: added", IGNORED),
    ("failed", "answer: needs the person", IGNORED),
    ("failed", "answer: needs the person, no terminal", IGNORED),
    ("failed", "answer: failed", IGNORED),
    ("failed", "listed", IGNORED),
    ("failed", "not listed", IGNORED),
    ("failed", "asked: a Mac", IGNORED),
    ("failed", "asked: not a Mac", IGNORED),
    ("failed", "open the setting", IGNORED),
    ("listing", "add", IGNORED),
    ("listing", "add a target that is not one", IGNORED),
    ("listing", "answer: added", IGNORED),
    ("listing", "answer: needs the person", IGNORED),
    ("listing", "answer: needs the person, no terminal", IGNORED),
    ("listing", "answer: failed", IGNORED),
    ("listing", "listed", "Asking [Ask]"),
    ("listing", "not listed", IGNORED),
    ("listing", "asked: a Mac", IGNORED),
    ("listing", "asked: not a Mac", IGNORED),
    ("listing", "open the setting", IGNORED),
    ("asking", "add", IGNORED),
    ("asking", "add a target that is not one", IGNORED),
    ("asking", "answer: added", IGNORED),
    ("asking", "answer: needs the person", IGNORED),
    ("asking", "answer: needs the person, no terminal", IGNORED),
    ("asking", "answer: failed", IGNORED),
    ("asking", "listed", IGNORED),
    ("asking", "not listed", IGNORED),
    ("asking", "asked: a Mac", "Mac(m1)"),
    ("asking", "asked: not a Mac", "Idle"),
    ("asking", "open the setting", IGNORED),
    ("a Mac", "add", "Adding [Run]"),
    ("a Mac", "add a target that is not one", "Failed(bad)"),
    ("a Mac", "answer: added", IGNORED),
    ("a Mac", "answer: needs the person", IGNORED),
    ("a Mac", "answer: needs the person, no terminal", IGNORED),
    ("a Mac", "answer: failed", IGNORED),
    ("a Mac", "listed", IGNORED),
    ("a Mac", "not listed", IGNORED),
    ("a Mac", "asked: a Mac", IGNORED),
    ("a Mac", "asked: not a Mac", IGNORED),
    ("a Mac", "open the setting", "MacOpened(m1) [OpenSetting m1]"),
    ("a Mac, setting opened", "add", "Adding [Run]"),
    ("a Mac, setting opened", "add a target that is not one", "Failed(bad)"),
    ("a Mac, setting opened", "answer: added", IGNORED),
    ("a Mac, setting opened", "answer: needs the person", IGNORED),
    ("a Mac, setting opened", "answer: needs the person, no terminal", IGNORED),
    ("a Mac, setting opened", "answer: failed", IGNORED),
    ("a Mac, setting opened", "listed", IGNORED),
    ("a Mac, setting opened", "not listed", IGNORED),
    ("a Mac, setting opened", "asked: a Mac", IGNORED),
    ("a Mac, setting opened", "asked: not a Mac", IGNORED),
    ("a Mac, setting opened", "open the setting", "MacOpened(m1) [OpenSetting m1]"),
];

#[test]
fn every_state_meets_every_event() {
    let answered = |answer, terminal: Option<&str>| Event::Answered { answer, terminal: terminal.map(str::to_owned), command: "hc machine add box".to_owned() };
    machine_table::check(Spec {
        what: "adding a machine",
        states: vec![
            ("idle", State::Idle),
            ("adding", State::Adding),
            ("in a terminal", State::Terminal { address: "t1".to_owned() }),
            ("failed", State::Failed { why: "old".to_owned() }),
            ("listing", State::Listing),
            ("asking", State::Asking),
            ("a Mac", State::Mac { name: "m1".to_owned(), core: "core1".to_owned() }),
            ("a Mac, setting opened", State::MacOpened { name: "m1".to_owned(), core: "core1".to_owned() }),
        ],
        events: vec![
            ("add", Event::Add { valid: Ok(()) }),
            ("add a target that is not one", Event::Add { valid: Err("bad".to_owned()) }),
            ("answer: added", answered(Answer::Added, None)),
            ("answer: needs the person", answered(Answer::Terminal, Some("t1"))),
            ("answer: needs the person, no terminal", answered(Answer::Terminal, None)),
            ("answer: failed", answered(Answer::Failed("no".to_owned()), None)),
            ("listed", Event::Listed(true)),
            ("not listed", Event::Listed(false)),
            ("asked: a Mac", Event::Asked(Some(mac()))),
            ("asked: not a Mac", Event::Asked(None)),
            ("open the setting", Event::OpenSetting),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Adding", "Terminal", "Failed", "Listing", "Asking", "Mac", "MacOpened"],
        event_variants: &["Add", "Answered", "Listed", "Asked", "OpenSetting"],
        run,
        table: TABLE,
    });
}

#[test]
fn a_target_waiting_in_a_terminal_is_not_added_a_second_time() {
    // Add in that state ran a second `hc machine add` and opened a second terminal.
    let mut s = State::Terminal { address: "t1".to_owned() };
    assert!(step(&mut s, Event::Add { valid: Ok(()) }).is_empty());
    assert!(s.busy());
}
