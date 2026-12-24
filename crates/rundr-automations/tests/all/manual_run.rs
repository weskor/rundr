//! "When I run it": an automation that never fires by itself and is run by a person, and the questions its script may ask (`ui.pick`, `ui.input`). What these keep from going wrong: a run nobody
//! started must never open a dialog, an agent's automation must not run before a person activates it, a shell command is still approved first, what a manual run sends is delivered under the
//! automation's rules, and a question is answered once.

use crate::common;

use common::*;
use rundr_automations::asking::{Form, Prompt};
use rundr_automations::engine::{By, Command, Input, Output};
use rundr_automations::model::{Outcome, Request, Source, Status};
use rundr_automations::report::Rest;
use rundr_automations::workspace::Workspace;
use serde_json::{Value, json};

fn request(v: Value) -> Request {
    serde_json::from_value(v).expect("a request")
}

fn make(h: &mut Harness, w: &Workspace, v: Value, source: Source) -> String {
    let created = h.engine.create(request(v), source, Some(&w.directory), &w.name, false, h.now).expect("created");
    h.run(created.outputs);
    created.definition.id
}

fn info(h: &Harness, w: &Workspace, id: &str) -> rundr_automations::model::Info {
    h.engine.list(&w.key).into_iter().find(|i| i.id == id).expect("listed")
}

fn setup() -> (Harness, Workspace) {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    (h, a)
}

fn by_hand(code: &str) -> Value {
    json!({ "name": "by hand", "mode": "enter", "trigger": { "type": "manual" }, "action": { "type": "code", "code": code } })
}

const ASKS: &str = "const range = await ui.pick({ title: 'Which range?', items: [{ id: 'day', title: 'Yesterday' }, { id: 'week', title: 'A week' }] }); if (!range) return; return { send: { prompt: 'Summarise since ' + range } }";

#[test]
fn a_manual_automation_never_fires_by_itself_and_a_run_by_hand_is_delivered_as_its_mode_says_never_forced() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand("return { send: { prompt: 'hello' } }"), Source::User);
    assert_eq!(info(&h, &a, &id).next_due_at, None, "no timer: nothing is due");
    h.advance(3 * 24 * 3600);
    h.forge(&a, vec![failed_event("test", "test", "e1")]);
    assert!(h.typed.is_empty(), "nothing runs by itself, however long, whatever happens");
    let out = h.engine.run_now(By::Window, &id, &a.key, None, h.now).unwrap();
    h.run(out);
    assert_eq!(h.typed.len(), 1);
    assert_eq!(h.typed[0].text, "hello");
    assert_eq!(h.typed[0].at, Rest::Idle, "the same delivery as an automation's: an agent at rest, `if: idle`, no `force` (the call has none)");
    assert_eq!(info(&h, &a, &id).status, Status::Active, "a manual run does not finish it");
    let last = h.engine.latest_run(&a.key, 0).expect("it ran");
    assert_eq!((last.failed, last.sent_to.as_deref()), (false, Some(h.typed[0].terminal.as_str())), "whose work the sidebar says is this run's");
    h.advance(61);
    let out = h.engine.run_now(By::Window, &id, &a.key, None, h.now).unwrap();
    h.run(out);
    assert_eq!(info(&h, &a, &id).run_count, 2, "it can be run again and again");
}

#[test]
fn an_automation_an_agent_made_cannot_be_run_until_a_person_resumes_it() {
    let (mut h, a) = setup();
    let by = Source::Agent { terminal: "t1".into(), name: "Claude Code".into() };
    let id = make(&mut h, &a, by_hand("return { send: { prompt: 'hello' } }"), by);
    assert_eq!(info(&h, &a, &id).status, Status::Paused);
    assert!(h.engine.run_now(By::Window, &id, &a.key, None, h.now).is_err(), "paused, with its banner");
    assert!(h.engine.run_now(By::Cli, &id, &a.key, None, h.now).is_err());
    assert!(h.typed.is_empty());
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    h.engine.run_now(By::Window, &id, &a.key, None, h.now).expect("a person resumed it");
}

#[test]
fn the_command_line_runs_only_a_manual_automation_and_its_script_cannot_ask() {
    let (mut h, a) = setup();
    let manual = make(&mut h, &a, by_hand(ASKS), Source::User);
    let timer = make(&mut h, &a, json!({ "name": "hourly", "trigger": { "type": "every", "every": "1 hour" }, "action": { "type": "code", "code": "return" } }), Source::User);
    let run = |id: &str| Command::RunNow { id: id.to_owned(), workspace: a.key.clone(), event: None };
    assert!(h.engine.command(By::Cli, run(&timer), h.now).is_err(), "the command line runs nothing else: running is the window's");
    let (_, out) = h.engine.command(By::Cli, run(&manual), h.now).expect("a manual one is run from the command line");
    h.run(out);
    assert!(h.fake.asked.borrow().is_empty(), "no question was opened for a process that is not known to be a person");
    let i = info(&h, &a, &manual);
    assert_eq!(i.last_outcome, Some(Outcome::Failed));
    assert!(i.last_output.unwrap().contains("never opens a question"));
    assert!(!Command::RunNow { id: manual, workspace: a.key.clone(), event: None }.allowed_by_cli(), "and a window's run needs its session token like every command that starts something");
}

#[test]
fn a_script_that_runs_by_itself_cannot_ask_and_nothing_is_sent() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, json!({ "name": "at night", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": ASKS } }), Source::User);
    h.forge(&a, vec![failed_event("test", "test", "e1")]);
    let i = info(&h, &a, &id);
    assert_eq!(i.last_outcome, Some(Outcome::Failed), "an unattended run that asks fails");
    assert!(i.last_output.as_deref().unwrap().contains("never opens a question"), "{:?}", i.last_output);
    assert!(h.fake.asked.borrow().is_empty() && h.typed.is_empty());
    // A timer's run is the same: nobody is there at 3 a.m.
    let timer = make(&mut h, &a, json!({ "name": "hourly", "trigger": { "type": "every", "every": "1 hour" }, "action": { "type": "code", "code": ASKS } }), Source::User);
    h.advance(3700);
    assert!(h.fake.asked.borrow().is_empty() && h.typed.is_empty());
    assert_eq!(info(&h, &a, &timer).last_outcome, Some(Outcome::Failed));
}

#[test]
fn a_run_a_person_started_asks_and_what_is_answered_is_what_the_script_sends() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand(ASKS), Source::User);
    h.fake.answers.borrow_mut().push_back(Ok(json!("week")));
    let out = h.engine.run_now(By::Window, &id, &a.key, None, h.now).unwrap();
    h.run(out);
    let asked = h.fake.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert!(matches!(&asked[0].form, Form::Pick { items, many: false } if items.len() == 2));
    assert_eq!(h.typed[0].text, "Summarise since week");
}

#[test]
fn a_cancelled_question_gives_the_script_null_and_a_run_that_sends_nothing() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand(ASKS), Source::User);
    h.fake.answers.borrow_mut().push_back(Ok(Value::Null));
    let out = h.engine.run_now(By::Window, &id, &a.key, None, h.now).unwrap();
    h.run(out);
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).last_outcome, Some(Outcome::Fired));
}

// ---- the question, in the engine: one table, the first answer wins ---------------------------------------------------------------------------------

fn prompt(wait: i64) -> Prompt {
    Prompt::from_args("pick", &json!({ "title": "Which range?", "items": [{ "id": "day", "title": "Yesterday" }, { "id": "week", "title": "A week" }], "timeout": wait / 1000 })).unwrap()
}

/// A run of a script that has been prepared by the host and is blocked in a question: the run's ticket.
fn waiting_run(h: &mut Harness, a: &Workspace, id: &str, wait: i64) -> u64 {
    let outputs = h.engine.run_now(By::Window, id, &a.key, None, h.now).unwrap();
    let ticket = outputs.iter().find_map(|o| if let Output::Prepare { ticket, .. } = o { Some(*ticket) } else { None }).expect("the run is prepared on a worker");
    let out = h.engine.handle(Input::Asked { id: "q1".into(), ticket, now: h.now, prompt: prompt(wait) });
    h.run(out);
    ticket
}

#[test]
fn a_question_is_shown_while_the_run_waits_answered_once_and_the_first_answer_wins() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand(ASKS), Source::User);
    let ticket = waiting_run(&mut h, &a, &id, 600_000);
    let waiting = h.engine.asking();
    assert_eq!((waiting.len(), waiting[0].id.as_str(), waiting[0].automation.as_str()), (1, "q1", id.as_str()));
    let note = h.engine.live().workspaces[&a.key].notes[&id].clone();
    assert!(note.contains("Waiting for your answer: Which range?"), "{note}");
    let answer = |value: Value| Command::Answer { prompt: "q1".into(), value: Some(value) };
    assert!(h.engine.command(By::Window, answer(json!("fortnight")), h.now).is_err(), "a window cannot make the script believe in a choice that was not offered");
    assert_eq!(h.engine.asking().len(), 1, "and the question stays");
    let (_, out) = h.engine.command(By::Window, answer(json!("day")), h.now).expect("the first answer");
    assert!(out.iter().any(|o| matches!(o, Output::Answered { prompt, result } if prompt == "q1" && *result == Ok(json!("day")))));
    assert!(h.engine.asking().is_empty());
    assert!(h.engine.command(By::Window, answer(json!("week")), h.now).is_err(), "a second window's answer finds it gone: the script has one answer");
    // The worker goes on and ends: the run is committed as any run.
    let prepared = rundr_automations::run::Prepared { send: None, state: None, done: false, logs: None };
    let out = h.engine.handle(Input::Prepared { ticket, now: h.now, result: Ok(prepared) });
    h.run(out);
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

#[test]
fn a_question_nobody_answers_ends_the_run_in_its_time_with_nobody_answered() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand(ASKS), Source::User);
    waiting_run(&mut h, &a, &id, 5_000);
    assert_eq!(h.engine.next_wake(), Some(h.now + 5_000), "the engine wakes for the deadline: an idle engine does not poll");
    let out = h.engine.handle(Input::Tick { now: h.now + 4_999 });
    assert!(!out.iter().any(|o| matches!(o, Output::Answered { .. })));
    let out = h.engine.handle(Input::Tick { now: h.now + 5_000 });
    assert!(out.iter().any(|o| matches!(o, Output::Answered { prompt, result: Err(why) } if prompt == "q1" && why.contains("nobody answered"))));
    assert!(h.engine.asking().is_empty());
}

#[test]
fn pausing_the_automation_lets_go_of_its_question() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, by_hand(ASKS), Source::User);
    waiting_run(&mut h, &a, &id, 600_000);
    let out = h.engine.pause(&id, None, h.now).unwrap();
    assert!(!out.is_empty());
    let out = h.engine.handle(Input::Tick { now: h.now + 1 });
    assert!(out.iter().any(|o| matches!(o, Output::Answered { result: Err(_), .. })), "the worker is told, so it does not wait for ever");
    assert!(h.engine.asking().is_empty());
}

#[test]
fn a_question_from_a_run_nobody_started_is_refused_even_if_a_script_got_it_through() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, json!({ "name": "evt", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": "return" } }), Source::User);
    let sample = rundr_automations::events::sample("forge", "checks.failed", None, h.now).unwrap();
    // Not carried out: the run's ticket, as the engine made it for an event's run.
    let outputs = h.engine.handle(Input::Forge { workspace: a.key.clone(), now: h.now, events: vec![sample] });
    let ticket = outputs.iter().find_map(|o| if let Output::Prepare { ticket, .. } = o { Some(*ticket) } else { None }).expect("prepared");
    let out = h.engine.handle(Input::Asked { id: "q9".into(), ticket, now: h.now, prompt: prompt(600_000) });
    assert!(out.iter().any(|o| matches!(o, Output::Answered { result: Err(why), .. } if why.contains("never opens a question"))));
    assert!(h.engine.asking().is_empty(), "nothing is shown to any window");
    let _ = id;
}

#[test]
fn a_shell_command_run_by_hand_still_needs_the_setting_and_the_persons_approval_of_that_exact_command() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, json!({ "name": "build", "trigger": { "type": "manual" }, "action": { "type": "shell", "command": "make" } }), Source::User);
    let run = |h: &mut Harness| {
        let out = h.engine.run_now(By::Window, &id, &a.key, None, h.now).unwrap();
        h.run(out);
    };
    run(&mut h);
    assert!(h.shells.is_empty(), "Allow shell actions is off");
    assert!(info(&h, &a, &id).last_output.unwrap().contains("shell actions are off"));
    let mut settings = h.engine.settings().clone();
    settings.allow_shell = true;
    let out = h.engine.apply_settings(settings, h.now).unwrap();
    h.run(out);
    run(&mut h);
    assert!(h.shells.is_empty(), "the command was never approved");
    assert!(info(&h, &a, &id).last_output.unwrap().contains("has not been approved"));
    h.engine.approve_shell(&id, h.now).unwrap();
    run(&mut h);
    assert_eq!(h.shells.len(), 1, "approved: it runs, as any run of it would");
}
