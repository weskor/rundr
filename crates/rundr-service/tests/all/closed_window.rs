//! Nothing here has a window: the agents live in the fake core and the engine watches and sends. Each test is one rule that must hold when no person is looking: what is handed the core, what is not,
//! what waits for a person and what is said to them.

use rundr_automations::engine::{By, Command, HeldAction};
use rundr_automations::model::{Action, Mode, Source, Status, Trigger};
use rundr_automations::scene_agent::SceneAgent;

use crate::common::*;

/// An unattended message to an agent at rest is **one** `terminal.send`: `if: "idle"` for `idle`, never `force`, one plain line as a caller that is not a terminal.
#[test]
fn a_message_for_an_idle_agent_is_one_send_with_if_idle_never_force_and_the_agent_gets_it_with_no_window() {
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Enter);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(8.0, |l| l.agent("t1").lock().unwrap().submitted.len() == 1), "the agent got it: {:?}", lab.said.lines());
    let calls = lab.sends();
    assert_eq!(calls.len(), 1, "one call: {calls:?}");
    let call = &calls[0];
    assert_eq!((call.terminal.as_str(), call.only_if.as_deref(), call.force, call.wait), ("t1", Some("idle"), false, false), "`if: idle`, never `force`: {call:?}");
    assert!(call.caller.as_deref().is_some_and(|c| c.starts_with("rundr-")), "{:?}", call.caller);
    assert!(call.text.starts_with("Look at [job]. "), "the instruction, then the event as data: {:?}", call.text);
    assert!(call.text.chars().all(|c| !c.is_control()), "one plain line: {:?}", call.text);
    assert_eq!((lab.fake.viewers("t1"), lab.fake.focus_frames("t1")), (0, 0), "the engine attached to nothing and took no focus");
    assert!(lab.until(5.0, |l| l.history("rundr").len() == 1), "the run is in the history");
    let run = lab.history("rundr").pop().unwrap();
    assert_eq!((run.to.as_deref(), run.delivered.as_ref().and_then(|d| d.status.as_deref())), (Some("t1"), Some("idle")), "the history keeps what the core said");
    assert!(lab.said.has("sent") && lab.said.has("t1"), "and the log says so: {:?}", lab.said.lines());
}

/// The core's record decides, word by word: nothing is called where the agent is not at rest, never reported, or is no agent.
#[test]
fn an_unattended_message_is_never_sent_to_a_working_blocked_or_never_reported_agent_nor_to_a_shell() {
    for word in ["working", "blocked", "error", "pondering"] {
        let mut lab = lab();
        lab.fake.report("t1", "claude-code", word);
        lab.start();
        let id = lab.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Enter);
        lab.run_now("rundr", &id, "e1");
        lab.advance(3_000);
        lab.quiet(600);
        assert!(lab.sends().is_empty(), "{word}: no call was made");
        assert!(lab.until(5.0, |l| l.said.has("waiting") && l.said.has("Claude Code")), "{word}: the log says why it waits: {:?}", lab.said.lines());
    }
    // An agent program that never reported: the core has no status, rundr cannot tell where it is.
    let mut lab = lab();
    lab.fake.add_terminal("t9", &["claude"], "/work/rundr", serde_json::json!({ "herdr.space": "sp1", "herdr.tab": "tab9" }));
    lab.fake.report("t1", "claude-code", "working");
    lab.start();
    let id = lab.make("rundr", "Look", checks_failed(), prompt("Look."), Mode::Enter);
    lab.run_now("rundr", &id, "e1");
    lab.quiet(600);
    assert!(lab.sends().is_empty(), "a terminal that never reported is not called");
    // A shell: not an agent.
    let mut lab = crate::common::lab();
    lab.start();
    let id = lab.make("herdr-core", "Look", checks_failed(), prompt("Look."), Mode::Enter);
    // herdr-core has t2 (an agent, idle) and t3 (a shell): the message goes to the agent, never the shell.
    lab.run_now("herdr-core", &id, "e1");
    assert!(lab.until(8.0, |l| !l.sends().is_empty()), "{:?}", lab.said.lines());
    assert!(lab.sends().iter().all(|c| c.terminal != "t3"), "never the shell: {:?}", lab.sends());
}

/// A screen that asks something a sent line could answer holds the message even when the record says `idle`; answered, it goes.
#[test]
fn an_agent_whose_screen_asks_a_question_is_not_sent_to_even_when_its_report_says_idle_and_is_when_it_is_answered() {
    let mut lab = lab();
    lab.agent("t1").lock().unwrap().asking = true;
    lab.fake.paint("t1", lab.agent("t1").lock().unwrap().paint().into_bytes());
    lab.start();
    let id = lab.make("rundr", "Look", checks_failed(), prompt("Look at {job}."), Mode::Enter);
    lab.run_now("rundr", &id, "e1");
    for _ in 0..4 {
        lab.advance(6_000);
        lab.quiet(100);
    }
    assert!(lab.sends().is_empty(), "the screen asks: no call: {:?}", lab.said.lines());
    *lab.agent("t1").lock().unwrap() = SceneAgent::idle();
    lab.fake.paint("t1", lab.agent("t1").lock().unwrap().paint().into_bytes());
    for _ in 0..6 {
        lab.advance(6_000);
        if lab.until(0.5, |l| !l.sends().is_empty()) {
            break;
        }
    }
    assert_eq!(lab.sends().len(), 1, "answered, it goes: {:?}", lab.said.lines());
}

/// Wait mode with no window: nothing is called, the message is held in the store, the person is told by a notification, and it is sent only by their Send, without `if` and never forced.
#[test]
fn a_held_message_waits_for_a_person_with_the_window_closed_is_announced_and_is_sent_only_by_their_send_without_if_and_never_forced() {
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Wait);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(8.0, |l| !l.store().load_state(&l.key("rundr"), "").unwrap().held.is_empty()), "held in the state file: {:?}", lab.said.lines());
    lab.advance(60_000);
    lab.quiet(300);
    assert!(lab.sends().is_empty(), "wait mode calls the core for nothing");
    assert!(lab.posted.all().iter().any(|(_, title, body)| title.contains("message for an agent in rundr") && body.contains("nothing was typed")), "the person is told: {:?}", lab.posted.all());
    // A day later (but inside its expiry) it is still held.
    lab.advance(3_600_000);
    lab.quiet(300);
    assert_eq!(lab.store().load_state(&lab.key("rundr"), "").unwrap().held.len(), 1, "still held: it waits for a person");
    // The person's Send, from the page.
    lab.window(Command::Held { workspace: lab.key("rundr"), terminal: "t1".into(), action: HeldAction::Send }).expect("send");
    assert!(lab.until(8.0, |l| l.agent("t1").lock().unwrap().submitted.len() == 1), "{:?}", lab.said.lines());
    let call = lab.sends().pop().unwrap();
    assert_eq!((call.only_if.as_deref(), call.force), (None, false), "a person's send: no `if`, never `force`: {call:?}");
}

/// A blocked agent refuses a held message's Send, the core says so, the message stays held with the reason, and it is never forced.
#[test]
fn a_held_message_for_a_blocked_agent_is_refused_by_the_core_kept_and_never_forced() {
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Look", checks_failed(), prompt("Look."), Mode::Wait);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(8.0, |l| !l.store().load_state(&l.key("rundr"), "").unwrap().held.is_empty()));
    lab.fake.block("t1", "claude-code", "permission");
    lab.window(Command::Held { workspace: lab.key("rundr"), terminal: "t1".into(), action: HeldAction::Send }).expect("send");
    assert!(lab.until(8.0, |l| l.store().load_state(&l.key("rundr"), "").unwrap().held.iter().any(|h| h.failed.is_some())), "kept, with the reason: {:?}", lab.said.lines());
    assert!(lab.sends().iter().all(|c| !c.force), "never forced: {:?}", lab.sends());
    assert_eq!(lab.agent("t1").lock().unwrap().submitted.len(), 0, "nothing reached the agent");
}

/// A shell action runs only after the person approved its exact command; with no window nobody can, and a run is refused with the reason.
#[test]
fn a_shell_action_that_nobody_approved_is_not_run_by_the_engine() {
    let mut lab = lab();
    lab.start();
    let marker = lab.home.join("ran");
    let dir = lab.folder("rundr");
    let request = |cmd: String| rundr_automations::model::Request {
        name: "Touch".into(),
        trigger: checks_failed(),
        action: Action::Shell { command: cmd },
        expires: None,
        directory: Some(dir.clone()),
        session_id: None,
        scope: Some(rundr_automations::model::Scope::Workspace),
        mode: Some(Mode::Enter),
        catch_up: None,
        max_runs: None,
        wait_turn: None,
        tell_parent: None,
    };
    // The page turns the master switch for shell on, as a person would.
    let mut settings = lab.store().load().unwrap().settings;
    settings.allow_shell = true;
    lab.window(Command::ApplySettings { settings }).expect("settings");
    let reply = lab.window(Command::Create { request: request(format!("touch {}", marker.display())), source: Source::User, directory: Some(dir.clone()), workspace_name: "rundr".into(), paused: false }).expect("created");
    let rundr_automations::engine::Reply::Created { definition } = reply else { panic!("{reply:?}") };
    lab.run_now("rundr", &definition.id, "e1");
    lab.quiet(500);
    assert!(!marker.exists(), "an unapproved command is not run");
    assert!(lab.until(5.0, |l| l.history("rundr").iter().any(|r| r.output.contains("not been approved"))), "the history says why: {:?}", lab.history("rundr"));
    // The command line cannot approve it, and the page can.
    assert!(lab.command(By::Cli, Command::ApproveShell { id: definition.id.clone() }).is_err(), "the command line never approves a shell command");
    lab.window(Command::ApproveShell { id: definition.id.clone() }).expect("approved");
    lab.run_now("rundr", &definition.id, "e2");
    assert!(lab.until(8.0, |_| marker.exists()), "approved by the page, it runs: {:?}", lab.said.lines());
}

/// An agent's automation arrives paused and only the page resumes it; the command line may not, and cannot do the page's work.
#[test]
fn an_automation_an_agent_creates_arrives_paused_and_the_command_line_cannot_resume_or_approve_it() {
    let mut lab = lab();
    lab.start();
    let request = rundr_automations::model::Request { name: "Remind".into(), trigger: Trigger::Event { server: "agent".into(), event: "stopped".into(), args: None }, action: prompt("Check the build."), expires: None, directory: Some(lab.folder("rundr")), session_id: None, scope: None, mode: None, catch_up: None, max_runs: None, wait_turn: None, tell_parent: None };
    let reply = lab.command(By::Cli, Command::Create { request, source: Source::Agent { terminal: "t1".into(), name: "Claude Code".into() }, directory: Some(lab.folder("rundr")), workspace_name: "rundr".into(), paused: false }).expect("created");
    let rundr_automations::engine::Reply::Created { definition } = reply else { panic!("{reply:?}") };
    assert_eq!(definition.status, Status::Paused, "arrives paused");
    assert!(definition.approval.is_some(), "with the banner that says an agent made it");
    let refused = lab.command(By::Cli, Command::Resume { id: definition.id.clone(), workspace: None }).expect_err("an agent cannot approve its own automation");
    assert!(refused.contains("waits for you"), "{refused}");
    for other in [Command::ApplySettings { settings: lab.store().load().unwrap().settings }, Command::RestoreDefaults, Command::DeliverNow { workspace: lab.key("rundr") }] {
        assert!(lab.command(By::Cli, other).is_err(), "the page's own work is refused to the command line");
    }
    lab.window(Command::Resume { id: definition.id.clone(), workspace: None }).expect("the page resumes it");
    assert_eq!(lab.store().load().unwrap().automations.iter().find(|d| d.id == definition.id).unwrap().status, Status::Active);
}

/// `by: window` is only a claim. What only the page may give (activate, approve a shell command, send a held message) is refused to a caller with no session or with one the engine did not make, and
/// done for the window that asked the engine for its session; the command line's `resume` is refused until it says it showed what it does.
#[test]
fn a_command_that_activates_approves_or_sends_needs_the_windows_session() {
    use rundr_automations::ipc::{NO_SESSION, SESSION_STALE};
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Wait);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(8.0, |l| !l.store().load_state(&l.key("rundr"), "").unwrap().held.is_empty()));
    let paused = || lab.window(Command::Pause { id: id.clone(), workspace: None }).expect("a pause needs no session");
    let _ = paused();
    let (workspace, terminal) = (lab.key("rundr"), "t1".to_owned());
    let guarded = [
        Command::Resume { id: id.clone(), workspace: None },
        Command::ApproveShell { id: id.clone() },
        Command::Held { workspace: workspace.clone(), terminal: terminal.clone(), action: HeldAction::Send },
        Command::Held { workspace: workspace.clone(), terminal: terminal.clone(), action: HeldAction::EditDone("x".into()) },
        Command::RunNow { id: id.clone(), workspace: workspace.clone(), event: None },
    ];
    for command in guarded {
        let none = lab.claim(By::Window, command.clone(), None, false).expect_err("no session: refused");
        assert_eq!(none, NO_SESSION, "{command:?}");
        let forged = lab.claim(By::Window, command.clone(), Some("not-a-token"), false).expect_err("a token the engine did not make: refused");
        assert_eq!(forged, SESSION_STALE, "{command:?}");
    }
    assert_eq!(lab.store().load().unwrap().automations.iter().find(|d| d.id == id).unwrap().status, Status::Paused, "nothing was activated");
    assert!(lab.sends().is_empty() && lab.agent("t1").lock().unwrap().submitted.is_empty(), "nothing was sent");
    assert_eq!(lab.store().load_state(&workspace, "").unwrap().held.len(), 1, "the held message is still held");
    // The command line has no session at all: its resume is shown and agreed to first.
    let unconfirmed = lab.claim(By::Cli, Command::Resume { id: id.clone(), workspace: None }, None, false).expect_err("not confirmed");
    assert!(unconfirmed.contains("--yes"), "{unconfirmed}");
    assert_eq!(lab.store().load().unwrap().automations.iter().find(|d| d.id == id).unwrap().status, Status::Paused);
    // The window that asked the engine for its session does all of it.
    lab.window(Command::Resume { id: id.clone(), workspace: None }).expect("with its session the window activates");
    lab.window(Command::Held { workspace, terminal, action: HeldAction::Send }).expect("and sends");
    assert!(lab.until(8.0, |l| l.agent("t1").lock().unwrap().submitted.len() == 1), "{:?}", lab.said.lines());
}

/// The session's token is in a file only the user reads, once, and in no environment: a terminal rundr starts (an agent's) cannot inherit it.
#[test]
fn a_session_token_lives_in_a_file_only_the_user_reads_and_in_no_environment() {
    use rundr_automations::ipc::{Client, session_dir};
    use std::os::unix::fs::PermissionsExt;
    let mut lab = lab();
    lab.start();
    let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).expect("an engine");
    let answer = client.ask(rundr_automations::ipc::Ask::Session).expect("a session");
    let path = std::path::PathBuf::from(answer.session.expect("where the token is"));
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600, "the file is the user's alone");
    assert_eq!(mode(path.parent().unwrap()), 0o700, "in a folder that is the user's alone");
    assert_eq!(path.parent().unwrap(), session_dir(lab.store().root()));
    let token = std::fs::read_to_string(&path).unwrap();
    assert!(token.trim().len() >= 64, "32 random bytes: {token:?}");
    assert!(std::env::vars().all(|(_, v)| !v.contains(token.trim())), "no environment variable of this process holds it");
    // The environment the engine's own terminal is started with is a short list of names, none of them a secret.
    assert!(rundr_service::ensure::ENVIRONMENT.iter().all(|k| k.starts_with("RUNDR_") && !k.contains("TOKEN") && !k.contains("SESSION")), "{:?}", rundr_service::ensure::ENVIRONMENT);
    // A window reads it and the file is gone.
    let mut window = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap().0;
    window.open_session().expect("a session");
    assert!(window.token().is_some_and(|t| t.len() >= 64));
    assert!(std::fs::read_dir(session_dir(lab.store().root())).unwrap().filter_map(Result::ok).all(|e| e.path() == path), "the window's own file was removed once it read it");
}
