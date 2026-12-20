//! The lease: one engine per user. Two engines that start at the same time cannot both hold it, a lease whose process is gone or whose heartbeat stopped is taken over, and a stood-down engine finds out.

use std::path::PathBuf;
use std::sync::{Arc, Barrier};

use crate::lease::{self, Gone, Lease, Record, Refused, Seen, TTL, Version};

fn dir(tmp: &tempfile::TempDir) -> PathBuf {
    lease::dir_of(tmp.path())
}

fn me(owner: &str, pid: u32) -> Record {
    Record { owner: owner.to_owned(), pid, started: 1_000, heartbeat: 0, version: Version { semver: "0.1.0".into(), built: 10 }, core: None, socket: None, draining: false }
}

fn tmp() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("rundr-lease-").tempdir().unwrap()
}

#[test]
fn two_engines_that_start_together_cannot_both_hold_the_lease() {
    // Eight engines, one barrier: each claims at the same instant, many rounds. Exactly one wins each round, and the others are told who has it.
    for round in 0..20 {
        let tmp = tmp();
        let dir = dir(&tmp);
        let barrier = Arc::new(Barrier::new(8));
        let threads: Vec<_> = (0..8u32)
            .map(|n| {
                let (dir, barrier) = (dir.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    // Every claimer's pid is alive (this process's): only the lease decides.
                    Lease::claim(&dir, me(&format!("engine-{round}-{n}"), std::process::id()), 5_000, &|_| true).map(|l| l.record().owner.clone())
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let winners: Vec<&String> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
        assert_eq!(winners.len(), 1, "round {round}: exactly one engine holds the lease, got {results:?}");
        for r in &results {
            if let Err(e) = r {
                assert!(matches!(e, Refused::Taken(held) if &held.owner == winners[0]), "the others are told who has it: {e:?}");
            }
        }
    }
}

#[test]
fn a_lease_whose_process_is_gone_or_whose_heartbeat_stopped_is_taken_over_and_a_live_one_is_not() {
    let tmp = tmp();
    let dir = dir(&tmp);
    let mut crashed = me("old", 4_000_000);
    crashed.heartbeat = 5_000;
    lease::leave_behind(&dir, &crashed);
    // Its process is dead: free at once, without waiting for the TTL.
    assert!(matches!(lease::look(&dir, 6_000, &|_| false), Seen::Stale(_, Gone::Dead)));
    // Alive and heartbeating: held.
    assert!(matches!(lease::look(&dir, 6_000, &|_| true), Seen::Running(_)));
    assert!(matches!(Lease::claim(&dir, me("new", 1), 6_000, &|_| true), Err(Refused::Taken(_))));
    // Alive but silent for longer than the TTL (a stopped process): free.
    assert!(matches!(lease::look(&dir, 5_000 + TTL, &|_| true), Seen::Stale(_, Gone::Silent)));
    let taken = Lease::claim(&dir, me("new", 1), 5_000 + TTL, &|_| true).expect("a silent lease is taken over");
    assert_eq!(taken.record().owner, "new");
    // A dead pid is free whatever its heartbeat says.
    assert!(Lease::claim(&dir, me("third", 2), 5_000 + TTL + 1, &|p| p == 2).is_ok(), "a lease whose pid is gone is free whatever its heartbeat says");
}

#[test]
fn an_engine_that_lost_the_lease_finds_out_when_it_renews_or_confirms_and_cannot_release_the_new_ones() {
    let tmp = tmp();
    let dir = dir(&tmp);
    let mut first = Lease::claim(&dir, me("first", 1), 1_000, &|_| true).unwrap();
    assert!(first.renew(2_000) && first.confirm(3_000), "while it is its own it renews");
    // It stalled past the TTL; another engine took over.
    let second = Lease::claim(&dir, me("second", 2), 3_000 + TTL + 1, &|_| true).expect("taken over");
    assert!(!first.renew(3_000 + TTL + 2), "the old engine is told it is no longer the leader");
    assert!(!first.confirm(3_000 + TTL + 3), "and a run it was about to start is not started");
    first.release();
    assert!(matches!(lease::look(&dir, 3_000 + TTL + 4, &|_| true), Seen::Running(r) if r.owner == "second"), "releasing a lease that is not yours does nothing");
    second.release();
    assert_eq!(lease::look(&dir, 3_000 + TTL + 5, &|_| true), Seen::Absent);
}

#[test]
fn a_newer_build_is_told_from_an_older_one_by_version_then_by_build_time() {
    let v = |s: &str, built: i64| Version { semver: s.to_owned(), built };
    assert!(v("0.1.0", 5).older_than(&v("0.1.0", 6)));
    assert!(!v("0.1.0", 6).older_than(&v("0.1.0", 5)));
    assert!(v("0.1.9", 99).older_than(&v("0.2.0", 1)));
    assert!(!v("0.10.0", 1).older_than(&v("0.9.0", 99)), "numbers, not text");
    assert!(!v("0.1.0", 5).older_than(&v("0.1.0", 5)));
}

/// The lease file yesterday's engine wrote: it had `rules`, the number of a rule book this program no longer has. The window that starts today finds that engine running, reads it as one, and (an older
/// build) asks it to hand over; a record that did not read would look like no engine at all, and a second engine would start beside it.
#[test]
fn a_record_an_engine_wrote_with_rules_in_it_is_still_read() {
    let tmp = tmp();
    let dir = dir(&tmp);
    std::fs::create_dir_all(&dir).unwrap();
    let text = r#"{"owner":"old-1","pid":4242,"started":1000,"heartbeat":5000,"version":{"semver":"0.1.0","built":10},"core":"c1","socket":"/run/e.sock","draining":false,"rules":3}"#;
    std::fs::write(dir.join("lease.json"), text).unwrap();
    match lease::look(&dir, 6_000, &|_| true) {
        Seen::Running(r) => assert_eq!((r.owner.as_str(), r.pid, r.core.as_deref(), r.socket.as_deref(), r.draining), ("old-1", 4242, Some("c1"), Some("/run/e.sock"), false)),
        other => panic!("an engine that is running is seen as one: {other:?}"),
    }
    // The new engine takes over from it, and what it writes has no `rules`.
    let claimed = Lease::claim(&dir, me("new-1", std::process::id()), 6_000 + TTL, &|_| false).expect("the dead engine's lease is taken");
    let written = std::fs::read_to_string(dir.join("lease.json")).unwrap();
    assert!(!written.contains("rules"), "{written}");
    claimed.release();
}

/// The other way: the record this program writes, read by an engine of yesterday, whose `Record` had `rules` with a default (an engine from before the rules had none, so it was never required).
#[test]
fn a_record_written_now_is_still_read_by_an_engine_that_has_rules() {
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct Yesterday {
        owner: String,
        pid: u32,
        started: i64,
        heartbeat: i64,
        version: Version,
        #[serde(default)]
        core: Option<String>,
        #[serde(default)]
        socket: Option<String>,
        #[serde(default)]
        draining: bool,
        #[serde(default)]
        rules: u32,
    }
    let tmp = tmp();
    let dir = dir(&tmp);
    let lease = Lease::claim(&dir, me("new-2", std::process::id()), 5_000, &|_| true).expect("a free lease");
    let read: Yesterday = serde_json::from_str(&std::fs::read_to_string(dir.join("lease.json")).unwrap()).expect("yesterday's engine reads it");
    assert_eq!((read.owner.as_str(), read.rules), ("new-2", 0));
    lease.release();
}
