//! The boot machine's table, the snapshot's format (another version or a damaged file is ignored), and what the snapshot holds of a window.

use crate::boot::{Effect, Event, MARK_AFTER, Snapshot, State, VERSION, step};
use rundr_core::hc::{Failure, Fix};
use rundr_core::layout::Axis;
use rundr_core::model::{Model, Tab};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn failure() -> Failure {
    Failure { title: "Can't reach herdr-core".into(), detail: "no socket".into(), hint: "try again".into(), command: None, fix: None }
}

fn missing() -> Failure {
    Failure { fix: Some(Fix::Install), ..failure() }
}

fn label(s: &State) -> String {
    match s {
        State::Connecting => "Connecting".into(),
        State::Preview { since } => format!("Preview({since:.2})"),
        State::Marked => "Marked".into(),
        State::Live => "Live".into(),
        State::Repairing { behind: true, .. } => "Repairing(behind)".into(),
        State::Repairing { behind: false, .. } => "Repairing(plain)".into(),
        State::Failed { failure: Failure { fix: Some(fix), .. }, .. } => format!("Failed({fix:?})"),
        State::Failed { behind: true, .. } => "Failed(behind)".into(),
        State::Failed { behind: false, .. } => "Failed(plain)".into(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Draw => "Draw".into(),
        Effect::WakeAt(t) => format!("Wake({t:.2})"),
        Effect::Run(fix) => format!("Run({fix:?})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Connecting => "Connecting",
        State::Preview { .. } => "Preview",
        State::Marked => "Marked",
        State::Live => "Live",
        State::Failed { .. } => "Failed",
        State::Repairing { .. } => "Repairing",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Begin { .. } => "Begin",
        Event::Tick { .. } => "Tick",
        Event::KeyDropped => "KeyDropped",
        Event::Landed => "Landed",
        Event::Refused(_) => "Refused",
        Event::Repair => "Repair",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("connecting", State::Connecting),
        ("preview", State::Preview { since: 10.0 }),
        ("marked", State::Marked),
        ("live", State::Live),
        ("failed-behind", State::Failed { failure: failure(), behind: true }),
        ("failed-plain", State::Failed { failure: failure(), behind: false }),
        ("failed-missing", State::Failed { failure: missing(), behind: false }),
        ("failed-old-rundr", State::Failed { failure: Failure { fix: Some(Fix::Rundr), ..failure() }, behind: true }),
        ("repairing-behind", State::Repairing { fix: Fix::Update, behind: true }),
        ("repairing-plain", State::Repairing { fix: Fix::Install, behind: false }),
    ];
    let events = vec![
        ("begin-saved", Event::Begin { now: 10.0, preview: true }),
        ("begin-fresh", Event::Begin { now: 10.0, preview: false }),
        ("tick-early", Event::Tick { now: 10.1 }),
        ("tick-due", Event::Tick { now: 10.0 + MARK_AFTER }),
        ("key-dropped", Event::KeyDropped),
        ("landed", Event::Landed),
        ("refused", Event::Refused(failure())),
        ("repair", Event::Repair),
    ];
    let order = ["begin-saved", "begin-fresh", "tick-early", "tick-due", "key-dropped", "landed", "refused", "repair"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the boot machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Connecting", "Preview", "Marked", "Live", "Failed", "Repairing"],
        event_variants: &["Begin", "Tick", "KeyDropped", "Landed", "Refused", "Repair"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";
const PREVIEW: &str = "Preview(10.00) [Draw, Wake(10.30)]";

/// A second press while a repair runs does nothing: `Run` comes once. One line per state, its outcomes in the order of the events. `Preview(10.00)`: the saved window is drawn, the connection began at second 10; the mark comes 0.3 s later.
const TABLE: &[(&str, &[&str])] = &[
    ("connecting", &[PREVIEW, I, I, I, I, "Live [Draw]", "Failed(plain) [Draw]", I]),
    ("preview", &[I, I, "Preview(10.00) [Wake(10.30)]", "Marked [Draw]", "Marked [Draw]", "Live [Draw]", "Failed(behind) [Draw]", I]),
    ("marked", &[I, I, I, I, I, "Live [Draw]", "Failed(behind) [Draw]", I]),
    ("live", &[I, I, I, I, I, I, I, I]),
    ("failed-behind", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", I, I]),
    ("failed-plain", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", I, I]),
    ("failed-missing", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", "Failed(plain)", "Repairing(plain) [Draw, Run(Install)]"]),
    ("failed-old-rundr", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", "Failed(behind)", I]),
    ("repairing-behind", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", "Failed(behind) [Draw]", I]),
    ("repairing-plain", &[PREVIEW, "Connecting [Draw]", I, I, I, "Live [Draw]", "Failed(plain) [Draw]", I]),
];

#[test]
fn a_connection_that_is_quicker_than_the_mark_shows_nothing() {
    let mut state = State::Connecting;
    step(&mut state, Event::Begin { now: 0.0, preview: true });
    step(&mut state, Event::Tick { now: 0.1 });
    assert_eq!(state, State::Preview { since: 0.0 }, "the window is drawn and quiet");
    step(&mut state, Event::Landed);
    assert!(state.is_live());
    // A tick after that has nothing to say: an idle window asks for nothing.
    assert!(step(&mut state, Event::Tick { now: 5.0 }).is_empty());
}

// ---- the snapshot --------------------------------------------------------------------------------------------------------------------------------------------------------------------------

fn window() -> (Model, rundr_core::terminal::Terminals) {
    let mut model = Model::default();
    model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab2", "main", "p2", "t2"));
    model.split("p2", Axis::Row, "p3", "t3");
    model.set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    let live = ["t1", "t2", "t3"].iter().map(|a| ((*a).to_owned(), rundr_core::terminal::TerminalRecord { address: (*a).into(), title: format!("title of {a}"), status: Some("idle".into()), program: rundr_core::programs::Program { name: "zsh".into(), ..Default::default() }, ..Default::default() })).collect();
    (model, live)
}

fn good() -> String {
    let (model, live) = window();
    serde_json::to_string(&Snapshot::capture(&model, &live, 1).expect("the window has spaces")).expect("it writes")
}

#[test]
fn a_snapshot_of_another_version_or_one_that_does_not_read_is_ignored() {
    let text = good();
    assert!(Snapshot::read(&text).is_some(), "the one just written reads");
    for (name, damaged) in [
        ("a newer version", text.replace(&format!("\"version\":{VERSION}"), &format!("\"version\":{}", VERSION + 1))),
        ("an older one", text.replace(&format!("\"version\":{VERSION}"), "\"version\":0")),
        ("cut short", text[..text.len() / 2].to_owned()),
        ("not json", "this is not a snapshot".to_owned()),
        ("empty", String::new()),
        ("no spaces", format!("{{\"version\":{VERSION},\"saved_ms\":1,\"active\":null,\"spaces\":[],\"terminals\":[]}}")),
        ("another shape", "{\"version\":1,\"spaces\":\"x\"}".to_owned()),
    ] {
        assert!(Snapshot::read(&damaged).is_none(), "{name} is ignored");
    }
}

/// What the window draws of a saved copy is what it drew: the spaces, the panes and their programs, the agents' words, and nothing else.
#[test]
fn a_snapshot_draws_back_the_window_it_was_taken_of() {
    let (model, live) = window();
    let saved = Snapshot::read(&good()).expect("it reads");
    let (drawn, records) = saved.draw_as();
    assert_eq!(drawn.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
    assert_eq!(drawn.active, model.active);
    assert_eq!(drawn.agents.get("t2").and_then(|a| a.word.as_deref()), Some("working"));
    assert!(!drawn.agents.contains_key("t1"), "a shell the core calls idle is not an agent");
    assert_eq!(records.len(), live.len());
    assert_eq!(drawn.spaces[1].tabs[0].root.terminals().len(), 2, "the split is kept");
}

