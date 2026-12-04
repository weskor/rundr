//! Making sure an engine runs, over a core: one is started in a terminal of the core named `rundr-automations`, labelled as the engine, with no parent and not kept (the core is its process manager: a
//! stop is a stop); one that runs is found and left alone; and a build older than the asker's is not "found".

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rundr_automations::lease::{Lease, Record, Version};
use rundr_core::fake::{self, Options};
use rundr_service::ensure::{self, Ensured};
use rundr_testkit::tmp::Tmp;

fn version(semver: &str) -> Version {
    Version { semver: semver.into(), built: 1 }
}

/// What an engine that took the lease writes.
fn claimed(home: &Path, owner: &str, version: Version) -> Lease {
    let now = rundr_service::system_now();
    let record = Record { owner: owner.into(), pid: std::process::id(), started: now, heartbeat: now, version, ..Record::default() };
    Lease::claim(&rundr_automations::lease::dir_of(rundr_automations::store::Store::at_home(home).root()), record, now, &|_| true).expect("the lease is free")
}

#[test]
fn an_engine_is_started_in_a_named_terminal_of_the_core_with_the_engine_label_and_no_parent_and_one_that_runs_is_found() {
    let home = Tmp::new("ensure");
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    let mine = version("0.1.0");
    let (core2, home2, mine2) = (core.clone(), home.to_path_buf(), mine.clone());
    let asker = std::thread::spawn(move || ensure::ensure(&core2, &home2, Path::new("/bin/sh"), &mine2));
    assert!(fake.wait_until(Duration::from_secs(10), |f| !f.runs().is_empty()), "the core was asked to start the engine");
    let run = fake.runs().remove(0);
    assert_eq!(run.name.as_deref(), Some("rundr-automations"));
    assert_eq!(run.labels["rundr.role"], "engine");
    assert_eq!(run.argv[1..], ["automation", "serve"], "the same binary, `automation serve`: {:?}", run.argv);
    assert!(run.parent.is_none(), "no parent: it is nobody's sub-agent");
    // The engine in the terminal takes the lease; the asker is told it started.
    let _lease = claimed(&home, "engine-a", mine.clone());
    let answer = asker.join().expect("the asker").expect("started");
    assert!(matches!(answer, Ensured::Started { .. }), "{answer:?}");
    // Asked again: found, nothing started.
    let again = ensure::ensure(&Arc::clone(&core), &home, Path::new("/bin/sh"), &mine).expect("found");
    assert!(matches!(again, Ensured::Found { .. }), "{again:?}");
    assert_eq!(fake.runs().len(), 1, "no second engine was started");
}
