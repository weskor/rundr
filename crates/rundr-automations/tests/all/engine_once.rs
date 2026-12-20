//! Every command to the engine is idempotent by a request id (`rundr_automations::once`): the same id again is answered with the first answer and nothing is done twice, through an engine's restart too.
//! "Try again" after a timeout (the window cannot know whether the engine did it) must never make a second automation, type a second time, run a shell command twice, or approve what it was not
//! asked to; and an engine that stopped between beginning a command and finishing it answers a retry "it may have been done" and does nothing.

use crate::common;

use common::*;
use rundr_automations::engine::{By, Command, HeldAction, Reply};
use rundr_automations::lease;
use rundr_automations::model::{Request, Settings, Source};
use rundr_automations::once::{self, KEPT_FOR, KEPT_MAX, Table};
use rundr_automations::workspace::Workspace;
use serde_json::{Value, json};

fn request(v: Value) -> Request {
    serde_json::from_value(v).expect("a request")
}

/// The command as the window sends it, under the request id `id`: what the engine answered, with what it asks carried out.
fn ask(h: &mut Harness, command: Command, id: &str) -> Result<Reply, String> {
    let (reply, outputs) = h.engine.command_once(By::Window, command, Some(id), h.now)?;
    h.run(outputs);
    Ok(reply)
}

fn create(a: &Workspace, name: &str) -> Command {
    let request = request(json!({ "name": name, "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Fix {job}." }, "mode": "wait" }));
    Command::Create { request, source: Source::User, directory: Some(a.directory.clone()), workspace_name: a.name.clone(), paused: false }
}

fn made(reply: Reply) -> String {
    match reply {
        Reply::Created { definition } => definition.id,
        Reply::Done | Reply::Shown { .. } | Reply::Waiting { .. } => panic!("the engine said what it made"),
    }
}

/// The shell command the person approved, exactly.
fn approval(h: &Harness, id: &str) -> Option<String> {
    h.engine.definitions().iter().find(|d| d.id == id).and_then(|d| d.shell_approved.clone())
}

fn engine_dir(h: &Harness) -> std::path::PathBuf {
    lease::dir_of(h.store().root())
}

#[test]
fn a_retried_create_makes_one_automation_even_after_the_engine_restarted() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let first = made(ask(&mut h, create(&a, "fix it"), "w1-1").expect("created"));
    assert_eq!(h.engine.definitions().len(), 1);
    // The window timed out and asks again with the same id: the same automation, none more.
    assert_eq!(made(ask(&mut h, create(&a, "fix it"), "w1-1").expect("answered")), first);
    assert_eq!(h.engine.definitions().len(), 1, "one automation");
    // An engine restart between the attempt and the retry: the id was kept with the engine's files.
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    assert_eq!(made(ask(&mut h, create(&a, "fix it"), "w1-1").expect("answered")), first);
    assert_eq!(h.engine.definitions().len(), 1, "still one");
    // Another press is another request: another automation.
    ask(&mut h, create(&a, "fix it"), "w1-2").expect("created");
    assert_eq!(h.engine.definitions().len(), 2);
}

#[test]
fn a_retried_send_of_a_held_message_types_once_and_a_retry_after_a_restart_types_nothing() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    ask(&mut h, create(&a, "fix it"), "w1-1").expect("created");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    let send = || Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action: HeldAction::Send };
    ask(&mut h, send(), "w1-2").expect("sent");
    assert_eq!(h.held_sent.len(), 1, "typed once");
    // Another message is held meanwhile (the person has not seen it): a late retry of the first Send must not send it.
    h.forge(&a, vec![failed_event("unit", "test", "e2")]);
    assert_eq!(h.engine.held_for("t1").map(|v| v.items.len()), Some(1));
    ask(&mut h, send(), "w1-2").expect("answered");
    assert_eq!(h.held_sent.len(), 1, "the retry typed nothing, and not the message that is held now");
    assert_eq!(h.engine.held_for("t1").map(|v| v.items.len()), Some(1), "it is still held for the person");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    ask(&mut h, send(), "w1-2").expect("answered");
    assert_eq!(h.held_sent.len(), 1, "nor after a restart");
    // A new press is a new request: it sends what is held now.
    ask(&mut h, send(), "w1-3").expect("sent");
    assert_eq!(h.held_sent.len(), 2);
}

#[test]
fn a_send_whose_answer_was_lost_with_the_engine_is_not_typed_again_by_the_retry() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    ask(&mut h, create(&a, "fix it"), "w1-1").expect("created");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    // The core is still waiting for the person's draft when the engine stops: the call was made, not answered.
    h.send_unanswered = true;
    let send = || Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action: HeldAction::Send };
    ask(&mut h, send(), "w1-2").expect("asked");
    h.send_unanswered = false;
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    ask(&mut h, send(), "w1-2").expect("the retry is answered");
    assert!(h.held_sent.is_empty(), "the retry typed nothing: {:?}", h.held_sent);
    let held = h.engine.held_for("t1").expect("kept");
    assert!(held.failure.as_deref().is_some_and(|f| f.contains("look at the terminal before sending it again")), "{:?}", held.failure);
}

#[test]
fn a_command_that_was_begun_and_never_finished_may_have_happened_so_a_retry_does_nothing_for_what_cannot_be_undone() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = made(ask(&mut h, create(&a, "fix it"), "w1-1").expect("created"));
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    // The engine stopped after writing "about to" and before it was done, for a creation, a typing and a pause.
    let mut table = Table::default();
    for request in ["crashed-create", "crashed-send", "crashed-pause"] {
        table.begin(request, h.now);
    }
    table.write(&engine_dir(&h)).expect("the table");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    assert_eq!(ask(&mut h, create(&a, "other"), "crashed-create"), Err(once::MAY_HAVE_BEEN_MADE.to_owned()));
    assert_eq!(h.engine.definitions().len(), 1, "nothing was made");
    let send = Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action: HeldAction::Send };
    assert_eq!(ask(&mut h, send, "crashed-send"), Err(once::MAY_HAVE_BEEN_SENT.to_owned()));
    assert!(h.held_sent.is_empty(), "nothing was sent");
    // A pause does the same thing twice: it is simply done.
    ask(&mut h, Command::Pause { id: id.clone(), workspace: None }, "crashed-pause").expect("done");
    assert!(h.engine.list(&a.key).into_iter().any(|i| i.id == id && i.status == rundr_automations::model::Status::Paused));
}

/// The done list of an engine from before the board left holds answers of the board (`"reply": "board"`). The engine that starts on that file keeps every id, the ones that were begun and never finished
/// among them: it must not read the file as empty, or the retry of a creation that may have been made would make a second one. An answer it cannot read (the board's, or one of a newer engine) keeps
/// its id without the answer: done once, so its retry is refused. What has no id is left out.
#[test]
fn a_done_list_with_an_answer_of_the_board_in_it_keeps_every_other_id() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let now = h.now;
    let file = json!({ "entries": [
        { "id": "old-1", "at": now, "reply": { "reply": "board", "answer": { "kind": "created", "task": "t1" } } },
        { "id": "crashed-create", "at": now },
        { "id": "done-pause", "at": now, "reply": { "reply": "done" } },
        { "id": "newer-create", "at": now, "reply": { "reply": "of-a-newer-engine", "made": 7 } },
        { "at": now, "reply": { "reply": "done" } },
    ] });
    std::fs::create_dir_all(engine_dir(&h)).expect("the folder");
    std::fs::write(engine_dir(&h).join(once::FILE), file.to_string()).expect("the file");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    let read = Table::read(&engine_dir(&h));
    assert_eq!(read.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["old-1", "crashed-create", "done-pause", "newer-create"], "every id stays; only what has none is left out");
    assert_eq!(ask(&mut h, create(&a, "fix it"), "crashed-create"), Err(once::MAY_HAVE_BEEN_MADE.to_owned()));
    assert_eq!(ask(&mut h, create(&a, "fix it"), "newer-create"), Err(once::MAY_HAVE_BEEN_MADE.to_owned()), "done once by another engine: not made a second time");
    assert!(h.engine.definitions().is_empty(), "nothing was made");
    assert_eq!(ask(&mut h, create(&a, "fix it"), "w2-1").map(made).map(|_| ()), Ok(()), "and the engine takes new commands, and writes the file again");
    let written = std::fs::read_to_string(engine_dir(&h).join(once::FILE)).expect("written");
    assert!(!written.contains("board") && !written.contains("of-a-newer-engine"), "the answers it could not read are not written back: {written}");
    assert!(["old-1", "crashed-create", "done-pause", "newer-create"].iter().all(|id| written.contains(id)), "{written}");
}

#[test]
fn a_retried_run_now_runs_the_shell_command_once_and_a_late_retry_of_an_approval_does_not_approve_what_it_was_not_asked() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    h.engine.set_settings(Settings { allow_shell: true, ..Settings::default() }).expect("settings");
    let shell = |command: &str| request(json!({ "name": "build", "trigger": { "type": "every", "every": "1 hour" }, "action": { "type": "shell", "command": command } }));
    let id = made(ask(&mut h, Command::Create { request: shell("make test"), source: Source::User, directory: Some(a.directory.clone()), workspace_name: a.name.clone(), paused: false }, "w1-1").expect("created"));
    ask(&mut h, Command::ApproveShell { id: id.clone() }, "w1-2").expect("approved");
    let run = || Command::RunNow { id: id.clone(), workspace: a.key.clone(), event: None };
    ask(&mut h, run(), "w1-3").expect("run");
    ask(&mut h, run(), "w1-3").expect("answered");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    ask(&mut h, run(), "w1-3").expect("answered");
    assert_eq!(h.shells.len(), 1, "the shell command ran once: {:?}", h.shells);
    // The command is edited (it must be approved again), and then the old approval's retry arrives: it approves nothing.
    h.engine.update(&id, shell("make deploy"), Source::User, &a.name, h.now).expect("updated");
    assert_eq!(ask(&mut h, Command::ApproveShell { id: id.clone() }, "w1-2").map(|_| ()), Ok(()));
    let approved = approval(&h, &id);
    assert_ne!(approved.as_deref(), Some("make deploy"), "the retry did not approve the new command");
    // A new press of Approve (a new id) does.
    ask(&mut h, Command::ApproveShell { id: id.clone() }, "w1-4").expect("approved");
    assert_eq!(approval(&h, &id).as_deref(), Some("make deploy"));
}

#[test]
fn a_refused_command_is_forgotten_so_a_retry_after_the_cause_is_gone_is_done() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = made(ask(&mut h, create(&a, "fix it"), "w1-1").expect("created"));
    ask(&mut h, Command::Delete { id: id.clone() }, "w1-2").expect("deleted");
    // Pausing what is not there is refused; a refusal did nothing, so it is not remembered as done.
    let pause = || Command::Pause { id: id.clone(), workspace: None };
    assert!(ask(&mut h, pause(), "w1-3").is_err());
    assert!(Table::read(&engine_dir(&h)).entries.iter().all(|e| e.id != "w1-3"));
}

#[test]
fn the_ids_are_kept_for_a_day_and_for_256_commands() {
    let mut table = Table::default();
    let reply = Reply::Done;
    for i in 0..(KEPT_MAX + 40) {
        table.finish(&format!("r{i}"), &reply, 1_000 + i as i64);
    }
    table.prune(2_000);
    assert_eq!(table.entries.len(), KEPT_MAX, "the oldest go");
    assert!(table.done("r0").is_none() && table.done(&format!("r{}", KEPT_MAX + 39)).is_some());
    table.prune(1_000 + KEPT_FOR + 100);
    assert!(table.entries.len() < KEPT_MAX, "and what is older than a day: {} left", table.entries.len());
    assert!(table.done(&format!("r{}", KEPT_MAX + 39)).is_some() || KEPT_FOR < 1_000);
}
