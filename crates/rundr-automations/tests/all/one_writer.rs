//! One writer per file: while an engine runs, the engine writes `state/`, `history/`, `engine/requests.json` and `engine/live.json`, and a window or the command line changes nothing of them (it asks the
//! engine); with no engine running, a store-level edit takes the lease's lock for as long as it lasts, so an engine that starts meanwhile waits and loads the result. A lost update (the window reads a
//! state file, the engine writes it, the window writes what it read) would drop a cursor, a run counter, a held message, a queue gate, a journal entry or a history row the engine had written.
//!
//! Each test runs an engine and a window at the same time over one store, for a few dozen rounds: the engine takes the lease, writes one kind of file the way the engine does (reads what is there,
//! adds one more of it, writes it atomically), and lets go; the window, over and over, pauses and resumes an automation in the workspace (a store-level edit, which writes that workspace's state file)
//! and looks. At the end nothing the engine wrote is missing.

use crate::common::*;
use rundr_automations::client::Client;
use rundr_automations::lease::{self, Lease, Record, Version};
use rundr_automations::model::{Action, Delivered, Flight, FlightKind, Gate, Hold, Ms, Outcome, Request, Run, Scope, Source, Trigger, WorkspaceState};
use rundr_automations::requests::{self, Fact, Facts};
use rundr_automations::store::Store;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const ROUNDS: usize = 60;

fn build() -> Version {
    Version { semver: "0.1.0".into(), built: 1 }
}

fn clock() -> Ms {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as Ms)
}

fn request() -> Request {
    Request { name: "fix it".to_owned(), trigger: Trigger::Event { server: "forge".into(), event: "checks.failed".into(), args: None }, action: Action::Prompt { prompt: "Fix {job}.".into(), to: None }, expires: None, directory: None, session_id: None, scope: Some(Scope::All), mode: None, catch_up: None, max_runs: None, wait_turn: None, tell_parent: None }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The cursor and the run counter of an automation.
    Cursor,
    /// A message held for a terminal and the gate after a queued send.
    Held,
    /// A journal entry: a send begun and not yet answered.
    Journal,
    /// A row of the history.
    History,
    /// The facts the engine's forge poller writes for the windows.
    Requests,
}

struct Ended {
    _dir: tempfile::TempDir,
    store: Store,
    key: String,
    id: String,
    /// What the engine wrote last (the bytes of `requests.json`).
    requests: Option<String>,
    /// How many store-level edits the window got through, and how many it was told to wait for the engine.
    edits: usize,
    refused: usize,
}

/// An engine and a window over one store at the same time.
fn race(kind: Kind) -> Ended {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::at_home(dir.path());
    let a = ws("alpha");
    let (key, name) = (a.key.clone(), a.name.clone());
    let mut client = Client::open(store.clone(), clock(), Some("UTC".into()), build());
    client.set_workspaces(clock(), vec![a.clone()]);
    let id = client.create(request(), Source::User, Some(&a.directory), &a.name, false, clock()).expect("created").definition.id;
    client.pause(&id, Some(&key), clock()).expect("a pause in the workspace makes its state file");
    client.resume(&id, Some(&key), clock()).expect("and a resume");

    // The window works for as long as the engine does, and no longer if the engine's thread panics.
    struct Finished(Arc<AtomicBool>);
    impl Drop for Finished {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let done = Arc::new(AtomicBool::new(false));
    let engine = {
        let (store, key, name, id, finished) = (store.clone(), key.clone(), name.clone(), id.clone(), Finished(done.clone()));
        std::thread::spawn(move || {
            let _finished = finished;
            let engine_dir = lease::dir_of(store.root());
            let mut last = None;
            for i in 0..ROUNDS {
                let now = clock();
                let me = Record { owner: "engine".into(), pid: std::process::id(), started: now, heartbeat: now, version: build(), ..Record::default() };
                // The way the engine starts: the lease first (waiting for whatever holds the lock for a step), then the files.
                let held = loop {
                    match Lease::claim(&engine_dir, me.clone(), clock(), &lease::pid_alive) {
                        Ok(l) => break l,
                        Err(_) => std::thread::yield_now(),
                    }
                };
                let mut state: WorkspaceState = store.load_state(&key, &name).expect("a state file");
                match kind {
                    Kind::Cursor => {
                        let rt = state.automations.get_mut(&id).expect("the automation is in the workspace");
                        rt.run_count += 1;
                        rt.cursor = Some(format!("evt-{i}"));
                    }
                    Kind::Held => {
                        state.held.push(Hold { terminal: format!("t{i}"), items: Vec::new(), failed: None });
                        state.gates.insert(format!("t{i}"), Gate { turn: i as u64, since: now, started: true, left_rest: false });
                    }
                    Kind::Journal => state.inflight.push(Flight { ticket: i as u64, automation: id.clone(), kind: FlightKind::Send, event: Some(format!("evt-{i}")), slot: None, terminal: Some("t1".into()), text: format!("message {i}"), at: now }),
                    Kind::History | Kind::Requests => {}
                }
                match kind {
                    Kind::History => {
                        let run = Run { at: now, automation: id.clone(), name: "fix it".into(), outcome: Outcome::Fired, event: Some(format!("evt-{i}")), output: format!("run {i}"), sent: None, exit: None, kind: None, data: None, to: None, replayed: false, delivered: Some(Delivered::default()), turn_end: None, held: false, previous: false };
                        store.append_history(&key, &name, run, 500).expect("a history row");
                    }
                    Kind::Requests => {
                        let mut facts = Facts { pid: std::process::id(), started: 1, at: now, workspaces: Default::default() };
                        facts.workspaces.insert(key.clone(), Fact { seq: i as u64, ..Fact::default() });
                        requests::write(&engine_dir, &facts).expect("the facts");
                        last = std::fs::read_to_string(engine_dir.join("requests.json")).ok();
                    }
                    _ => store.save_state(&state).expect("the state"),
                }
                held.release();
            }
            last
        })
    };

    // The window: store-level edits and looks, for as long as the engine works.
    let (mut edits, mut refused, mut off) = (0, 0, false);
    while !done.load(Ordering::SeqCst) {
        let r = if off { client.resume(&id, Some(&key), clock()) } else { client.pause(&id, Some(&key), clock()) };
        match r {
            Ok(()) => {
                edits += 1;
                off = !off;
            }
            Err(_) => refused += 1,
        }
        client.poll(clock());
    }
    let requests = engine.join().expect("the engine thread");
    Ended { _dir: dir, store, key, id, requests, edits, refused }
}

fn state_of(e: &Ended) -> WorkspaceState {
    e.store.load_state(&e.key, "alpha").expect("the state file reads")
}

#[test]
fn a_cursor_and_a_run_counter_the_engine_wrote_are_not_lost_to_a_window_edit() {
    let e = race(Kind::Cursor);
    let rt = state_of(&e).automations.remove(&e.id).expect("the automation");
    assert_eq!(rt.run_count, ROUNDS as u64, "every run the engine counted is still counted ({} window edits, {} told to wait)", e.edits, e.refused);
    assert_eq!(rt.cursor, Some(format!("evt-{}", ROUNDS - 1)), "the cursor is where the engine put it last");
}

#[test]
fn a_held_message_and_a_queue_gate_the_engine_wrote_are_not_lost_to_a_window_edit() {
    let e = race(Kind::Held);
    let state = state_of(&e);
    assert_eq!(state.held.len(), ROUNDS, "every hold the engine wrote is still held ({} window edits, {} told to wait)", e.edits, e.refused);
    assert_eq!(state.gates.len(), ROUNDS, "every gate after a queued send is still there: the next message would otherwise go on the same rest");
}

#[test]
fn a_journal_entry_the_engine_wrote_is_neither_lost_nor_settled_by_a_window_edit() {
    let e = race(Kind::Journal);
    let state = state_of(&e);
    assert_eq!(state.inflight.len(), ROUNDS, "every send begun is still in the journal: the engine that starts next settles it, a window does not ({} window edits)", e.edits);
    let history = e.store.load_history(&e.key, "alpha").expect("history reads");
    assert!(history.runs.iter().all(|r| !r.output.contains("may have been sent")), "a window that is not the engine wrote a 'may have been sent' row: {:?}", history.runs);
}

#[test]
fn a_history_row_the_engine_wrote_is_not_lost_to_a_window_edit() {
    let e = race(Kind::History);
    let history = e.store.load_history(&e.key, "alpha").expect("history reads");
    assert_eq!(history.runs.len(), ROUNDS, "every row the engine appended is still there ({} window edits)", e.edits);
}

#[test]
fn the_requests_the_engine_wrote_are_what_is_on_disk_after_a_window_looked_and_edited() {
    let e = race(Kind::Requests);
    let dir = lease::dir_of(e.store.root());
    assert_eq!(std::fs::read_to_string(dir.join("requests.json")).ok(), e.requests, "the file is the engine's last write, byte for byte: the window never writes it");
}

#[test]
fn an_engine_that_starts_during_a_store_level_edit_waits_for_it_and_loads_what_it_made() {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::at_home(dir.path());
    let a = ws("alpha");
    let mut client = Client::open(store.clone(), clock(), Some("UTC".into()), build());
    client.set_workspaces(clock(), vec![a.clone()]);
    let id = client.create(request(), Source::User, Some(&a.directory), &a.name, false, clock()).expect("created").definition.id;
    let engine_dir = lease::dir_of(store.root());
    let claimed = rundr_automations::edit::edit_store(&store, clock(), Some("UTC".into()), vec![a.clone()], |writer| {
        let starting = {
            let engine_dir = engine_dir.clone();
            std::thread::spawn(move || {
                let now = clock();
                Lease::claim(&engine_dir, Record { owner: "engine".into(), pid: std::process::id(), started: now, heartbeat: now, version: build(), ..Record::default() }, now, &lease::pid_alive).map(|l| l.release()).is_ok()
            })
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!starting.is_finished(), "the engine's claim waits while the edit holds the lease's lock");
        writer.pause(&id, None, clock()).map(|_| starting)
    })
    .expect("the edit");
    assert!(claimed.join().expect("the engine's thread"), "the claim goes through once the edit is over");
    let engine = rundr_automations::engine::Engine::open(store, clock(), Some("UTC".into()));
    assert_eq!(engine.definitions().iter().find(|d| d.id == id).map(|d| d.status), Some(rundr_automations::model::Status::Paused), "the engine that started loads the change");
}

#[test]
fn with_an_engine_holding_the_lease_a_store_level_edit_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::at_home(dir.path());
    let a = ws("alpha");
    let mut client = Client::open(store.clone(), clock(), Some("UTC".into()), build());
    client.set_workspaces(clock(), vec![a.clone()]);
    let id = client.create(request(), Source::User, Some(&a.directory), &a.name, false, clock()).expect("created").definition.id;
    let now = clock();
    let engine_dir = lease::dir_of(store.root());
    // An engine that has claimed the lease and not yet opened its socket (or one whose socket the window cannot reach): the window does not edit around it.
    let _held = Lease::claim(&engine_dir, Record { owner: "engine".into(), pid: std::process::id(), started: now, heartbeat: now, version: build(), ..Record::default() }, now, &lease::pid_alive).expect("the lease");
    let before = std::fs::read(store.definitions_path()).expect("the definitions file");
    assert_eq!(client.pause(&id, None, clock()), Err(rundr_automations::edit::STARTING.to_owned()));
    assert_eq!(std::fs::read(store.definitions_path()).expect("the definitions file"), before, "nothing was written");
}

#[test]
fn the_send_records_the_window_and_the_engine_add_at_the_same_time_are_all_kept() {
    use rundr_automations::sendrec::{Kind, Place, Record as Send, Seed, Side, State};
    use rundr_automations::sendstore;
    // The store keeps at most a hundred records: forty each fit.
    const EACH: usize = 40;
    let dir = tempfile::tempdir().expect("a folder");
    let writer = |who: &'static str| {
        let path = dir.path().to_owned();
        std::thread::spawn(move || {
            for i in 0..EACH {
                let seed = Seed { kind: Kind::Notes, source: "all changes".into(), base: "b".repeat(40), head: "c".repeat(40), places: vec![Place { path: "src/a.rs".into(), side: Side::New, start: 1, end: 2, note: Some(format!("{who}-{i}")) }] };
                let r = Send::of(seed, "local:/work/rundr", "a message", "t1", "Claude Code", clock(), None, State::Sent);
                sendstore::add(&path, clock(), r).expect("a record is added");
            }
        })
    };
    let (window, engine) = (writer("window"), writer("engine"));
    window.join().expect("the window's thread");
    engine.join().expect("the engine's thread");
    assert_eq!(sendstore::load(dir.path()).records.len(), EACH * 2, "every record either of them added is there: the file is read, changed and written under one lock");
}
