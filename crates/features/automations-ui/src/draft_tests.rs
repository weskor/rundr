//! The form's rules: what each family of trigger makes, what an instruction may name, the explicit choice that presses Enter, the approval of a command, a timer that does not read, and
//! what counts as a change.

use rundr_automations::model::{Action, Mode, Scope, Target, Trigger};
use rune::TextEdit;
use serde_json::json;

use super::draft::{Draft, Family, Field, Kind, Where, kind_rows};

const NOW: i64 = 1_789_380_000_000;

fn text(t: &str) -> TextEdit {
    TextEdit::new(t)
}

/// A form that is valid as it stands: a name, an instruction, the default trigger (a pipeline fails).
fn valid() -> Draft {
    let mut d = Draft::new(None, Mode::Wait, "UTC");
    d.name = text("Fix it");
    d.instruction = text("Job {job} failed in {stage}. Fix it.");
    d
}

fn problems(d: &Draft) -> Vec<(Field, String)> {
    d.request().err().unwrap_or_default().into_iter().map(|p| (p.field, p.text)).collect()
}

#[test]
fn ticking_a_kind_of_another_source_starts_the_list_over_and_the_list_keeps_the_catalogues_order() {
    let mut d = valid();
    d.kinds.clear();
    d.tick("forge.conflicts");
    d.tick("forge.checks.failed");
    assert_eq!(d.kinds, ["forge.checks.failed", "forge.conflicts"], "the saved list reads the same however it was ticked");
    d.tick("agent.stopped");
    assert_eq!(d.kinds, ["agent.stopped"], "one trigger names one source's events");
    d.tick("agent.stopped");
    assert!(d.kinds.is_empty());
    assert_eq!(problems(&d), [(Field::Trigger, "Tick at least one event".to_owned())]);
}

#[test]
fn every_kind_the_sources_offer_has_a_checkbox() {
    let rows = kind_rows();
    assert_eq!(rows.len(), rundr_automations::events::CATALOGUE.len());
    assert!(rows.iter().all(|(id, label, _)| id.contains('.') && !label.is_empty()), "{rows:?}");
}

#[test]
fn the_event_family_makes_one_trigger_with_the_ticked_kinds_and_the_numbers_they_take() {
    let mut d = valid();
    d.kinds = vec![];
    d.tick("forge.checks.failed");
    d.tick("forge.review.changed");
    d.review = super::draft::Review::ChangesRequested;
    let Ok(Trigger::Event { server, event, args }) = d.trigger() else { panic!("an event trigger") };
    assert_eq!((server.as_str(), event.as_str()), ("forge", "checks.failed,review.changed"));
    assert_eq!(args.unwrap().get("state"), Some(&json!("changes_requested")));

    let mut idle = valid();
    idle.kinds = vec![];
    idle.tick("agent.idle");
    idle.idle_minutes = text("20");
    let Ok(Trigger::Event { args, .. }) = idle.trigger() else { panic!("an event trigger") };
    assert_eq!(args.unwrap().get("minutes"), Some(&json!(20)));
    idle.idle_minutes = text("soon");
    assert_eq!(problems(&idle)[0].0, Field::Trigger, "idle minutes are a whole number");

    let mut behind = valid();
    behind.kinds = vec![];
    behind.tick("git.behind");
    behind.behind_by = text("5");
    let Ok(Trigger::Event { server, args, .. }) = behind.trigger() else { panic!("an event trigger") };
    assert_eq!(server, "git");
    assert_eq!(args.unwrap().get("by"), Some(&json!(5)));
}

#[test]
fn the_timer_families_make_their_triggers_and_a_zone_and_say_the_next_three_runs() {
    let mut d = valid();
    d.instruction = text("Check the build and say whether it is green.");
    d.family = Family::Cron;
    d.cron = text("0 9 * * 1-5");
    d.tz = text("Europe/Berlin");
    assert!(matches!(d.trigger(), Ok(Trigger::Cron { cron, tz }) if cron == "0 9 * * 1-5" && tz.as_deref() == Some("Europe/Berlin")));
    assert!(d.request().is_ok(), "{:?}", problems(&d));
    let runs = d.next_runs(NOW);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(runs.iter().all(|r| r.contains("09:00")), "{runs:?}");

    d.family = Family::Every;
    d.every = text("2 hours");
    assert!(matches!(d.trigger(), Ok(Trigger::Every { every, .. }) if every == "2 hours"));
    assert!(d.request().is_ok(), "{:?}", problems(&d));

    d.family = Family::At;
    d.at = text("2030-01-01T09:00");
    assert!(matches!(d.trigger(), Ok(Trigger::At { at, .. }) if at == "2030-01-01T09:00"));
    assert_eq!(d.next_runs(NOW).len(), 1, "a once timer has one run");
}

#[test]
fn a_timer_that_does_not_read_is_an_error_under_its_field_and_has_no_runs() {
    let mut d = valid();
    d.family = Family::Cron;
    d.cron = text("61 * * * *");
    let found = problems(&d);
    assert!(found.iter().any(|(f, _)| *f == Field::Timer), "{found:?}");
    assert!(d.next_runs(NOW).is_empty());
    d.cron = text("");
    assert_eq!(problems(&d)[0].0, Field::Timer);
    d.family = Family::Every;
    d.every = text("5 seconds");
    assert!(problems(&d).iter().any(|(f, t)| *f == Field::Timer && t.to_lowercase().contains("minute")), "{:?}", problems(&d));
}

#[test]
fn a_message_with_conditions_is_saved_as_the_script_they_write_and_one_without_as_a_prompt() {
    let mut d = valid();
    assert!(matches!(d.request().unwrap().action, Action::Prompt { .. }));
    d.conds.job = (true, text("lint"));
    d.conds.per_hour = (true, text("2"));
    let Action::Code { code, .. } = d.request().unwrap().action else { panic!("a script") };
    assert!(code.contains("jobMatches(\"lint\")") && code.contains("atMostPerHour(2)"), "{code}");
    d.conds.per_hour = (true, text("many"));
    assert_eq!(problems(&d)[0].0, Field::Conditions);
}

#[test]
fn an_instruction_may_name_the_fields_of_its_events_and_no_others() {
    let mut d = valid();
    assert!(d.request().is_ok());
    d.instruction = text("Look at {nonsense}");
    let found = problems(&d);
    assert_eq!(found[0].0, Field::Instruction);
    assert!(found[0].1.contains("nonsense"), "{found:?}");
    // A field of another source's event is not offered either.
    d.instruction = text("It is {status}");
    assert_eq!(problems(&d)[0].0, Field::Instruction, "a pipeline's events have no {{status}}");
    d.kinds = vec!["agent.idle".to_owned()];
    assert!(d.request().is_ok(), "{:?}", problems(&d));
    assert!(d.fields().iter().any(|(n, _)| *n == "status") && d.fields().iter().all(|(n, _)| *n != "job"));
    assert!(d.fields().iter().all(|(n, _)| *n != "clause"), "the old one-liner is not offered");
}

#[test]
fn pressing_enter_for_the_person_needs_their_explicit_choice_in_the_form() {
    let mut d = valid();
    d.mode = Mode::Enter;
    let found = problems(&d);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, Field::Mode);
    assert!(found[0].1.contains("yourself"), "{found:?}");
    d.enter_chosen = true;
    assert!(d.request().is_ok());
    // Nobody to press Enter for: nothing to choose.
    d.enter_chosen = false;
    d.to = Where::Notify;
    assert!(d.request().is_ok());
}

#[test]
fn a_form_opened_on_an_automation_that_already_presses_enter_keeps_that_choice_and_a_new_one_never_has_it() {
    assert!(!Draft::new(None, Mode::Enter, "UTC").enter_chosen, "the Settings' default mode is not a choice");
    let mut d = valid();
    d.mode = Mode::Enter;
    d.enter_chosen = true;
    let tmp = rundr_testkit::tmp::Tmp::new("draft-enter");
    let mut engine = rundr_automations::engine::Engine::open(rundr_automations::store::Store::open(tmp.path()), NOW, Some("UTC".to_owned()));
    let definition = engine.create(d.request().unwrap(), rundr_automations::model::Source::User, None, "alpha", false, NOW).expect("created").definition;
    assert!(Draft::of(&definition, "UTC").enter_chosen);
}

#[test]
fn a_command_is_saved_only_with_its_approval_ticked() {
    let mut d = valid();
    d.kind = Kind::Shell;
    d.shell = text("make test");
    let found = problems(&d);
    assert_eq!(found[0].0, Field::Shell);
    assert!(found[0].1.contains("make test"));
    d.shell_approved = true;
    assert!(matches!(d.request().unwrap().action, Action::Shell { command } if command == "make test"));
}

#[test]
fn a_one_workspace_automation_needs_its_workspace_and_a_global_one_has_no_folder() {
    let mut d = valid();
    d.scope = Scope::Workspace;
    assert_eq!(problems(&d)[0].0, Field::Scope);
    d.directory = Some("/work/rundr".to_owned());
    assert_eq!(d.request().unwrap().directory.as_deref(), Some("/work/rundr"));
    d.scope = Scope::All;
    assert_eq!(d.request().unwrap().directory, None);
}

#[test]
fn where_it_goes_is_the_target_of_the_action() {
    let mut d = valid();
    d.to = Where::Fresh("claude".to_owned());
    assert!(matches!(d.request().unwrap().action, Action::Prompt { to: Some(Target::Subagent { subagent }), .. } if subagent == "claude"));
    d.to = Where::Notify;
    assert!(matches!(d.request().unwrap().action, Action::Prompt { to: Some(Target::Notify { notify: true }), .. }));
    d.to = Where::Existing;
    assert!(matches!(d.request().unwrap().action, Action::Prompt { to: None, .. }));
}

#[test]
fn the_snapshot_changes_with_the_form_and_only_with_it() {
    let mut d = valid();
    let first = d.snapshot();
    assert_eq!(first, d.clone().snapshot());
    d.instruction = text("Something else.");
    assert_ne!(first, d.snapshot());
    d.instruction = text("Job {job} failed in {stage}. Fix it.");
    assert_eq!(first, d.snapshot(), "put back, it is what it was");
    d.tick("forge.conflicts");
    assert_ne!(first, d.snapshot());
}

#[test]
fn a_script_with_arguments_that_are_not_json_says_so_under_the_arguments() {
    let mut d = valid();
    d.kind = Kind::Script;
    d.script = text("return;");
    d.args = text("{ nope");
    assert_eq!(problems(&d)[0].0, Field::Args);
    d.args = text("{ \"limit\": 3 }");
    assert!(d.request().is_ok(), "{:?}", problems(&d));
}
