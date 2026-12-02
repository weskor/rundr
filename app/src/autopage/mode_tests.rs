//! The page's transitions: every state against every event (the table, checked whole by `machine_table`), then the sequences a person goes through.

use super::mode::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

fn variant(s: &State) -> &'static str {
    match s {
        State::Closed => "Closed",
        State::Browsing => "Browsing",
        State::Editing { .. } => "Editing",
        State::Discarding { .. } => "Discarding",
        State::Deleting { .. } => "Deleting",
        State::Running { .. } => "Running",
        State::Output { .. } => "Output",
        State::Forgetting { .. } => "Forgetting",
        State::Resuming { .. } => "Resuming",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::New => "New",
        Event::Edit { .. } => "Edit",
        Event::Close { .. } => "Close",
        Event::Keep => "Keep",
        Event::Discard => "Discard",
        Event::Saved => "Saved",
        Event::AskDelete { .. } => "AskDelete",
        Event::ConfirmDelete => "ConfirmDelete",
        Event::AskRun { .. } => "AskRun",
        Event::PickSample(_) => "PickSample",
        Event::PickWorkspace(_) => "PickWorkspace",
        Event::ConfirmRun => "ConfirmRun",
        Event::ShowOutput { .. } => "ShowOutput",
        Event::AskForget { .. } => "AskForget",
        Event::ConfirmForget => "ConfirmForget",
        Event::AskResume { .. } => "AskResume",
        Event::ConfirmResume => "ConfirmResume",
        Event::Dismiss => "Dismiss",
        Event::Leave => "Leave",
        Event::Open => "Open",
    }
}

fn id(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("new")
}

fn show(s: &State) -> String {
    match s {
        State::Closed => "Closed".to_owned(),
        State::Browsing => "Browsing".to_owned(),
        State::Editing { id: i } => format!("Editing({})", id(i)),
        State::Discarding { id: i } => format!("Discarding({})", id(i)),
        State::Deleting { id } => format!("Deleting({id})"),
        State::Running { id, sample, workspace } => format!("Running({id}, {sample}, {})", workspace.as_deref().unwrap_or("any")),
        State::Output { id } => format!("Output({id})"),
        State::Forgetting { workspace } => format!("Forgetting({workspace})"),
        State::Resuming { id } => format!("Resuming({id})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::OpenEditor(i) => format!("OpenEditor({})", id(i)),
        Effect::CloseEditor => "CloseEditor".to_owned(),
        Effect::Delete(i) => format!("Delete {i}"),
        Effect::RunNow { id, sample, workspace } => format!("RunNow {id} {sample} {}", workspace.as_deref().unwrap_or("any")),
        Effect::Forget(w) => format!("Forget {w}"),
        Effect::Resume(i) => format!("Resume {i}"),
        Effect::Focus(k) => format!("Focus {k}"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(effect).collect::<Vec<_>>())
}

const EVENTS: [&str; 21] = [
    "new", "edit a2", "close", "close changed", "keep", "discard", "saved", "ask delete a2", "confirm delete", "ask run a2", "pick sample 2", "pick workspace w2", "confirm run", "show output a2", "ask forget w2", "confirm forget", "ask resume a2", "confirm resume", "dismiss", "leave", "open",
];

#[test]
fn every_state_meets_every_event() {
    let editing = |i: Option<&str>| State::Editing { id: i.map(str::to_owned) };
    let table = machine_table::matrix(
        &EVENTS,
        &[
            ("closed", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing"]),
            ("browsing", &["Editing(new) [OpenEditor(new)]", "Editing(a2) [OpenEditor(a2)]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Deleting(a2)", IGNORED, "Running(a2, 0, w2)", IGNORED, IGNORED, IGNORED, "Output(a2)", "Forgetting(w2)", IGNORED, "Resuming(a2)", IGNORED, IGNORED, "Closed", IGNORED]),
            ("editing new", &[IGNORED, IGNORED, "Browsing [CloseEditor, Focus automations-new]", "Discarding(new)", IGNORED, IGNORED, "Browsing [CloseEditor, Focus automations-new]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Closed", "Browsing"]),
            ("editing a1", &[IGNORED, IGNORED, "Browsing [CloseEditor, Focus auto-row-a1]", "Discarding(a1)", IGNORED, IGNORED, "Browsing [CloseEditor, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Closed", "Browsing"]),
            ("discarding a1", &[IGNORED, IGNORED, IGNORED, IGNORED, "Editing(a1)", "Browsing [CloseEditor, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Editing(a1)", "Closed", "Browsing"]),
            ("deleting a1", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Delete a1, Focus auto-list]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing"]),
            ("running", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Running(a1, 2, w1)", "Running(a1, 1, w2)", "Browsing [RunNow a1 1 w1, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing"]),
            ("output", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing"]),
            ("forgetting", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Forget w1]", IGNORED, IGNORED, "Browsing", "Closed", "Browsing"]),
            ("resuming", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Resume a1, Focus auto-row-a1]", "Browsing [Focus auto-row-a1]", "Closed", "Browsing"]),
        ],
    );
    machine_table::check(Spec {
        what: "the Automations page",
        states: vec![
            ("closed", State::Closed),
            ("browsing", State::Browsing),
            ("editing new", editing(None)),
            ("editing a1", editing(Some("a1"))),
            ("discarding a1", State::Discarding { id: Some("a1".into()) }),
            ("deleting a1", State::Deleting { id: "a1".into() }),
            ("running", State::Running { id: "a1".into(), sample: 1, workspace: Some("w1".into()) }),
            ("output", State::Output { id: "a1".into() }),
            ("forgetting", State::Forgetting { workspace: "w1".into() }),
            ("resuming", State::Resuming { id: "a1".into() }),
        ],
        events: vec![
            ("new", Event::New),
            ("edit a2", Event::Edit { id: "a2".into() }),
            ("close", Event::Close { dirty: false }),
            ("close changed", Event::Close { dirty: true }),
            ("keep", Event::Keep),
            ("discard", Event::Discard),
            ("saved", Event::Saved),
            ("ask delete a2", Event::AskDelete { id: "a2".into() }),
            ("confirm delete", Event::ConfirmDelete),
            ("ask run a2", Event::AskRun { id: "a2".into(), workspace: Some("w2".into()) }),
            ("pick sample 2", Event::PickSample(2)),
            ("pick workspace w2", Event::PickWorkspace("w2".into())),
            ("confirm run", Event::ConfirmRun),
            ("show output a2", Event::ShowOutput { id: "a2".into() }),
            ("ask forget w2", Event::AskForget { workspace: "w2".into() }),
            ("confirm forget", Event::ConfirmForget),
            ("ask resume a2", Event::AskResume { id: "a2".into() }),
            ("confirm resume", Event::ConfirmResume),
            ("dismiss", Event::Dismiss),
            ("leave", Event::Leave),
            ("open", Event::Open),
        ],
        state_variant: variant,
        event_variant,
        state_variants: &["Closed", "Browsing", "Editing", "Discarding", "Deleting", "Running", "Output", "Forgetting", "Resuming"],
        event_variants: &[
            "New", "Edit", "Close", "Keep", "Discard", "Saved", "AskDelete", "ConfirmDelete", "AskRun", "PickSample", "PickWorkspace", "ConfirmRun", "ShowOutput", "AskForget", "ConfirmForget", "AskResume", "ConfirmResume", "Dismiss", "Leave", "Open",
        ],
        run,
        table: &table,
    });
}

fn go(s: &mut State, events: Vec<Event>) -> Vec<Effect> {
    events.into_iter().flat_map(|e| step(s, e)).collect()
}

#[test]
fn a_changed_form_asks_before_it_is_thrown_away_and_a_clean_one_does_not() {
    let mut s = State::Browsing;
    let effects = go(&mut s, vec![Event::Edit { id: "a1".into() }, Event::Close { dirty: true }, Event::Keep, Event::Close { dirty: true }, Event::Discard]);
    assert_eq!(effects, [Effect::OpenEditor(Some("a1".into())), Effect::CloseEditor, Effect::Focus("auto-row-a1".into())]);
    assert_eq!(s, State::Browsing);
    let effects = go(&mut s, vec![Event::New, Event::Close { dirty: false }]);
    assert_eq!(effects, [Effect::OpenEditor(None), Effect::CloseEditor, Effect::Focus("automations-new".into())]);
}

#[test]
fn deleting_and_running_do_nothing_until_confirmed_and_confirming_does_it_once() {
    let mut s = State::Browsing;
    assert!(go(&mut s, vec![Event::AskDelete { id: "a1".into() }, Event::Dismiss]).iter().all(|e| matches!(e, Effect::Focus(_))));
    let effects = go(&mut s, vec![Event::AskDelete { id: "a1".into() }, Event::ConfirmDelete, Event::ConfirmDelete]);
    assert_eq!(effects, [Effect::Delete("a1".into()), Effect::Focus("auto-list".into())], "a second confirm has nothing to confirm");
    let effects = go(&mut s, vec![Event::AskRun { id: "a1".into(), workspace: None }, Event::PickSample(3), Event::ConfirmRun, Event::ConfirmRun]);
    assert_eq!(effects, [Effect::RunNow { id: "a1".into(), sample: 3, workspace: None }, Effect::Focus("auto-row-a1".into())]);
}

#[test]
fn leaving_the_page_forgets_a_question_and_an_unsaved_edit_and_opening_it_starts_on_the_list() {
    for start in [vec![Event::New], vec![Event::AskDelete { id: "a".into() }], vec![Event::AskForget { workspace: "w".into() }], vec![Event::Edit { id: "a".into() }, Event::Close { dirty: true }], vec![Event::AskResume { id: "a".into() }]] {
        let mut s = State::Browsing;
        go(&mut s, start);
        assert_ne!(s, State::Browsing);
        assert!(step(&mut s, Event::Leave).is_empty());
        assert_eq!(s, State::Closed, "nothing is asked of a page that is not in front");
        assert!(step(&mut s, Event::New).is_empty() && s == State::Closed, "and it takes no press");
        assert!(step(&mut s, Event::Open).is_empty());
        assert_eq!(s, State::Browsing, "it opens on the list");
    }
}
