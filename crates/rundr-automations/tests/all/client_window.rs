//! The window's side of the engine: it reads the store and never writes it, a command that needs a run in flight is refused (with the words that go next to "Start the engine") while no engine
//! runs, and one that does not is done over the store, which an engine that starts later loads.

use crate::common::*;
use rundr_automations::client::{Client, NOT_RUNNING};
use rundr_automations::engine::Engine;
use rundr_automations::lease::Version;
use rundr_automations::model::{Action, Request, Scope, Source, Status, Trigger};
use rundr_automations::store::Store;

fn build() -> Version {
    Version { semver: "0.1.0".into(), built: 1 }
}

fn request(name: &str) -> Request {
    Request { name: name.to_owned(), trigger: Trigger::Event { server: "forge".into(), event: "checks.failed".into(), args: None }, action: Action::Prompt { prompt: "Fix {job}.".into(), to: None }, expires: None, directory: None, session_id: None, scope: Some(Scope::All), mode: None, catch_up: None, max_runs: None, wait_turn: None, tell_parent: None }
}

#[test]
fn a_client_reads_the_store_and_writes_nothing_of_its_own() {
    let h = Harness::new();
    let mut client = Client::open(Store::at_home(h.dir.path()), T0, Some("UTC".into()), build());
    client.set_workspaces(T0, vec![ws("alpha")]);
    client.poll(T0 + 1_000);
    let written: Vec<_> = walk(h.dir.path());
    assert!(written.is_empty(), "opening, being told the workspaces and looking wrote files: {written:?}");
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path.display().to_string());
        }
    }
    out
}

#[test]
fn with_no_engine_a_run_now_is_refused_in_the_words_of_the_page_and_a_pause_is_done_over_the_store() {
    let h = Harness::new();
    let a = ws("alpha");
    let mut client = Client::open(Store::at_home(h.dir.path()), T0, Some("UTC".into()), build());
    client.set_workspaces(T0, vec![a.clone()]);
    let created = client.create(request("fix it"), Source::User, Some(&a.directory), &a.name, false, T0).expect("a creation needs no engine");
    let id = created.definition.id;
    assert_eq!(client.run_now(&id, &a.key, None, T0), Err(NOT_RUNNING.to_owned()), "a run needs an engine: it is not started behind the person's back");
    client.pause(&id, None, T0 + 1).expect("a pause needs none");
    assert_eq!(client.list(&a.key).iter().find(|i| i.id == id).map(|i| i.status), Some(Status::Paused));
    // An engine that starts later loads what the window wrote.
    let engine = Engine::open(Store::at_home(h.dir.path()), T0 + 2, Some("UTC".into()));
    assert!(engine.definitions().iter().any(|d| d.id == id), "the definition is in the store");
}

#[test]
fn a_change_made_by_the_engine_shows_in_the_window_at_its_next_look() {
    let h = Harness::new();
    let a = ws("alpha");
    let mut client = Client::open(Store::at_home(h.dir.path()), T0, Some("UTC".into()), build());
    client.set_workspaces(T0, vec![a.clone()]);
    // The engine (here, another handle on the same files) makes an automation.
    let mut engine = Engine::open(Store::at_home(h.dir.path()), T0, Some("UTC".into()));
    let _ = engine.handle(rundr_automations::engine::Input::Workspaces { now: T0, list: vec![a.clone()] });
    let made = engine.create(request("fix it"), Source::User, Some(&a.directory), &a.name, false, T0 + 5).expect("created").definition.id;
    assert!(client.definitions().iter().all(|d| d.id != made), "not before it looks");
    assert!(client.poll(T0 + 1_000), "the look saw the definitions file move");
    assert!(client.definitions().iter().any(|d| d.id == made));
}

/// "Try again" after a timeout, with no engine to answer (the store path): the same request id makes one automation, and the window finds the command done in the engine's file of done requests, which
/// is how a row that said "did not answer" stops saying it.
#[test]
fn a_command_asked_twice_with_one_request_id_over_the_store_is_done_once_and_the_window_finds_it_done() {
    use rundr_automations::engine::{Command, Reply};
    let h = Harness::new();
    let a = ws("alpha");
    let mut client = Client::open(Store::at_home(h.dir.path()), T0, Some("UTC".into()), build());
    client.set_workspaces(T0, vec![a.clone()]);
    let create = || Command::Create { request: request("fix it"), source: Source::User, directory: Some(a.directory.clone()), workspace_name: a.name.clone(), paused: false };
    assert!(client.request_done("w1-1").is_none(), "nothing is known of it yet");
    let first = client.call().run(create(), Some("w1-1".into()), T0).result.expect("made");
    let again = client.call().run(create(), Some("w1-1".into()), T0 + 5_000).result.expect("answered");
    let (Reply::Created { definition: first }, Reply::Created { definition: again }) = (first, again) else { panic!("a creation says what it made") };
    assert_eq!(first.id, again.id, "the same automation");
    client.poll(T0 + 6_000);
    assert_eq!(client.list(&a.key).len(), 1, "one automation in the store");
    assert!(matches!(client.request_done("w1-1"), Some(Reply::Created { definition }) if definition.id == first.id), "the store says it was done, and what it made");
}

#[test]
fn the_board_is_read_at_open_and_a_board_write_moves_the_boards_revision_alone() {
    use rundr_board::{Snapshot, snapshot_file};
    let h = Harness::new();
    let store = Store::at_home(h.dir.path());
    let dir = rundr_automations::boardfiles::dir(&rundr_automations::lease::dir_of(store.root()));
    let write = |cursor: &str| snapshot_file::write(&dir, &Snapshot { cursor: cursor.to_owned(), at: 1, tasks: Vec::new(), omitted: 0 }).expect("a snapshot");
    write("1");
    let mut client = Client::open(store, T0, Some("UTC".into()), build());
    assert_eq!(client.board().snapshot.as_ref().map(|s| s.cursor.as_str()), Some("1"), "the first read has it: no 'No board yet' for a board that is there");
    let (engine, board) = (client.revision(), client.board_revision());
    client.poll(T0 + 2_000);
    assert_eq!(client.board_revision(), board, "nothing moved, nothing was adopted");
    write("2");
    client.poll(T0 + 4_000);
    assert_eq!(client.board().snapshot.as_ref().map(|s| s.cursor.as_str()), Some("2"));
    assert_ne!(client.board_revision(), board);
    assert_eq!(client.revision(), engine, "the Automations page's revision does not move for a board write");
}
