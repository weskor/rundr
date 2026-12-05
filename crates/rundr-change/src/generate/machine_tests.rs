//! Making a walkthrough: every state against every event, then the stories the old two fields (a run and the last outcome) let go wrong.

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};
use rundr_explain::generator::Phase;
use rundr_explain::generator::llm::Reason;
use rundr_explain::model::Cli;

type S = State<()>;
type E = Event<()>;

fn error() -> ModelCliError {
    ModelCliError { reason: Reason::NotFound, detail: "claude is not on PATH".into(), cli: Cli::Claude, provider: None, model: None, fix: None }
}

fn reasons() -> Vec<String> {
    vec!["step 2 names a hunk that is not in the diff".into()]
}

fn running(replacing: bool, said: usize, stopping: bool) -> S {
    State::Running { worker: (), replacing, seen: vec![Progress::phase(Phase::Resolve); said], stopping }
}

fn state_variant(s: &S) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Starting { .. } => "Starting",
        State::Running { .. } => "Running",
        State::Summary { .. } => "Summary",
        State::Kept { .. } => "Kept",
        State::Failed(_) => "Failed",
    }
}

fn event_variant(e: &E) -> &'static str {
    match e {
        Event::Ask { .. } => "Ask",
        Event::Spawned(_) => "Spawned",
        Event::Said(_) => "Said",
        Event::Ended(_) => "Ended",
        Event::Cancel => "Cancel",
        Event::Dismiss => "Dismiss",
        Event::Dropped => "Dropped",
    }
}

/// The state in a word, with what tells two of one variant apart.
fn describe(s: &S) -> String {
    match s {
        State::Starting { replacing } => format!("Starting{}", if *replacing { "(replacing)" } else { "" }),
        State::Running { replacing, seen, stopping, .. } => format!("Running{}{}[{}]", if *replacing { "(replacing)" } else { "" }, if *stopping { "(stopping)" } else { "" }, seen.len()),
        other => state_variant(other).to_owned(),
    }
}

fn run(mut s: S, e: E) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn states() -> Vec<(&'static str, S)> {
    vec![
        ("idle", State::Idle),
        ("starting", State::Starting { replacing: false }),
        ("starting, replacing", State::Starting { replacing: true }),
        ("running", running(false, 1, false)),
        ("running, replacing", running(true, 0, false)),
        ("running, stopping", running(false, 0, true)),
        ("summary", State::Summary { reasons: reasons() }),
        ("kept", State::Kept { reasons: reasons() }),
        ("failed", State::Failed(error())),
    ]
}

fn events() -> Vec<(&'static str, E)> {
    vec![
        ("ask, nothing there", Event::Ask { existing: false, confirmed: false }),
        ("ask, replace unconfirmed", Event::Ask { existing: true, confirmed: false }),
        ("ask, replace confirmed", Event::Ask { existing: true, confirmed: true }),
        ("spawned", Event::Spawned(())),
        ("said", Event::Said(Progress::phase(Phase::Diff))),
        ("ended: written", Event::Ended(Ending::Written)),
        ("ended: summary", Event::Ended(Ending::Summary(reasons()))),
        ("ended: kept", Event::Ended(Ending::Kept(reasons()))),
        ("ended: model failed", Event::Ended(Ending::Model(error()))),
        ("ended: cancelled", Event::Ended(Ending::Cancelled)),
        ("ended: existing", Event::Ended(Ending::Existing)),
        ("ended: other", Event::Ended(Ending::Other)),
        ("cancel", Event::Cancel),
        ("dismiss", Event::Dismiss),
        ("dropped", Event::Dropped),
    ]
}

const EVENTS: [&str; 15] = [
    "ask, nothing there",
    "ask, replace unconfirmed",
    "ask, replace confirmed",
    "spawned",
    "said",
    "ended: written",
    "ended: summary",
    "ended: kept",
    "ended: model failed",
    "ended: cancelled",
    "ended: existing",
    "ended: other",
    "cancel",
    "dismiss",
    "dropped",
];

#[rustfmt::skip]
const ROWS: &[(&str, &[&str])] = &[
    ("idle", &[
        "Starting [Spawn { replacing: false }]", "Idle [Confirm]", "Starting(replacing) [Spawn { replacing: true }]", "Idle [Release(())]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored"]),
    ("starting", &[
        "Starting [Refuse]", "Starting [Refuse]", "Starting [Refuse]", "Running[0]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Idle"]),
    ("starting, replacing", &[
        "Starting(replacing) [Refuse]", "Starting(replacing) [Refuse]", "Starting(replacing) [Refuse]", "Running(replacing)[0]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Idle"]),
    ("running", &[
        "Running[1] [Refuse]", "Running[1] [Refuse]", "Running[1] [Refuse]", "Running[1] [Release(())]",
        "Running[2]", "Idle [Install]", "Summary [SaySummary]", "Idle [SayContradiction]", "Failed [SayFailed]", "Idle [SayCancelled]", "Idle [Adopt]", "Idle [SayOther]",
        "Running(stopping)[1] [Stop]", "ignored", "Idle [Release(())]"]),
    ("running, replacing", &[
        "Running(replacing)[0] [Refuse]", "Running(replacing)[0] [Refuse]", "Running(replacing)[0] [Refuse]", "Running(replacing)[0] [Release(())]",
        "Running(replacing)[1]", "Idle [Install]", "Summary [SaySummary]", "Kept [SayKept]", "Failed [SayFailed]", "Idle [SayCancelled]", "Idle [Adopt]", "Idle [SayOther]",
        "Running(replacing)(stopping)[0] [Stop]", "ignored", "Idle [Release(())]"]),
    ("running, stopping", &[
        "Running(stopping)[0] [Refuse]", "Running(stopping)[0] [Refuse]", "Running(stopping)[0] [Refuse]", "Running(stopping)[0] [Release(())]",
        "Running(stopping)[1]", "Idle [Install]", "Summary [SaySummary]", "Idle [SayContradiction]", "Failed [SayFailed]", "Idle [SayCancelled]", "Idle [Adopt]", "Idle [SayOther]",
        "ignored", "ignored", "Idle [Release(())]"]),
    ("summary", &[
        "Starting [Spawn { replacing: false }]", "Summary [Confirm]", "Starting(replacing) [Spawn { replacing: true }]", "Summary [Release(())]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Idle", "ignored"]),
    ("kept", &[
        "Starting [Spawn { replacing: false }]", "Kept [Confirm]", "Starting(replacing) [Spawn { replacing: true }]", "Kept [Release(())]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Idle", "ignored"]),
    ("failed", &[
        "Starting [Spawn { replacing: false }]", "Failed [Confirm]", "Starting(replacing) [Spawn { replacing: true }]", "Failed [Release(())]",
        "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Idle", "ignored"]),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "making a walkthrough",
        states: states(),
        events: events(),
        state_variant,
        event_variant,
        state_variants: &["Idle", "Starting", "Running", "Summary", "Kept", "Failed"],
        event_variants: &["Ask", "Spawned", "Said", "Ended", "Cancel", "Dismiss", "Dropped"],
        run,
        table: &machine_table::matrix(&EVENTS, ROWS),
    });
}

// ---- what the old two fields let go wrong ----------------------------------------------------------------------------------------------------

fn ask(s: &mut S, existing: bool, confirmed: bool) -> Vec<Effect<()>> {
    step(s, Event::Ask { existing, confirmed })
}

fn start(s: &mut S, existing: bool) {
    assert!(matches!(ask(s, existing, existing).as_slice(), [Effect::Spawn { .. }]));
    assert!(step(s, Event::Spawned(())).is_empty());
}

#[test]
fn a_second_run_for_a_view_that_has_one_is_refused_and_starts_no_worker() {
    let mut s: S = State::Idle;
    start(&mut s, false);
    assert!(matches!(ask(&mut s, false, false).as_slice(), [Effect::Refuse]));
    assert!(matches!(ask(&mut s, true, true).as_slice(), [Effect::Refuse]), "not after the person said Replace either");
    assert!(s.running());
}

#[test]
fn a_kept_walkthrough_needs_one_to_keep() {
    // Over a walkthrough that is replaced, two failed answers keep it.
    let mut s: S = State::Idle;
    start(&mut s, true);
    assert!(matches!(step(&mut s, Event::Ended(Ending::Kept(reasons()))).as_slice(), [Effect::SayKept]));
    assert!(matches!(s, State::Kept { .. }));
    // With none there, the library cannot have kept one: that is a failure of the generator, and no state says "kept".
    let mut s: S = State::Idle;
    start(&mut s, false);
    assert!(matches!(step(&mut s, Event::Ended(Ending::Kept(reasons()))).as_slice(), [Effect::SayContradiction]));
    assert!(matches!(s, State::Idle));
}

#[test]
fn a_cancel_after_the_end_stops_nothing_and_one_before_it_stops_the_model_once() {
    let mut s: S = State::Idle;
    start(&mut s, false);
    assert!(matches!(step(&mut s, Event::Cancel).as_slice(), [Effect::Stop]));
    assert!(step(&mut s, Event::Cancel).is_empty(), "the flag is raised once");
    // The run was done as the person pressed Cancel: what it made stands.
    assert!(matches!(step(&mut s, Event::Ended(Ending::Written)).as_slice(), [Effect::Install]));
    assert!(step(&mut s, Event::Cancel).is_empty(), "nothing is left to stop");
    assert!(matches!(s, State::Idle));
}

/// Loss: Stop on a Regenerate keeps the walkthrough that was there. The only thing that puts a walkthrough in the view is an end that wrote one (`Install`, or `Adopt` of a file that is there); a stopped
/// run says it was stopped and leaves no state that replaces, summarises or fails the one the person has (the library's own cancel writes nothing: `cli.rs`, "leaves the existing walkthrough").
#[test]
fn a_regenerate_that_is_stopped_keeps_the_walkthrough_that_was_there() {
    let mut s: S = State::Idle;
    start(&mut s, true);
    assert!(matches!(step(&mut s, Event::Cancel).as_slice(), [Effect::Stop]));
    let effects = step(&mut s, Event::Ended(Ending::Cancelled));
    assert!(matches!(effects.as_slice(), [Effect::SayCancelled]), "only the words that it was stopped: {effects:?}");
    assert!(matches!(s, State::Idle), "nothing is kept in a state that stands in for the walkthrough");
    // The same run, stopped, whose answer arrives as a failure of the model's: still nothing installed.
    start(&mut s, true);
    step(&mut s, Event::Cancel);
    assert!(!step(&mut s, Event::Ended(Ending::Model(error()))).iter().any(|e| matches!(e, Effect::Install | Effect::Adopt)));
}

#[test]
fn a_worker_that_arrives_for_a_run_nobody_wants_is_handed_back_to_be_dropped() {
    let mut s: S = State::Idle;
    start(&mut s, false);
    step(&mut s, Event::Dropped);
    assert!(matches!(step(&mut s, Event::Spawned(())).as_slice(), [Effect::Release(())]), "the view let go of the run before the worker was in: it stops");
}

