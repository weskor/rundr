//! The page's transitions: every state against every event (the table, checked whole by `machine_table`), then the sequences a person goes through.

use super::mode::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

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
        State::Trying { .. } => "Trying",
        State::Describing => "Describing",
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
        Event::Describe => "Describe",
        Event::Described => "Described",
        Event::AskTry { .. } => "AskTry",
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
        State::Trying { id, sample } => format!("Trying({id}, {sample})"),
        State::Describing => "Describing".to_owned(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::OpenEditor(i) => format!("OpenEditor({})", id(i)),
        Effect::CloseEditor => "CloseEditor".to_owned(),
        Effect::AskAgent => "AskAgent".to_owned(),
        Effect::Try { id, sample } => format!("Try {id} {sample}"),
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

const EVENTS: [&str; 24] = [
    "new", "edit a2", "close", "close changed", "keep", "discard", "saved", "ask delete a2", "confirm delete", "ask run a2", "pick sample 2", "pick workspace w2", "confirm run", "show output a2", "ask forget w2", "confirm forget", "ask resume a2", "confirm resume", "dismiss", "leave", "open", "describe", "described", "ask try a2",
];

#[test]
fn every_state_meets_every_event() {
    let editing = |i: Option<&str>| State::Editing { id: i.map(str::to_owned) };
    let table = machine_table::matrix(
        &EVENTS,
        &[
            ("closed", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing", IGNORED, IGNORED, IGNORED]),
            ("browsing", &["Editing(new) [OpenEditor(new)]", "Editing(a2) [OpenEditor(a2)]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Deleting(a2)", IGNORED, "Running(a2, 0, w2)", IGNORED, IGNORED, IGNORED, "Output(a2)", "Forgetting(w2)", IGNORED, "Resuming(a2)", IGNORED, IGNORED, "Closed", IGNORED, "Describing", IGNORED, "Trying(a2, 0) [Try a2 0]"]),
            ("editing new", &[IGNORED, IGNORED, "Browsing [CloseEditor, Focus automations-new]", "Discarding(new)", IGNORED, IGNORED, "Browsing [CloseEditor, Focus automations-new]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("editing a1", &[IGNORED, IGNORED, "Browsing [CloseEditor, Focus auto-row-a1]", "Discarding(a1)", IGNORED, IGNORED, "Browsing [CloseEditor, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("discarding a1", &[IGNORED, IGNORED, IGNORED, IGNORED, "Editing(a1)", "Browsing [CloseEditor, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Editing(a1)", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("deleting a1", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Delete a1, Focus auto-list]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("running", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Running(a1, 2, w1)", "Running(a1, 1, w2)", "Browsing [RunNow a1 1 w1, Focus auto-row-a1]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("output", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("forgetting", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Forget w1]", IGNORED, IGNORED, "Browsing", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("resuming", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Resume a1, Focus auto-row-a1]", "Browsing [Focus auto-row-a1]", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("trying", &[IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Trying(a1, 2) [Try a1 2]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus auto-row-a1]", "Closed", "Browsing", IGNORED, IGNORED, IGNORED]),
            ("describing", &["Editing(new) [OpenEditor(new)]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, "Browsing [Focus automations-new]", "Closed", "Browsing", IGNORED, "Browsing [AskAgent, Focus automations-new]", IGNORED]),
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
            ("trying", State::Trying { id: "a1".into(), sample: 1 }),
            ("describing", State::Describing),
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
            ("describe", Event::Describe),
            ("described", Event::Described),
            ("ask try a2", Event::AskTry { id: "a2".into() }),
        ],
        state_variant: variant,
        event_variant,
        state_variants: &["Closed", "Browsing", "Editing", "Discarding", "Deleting", "Running", "Output", "Forgetting", "Resuming", "Trying", "Describing"],
        event_variants: &[
            "New", "Edit", "Close", "Keep", "Discard", "Saved", "AskDelete", "ConfirmDelete", "AskRun", "PickSample", "PickWorkspace", "ConfirmRun", "ShowOutput", "AskForget", "ConfirmForget", "AskResume", "ConfirmResume", "Dismiss", "Leave", "Open", "Describe", "Described", "AskTry",
        ],
        run,
        table: &table,
    });
}

