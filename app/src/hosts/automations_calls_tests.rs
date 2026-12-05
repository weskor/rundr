//! The window never waits for the engine. Against an engine that holds the lease and takes every connection and never answers (a socket nobody reads), every command the page sends returns at once with
//! its control pending, and at the timeout (two seconds on the window's clock, which the tests pin) the row has its error with "Try again". A window test (`docs/architecture.md`, "Testing"): it is the
//! window's handlers that are timed, over a real client of a real store and socket.

use std::os::unix::net::UnixListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::AppSpec;
use rundr_automations::client::Client;
use rundr_automations::engine::{Command, HeldAction};
use rundr_automations::lease::{self, Lease, Record, Version};
use rundr_automations::model::{Action, Ms, Override, Request, Scope, Settings, Source, Trigger};
use rundr_automations::store::Store;
use rundr_feature_automations_ui::calls::{TIMED_OUT, TIMEOUT, keys};
use rundr_feature_automations_ui::{autos_dismiss, autos_held_discard, autos_held_send, autos_retry, autos_run_all, autos_send, autos_switch, autos_tick};
use rundr_testkit::tmp::Tmp;

use crate::state::{Host, Rundr};

const T0: Ms = 1_800_000_000_000;

/// How long a handler may take to hand its command to a worker and return: "a few ms" with room for a loaded machine.
const AT_ONCE: Duration = Duration::from_millis(50);

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// An engine's socket that takes every connection and never reads or answers one.
struct Silent {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Silent {
    fn at(path: &std::path::Path) -> Silent {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the engine's folder");
        let listener = UnixListener::bind(path).expect("a socket");
        listener.set_nonblocking(true).expect("non-blocking");
        let stop = Arc::new(AtomicBool::new(false));
        let again = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut held = Vec::new();
            while !again.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => held.push(stream),
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Silent { stop, thread: Some(thread) }
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        std::thread::sleep(Duration::from_millis(250)); // a worker not yet connected meets a refused connection while the folder is still there, not a store gone that it makes a lock file in
    }
}

fn build() -> Version {
    crate::automations::cli::this_build()
}

/// A window with a client over a store whose engine holds the lease (a heartbeat at the window's pinned clock, this process as its pid) and listens on a socket that never answers.
/// `version`: the build the engine says it is.
fn window(version: Version) -> (Rundr, Tmp, Silent) {
    let home = Tmp::new("calls");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    s.activity_clock.pin(T0 as u64);
    let store = Store::at_home(&home);
    let silent = Silent::at(&rundr_automations::ipc::socket_path(store.root()));
    let me = Record { owner: "engine".into(), pid: std::process::id(), started: T0, heartbeat: T0, version, ..Record::default() };
    let held = Lease::claim(&lease::dir_of(store.root()), me, T0, &lease::pid_alive).expect("the lease");
    // The lease stays as a running engine leaves it.
    std::mem::forget(held);
    let client = Client::open(store, T0, Some("UTC".into()), build());
    s.automations_adopt(client);
    (s, home, silent)
}

fn request() -> Request {
    Request { name: "fix it".to_owned(), trigger: Trigger::Event { server: "forge".into(), event: "checks.failed".into(), args: None }, action: Action::Prompt { prompt: "Fix {job}.".into(), to: None }, expires: None, directory: None, session_id: None, scope: Some(Scope::All), mode: None, catch_up: None, max_runs: None, wait_turn: None, tell_parent: None }
}

fn at(s: &mut Rundr, ms: Ms) {
    s.activity_clock.pin(ms as u64);
}

/// Every command the page sends: one control, one key.
fn every_command() -> Vec<(String, Command)> {
    let ws = "local:/work/rundr".to_owned();
    let ov = Override { automation: "a".into(), workspace: ws.clone(), disabled: true, action: None, to: None, mode: None };
    vec![
        (keys::save(), Command::Create { request: request(), source: Source::User, directory: None, workspace_name: "rundr".into(), paused: false }),
        (keys::save_override("a", &ws), Command::SetOverride { ov: ov.clone() }),
        (keys::pause("a", None), Command::Pause { id: "a".into(), workspace: None }),
        (keys::resume("a", Some(&ws)), Command::Resume { id: "a".into(), workspace: Some(ws.clone()) }),
        (keys::delete("a"), Command::Delete { id: "a".into() }),
        (keys::duplicate("a"), Command::Duplicate { id: "a".into() }),
        (keys::approve("a"), Command::ApproveShell { id: "a".into() }),
        (keys::run_now("a"), Command::RunNow { id: "a".into(), workspace: ws.clone(), event: None }),
        (keys::override_of("a", &ws), Command::SetOverride { ov }),
        (keys::skip("a", &ws), Command::SkipWaiting { id: "a".into(), workspace: ws.clone() }),
        (keys::deliver(&ws), Command::DeliverNow { workspace: ws.clone() }),
        (keys::forget(&ws), Command::ForgetWorkspace { workspace: ws.clone() }),
        (keys::settings(), Command::ApplySettings { settings: Settings::default() }),
        (keys::defaults(), Command::RestoreDefaults),
        (keys::held("t1"), Command::Held { workspace: ws.clone(), terminal: "t1".into(), action: HeldAction::Send }),
        (keys::held_edit("t1"), Command::Held { workspace: ws.clone(), terminal: "t1".into(), action: HeldAction::Edit }),
        (keys::queue("t1"), Command::Queue { workspace: ws, terminal: "t1".into(), text: "later".into(), origin: rundr_automations::held::Origin::Message, record: None }),
        (keys::migrate(), Command::MigrateTell { tells: Vec::new() }),
    ]
}

#[test]
fn every_command_returns_at_once_with_its_row_pending_and_fails_at_the_timeout_with_try_again() {
    let (mut s, _home, _silent) = window(build());
    let all = every_command();
    for (key, command) in &all {
        let began = Instant::now();
        autos_send(&mut s, key.clone(), command.clone());
        assert!(began.elapsed() < AT_ONCE, "{key}: the handler waited {:?} for an engine that does not answer", began.elapsed());
        assert!(s.autos.calls.is_pending(key), "{key}: pending at once");
    }
    // A press on the same control while it waits is the same press: nothing more is sent.
    let began = Instant::now();
    autos_send(&mut s, keys::pause("a", None), Command::Pause { id: "a".into(), workspace: None });
    assert!(began.elapsed() < AT_ONCE);
    // Just before the timeout nothing has failed; at it, every row says so.
    at(&mut s, T0 + (TIMEOUT * 1000.0) as Ms - 1);
    assert!(!autos_tick(&mut s) || all.iter().all(|(key, _)| s.autos.calls.is_pending(key)), "not yet");
    at(&mut s, T0 + (TIMEOUT * 1000.0) as Ms);
    assert!(autos_tick(&mut s), "the failure is something to draw");
    for (key, _) in &all {
        assert_eq!(s.autos.calls.failure(key), Some(TIMED_OUT), "{key}: the row's inline error at the timeout");
    }
    // "Try again" is the same command, sent again at once and pending again; "Dismiss" closes an error.
    let began = Instant::now();
    autos_retry(&mut s, &keys::pause("a", None));
    assert!(began.elapsed() < AT_ONCE && s.autos.calls.is_pending(&keys::pause("a", None)), "Try again returns at once and waits again");
    autos_dismiss(&mut s, &keys::delete("a"));
    assert_eq!(s.autos.calls.failure(&keys::delete("a")), None);
}

#[test]
fn the_pages_own_handlers_return_at_once_too() {
    let (mut s, _home, _silent) = window(build());
    let ws = "local:/work/rundr";
    let began = Instant::now();
    autos_run_all(&mut s, false);
    autos_held_send(&mut s, ws, "t1", None);
    autos_held_discard(&mut s, ws, "t2");
    autos_switch(&mut s, "a", ws, true);
    assert!(began.elapsed() < AT_ONCE, "four handlers took {:?}", began.elapsed());
    for key in [keys::settings(), keys::held("t1"), keys::held("t2")] {
        assert!(s.autos.calls.is_pending(&key), "{key} is pending");
    }
}

#[test]
fn the_migration_of_the_old_switches_is_off_the_ui_thread_with_an_engine_that_does_not_answer_and_waits_for_a_newer_one() {
    // An engine of this build that never answers: the poll hands the migration to a worker and returns, the page says it is updating, and the timeout is its failure.
    let (mut s, _home, _silent) = window(build());
    let began = Instant::now();
    s.poll_automations();
    assert!(began.elapsed() < AT_ONCE, "the poll waited {:?}", began.elapsed());
    assert!(s.autos.calls.is_pending(&keys::migrate()));
    at(&mut s, T0 + 2_000);
    assert!(autos_tick(&mut s));
    assert_eq!(s.autos.calls.failure(&keys::migrate()), Some(TIMED_OUT));
    let before = s.autos.calls.failure(&keys::migrate()).map(str::to_owned);
    s.poll_automations();
    assert_eq!(s.autos.calls.failure(&keys::migrate()).map(str::to_owned), before, "a failed migration is not sent again every second");

    // An older engine does not know the command: nothing is sent to it, whatever the poll finds; the window starts a newer one first.
    let older = Version { semver: build().semver, built: 1 };
    let (mut s, _home, _silent) = window(older);
    let began = Instant::now();
    s.poll_automations();
    assert!(began.elapsed() < AT_ONCE);
    assert!(!s.autos.calls.is_pending(&keys::migrate()), "nothing is sent to an older engine");
}
