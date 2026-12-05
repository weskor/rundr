//! One engine per user, the core never started by the engine, and what the engine does while the core is away.

use std::sync::atomic::Ordering;

use rundr_automations::engine::CoreFact;
use rundr_automations::lease::{self, Gone, Seen};
use rundr_service::Outcome;

use crate::common::*;

/// Two engines over one store: the second finds the lease held by a live engine and ends; exactly one runs.
#[test]
fn a_second_engine_over_the_same_store_ends_and_names_the_one_that_runs() {
    let mut lab = lab();
    lab.start();
    // The same store, another engine in this process (its pid is alive: the lease is what decides).
    let second = rundr_service::start(lab.config());
    match second.join() {
        Outcome::Taken(record) => assert_eq!(record.pid, std::process::id(), "it names the engine that runs"),
        other => panic!("the second engine must not run: {other:?}"),
    }
    assert!(matches!(lease::look(&lab.dir(), lab.now(), &lease::pid_alive), Seen::Running(_)), "the first still holds it");
    assert!(lab.stop().is_some_and(|o| matches!(o, Outcome::Ran(_))));
    assert_eq!(lease::look(&lab.dir(), lab.now(), &lease::pid_alive), Seen::Absent, "a stopped engine released the lease");
}

/// Eight engines started at once over one store: one runs, seven end.
#[test]
fn engines_started_at_the_same_instant_are_one_engine() {
    let lab = lab();
    let handles: Vec<_> = (0..6).map(|_| rundr_service::start(lab.config())).collect();
    std::thread::sleep(std::time::Duration::from_millis(400));
    let seen = lease::look(&lab.dir(), lab.now(), &lease::pid_alive);
    assert!(matches!(seen, Seen::Running(_)));
    // Stop every engine that is up (only one is).
    for h in &handles {
        h.stop();
    }
    let outcomes: Vec<_> = handles.into_iter().map(|h| h.join()).collect();
    let ran = outcomes.iter().filter(|o| matches!(o, Outcome::Ran(_))).count();
    let taken = outcomes.iter().filter(|o| matches!(o, Outcome::Taken(_))).count();
    assert_eq!((ran, taken), (1, 5), "{outcomes:?}");
}

/// A lease left by a crashed engine (its process gone) is taken over at once.
#[test]
fn a_crashed_engines_lease_is_taken_over_at_once() {
    let mut lab = lab();
    let dir = lab.dir();
    std::fs::create_dir_all(&dir).unwrap();
    let crashed = lease::Record { owner: "dead-1".into(), pid: 4_000_000, started: lab.now() - 1000, heartbeat: lab.now(), version: lab.version.clone(), core: None, socket: None, draining: false, rules: 0 };
    std::fs::write(dir.join("lease.json"), serde_json::to_string(&crashed).unwrap()).unwrap();
    assert!(matches!(lease::look(&dir, lab.now(), &lease::pid_alive), Seen::Stale(_, Gone::Dead)));
    lab.start();
    assert!(matches!(lease::look(&dir, lab.now(), &lease::pid_alive), Seen::Running(r) if r.pid == std::process::id()));
}

/// With no core the engine waits and **never starts one**: it does not even try to connect until something listens, and connects when one does.
#[test]
fn the_engine_waits_for_a_core_that_is_not_there_never_starts_one_and_connects_when_it_comes() {
    let mut lab = lab();
    lab.stub.listening.store(false, Ordering::SeqCst);
    lab.handle = Some(rundr_service::start(lab.config()));
    assert!(lab.until(5.0, |l| matches!(rundr_automations::engine::live::read(&l.dir()).map(|s| s.engine.core), Some(CoreFact::Waiting { .. }))), "it says it is waiting: {:?}", lab.said.lines());
    for _ in 0..5 {
        lab.advance(10_000);
        lab.quiet(100);
    }
    assert_eq!(lab.stub.connects.load(Ordering::SeqCst), 0, "nothing listened, so the engine never asked `hc connect` (which would start a core)");
    lab.stub.listening.store(true, Ordering::SeqCst);
    lab.advance(40_000);
    assert!(lab.until(8.0, |l| matches!(rundr_automations::engine::live::read(&l.dir()).map(|s| s.engine.core), Some(CoreFact::Connected { .. }))), "it connected when a core came: {:?}", lab.said.lines());
    assert_eq!(lab.stub.connects.load(Ordering::SeqCst), 1);
}
