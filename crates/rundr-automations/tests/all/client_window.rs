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
