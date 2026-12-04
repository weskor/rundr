//! A newer build takes over from an older engine: the old one takes no new run, finishes the one in flight, releases the lease and exits.

use std::time::Duration;

use rundr_automations::engine::By;
use rundr_automations::ipc::{Ask, Client};
use rundr_automations::lease::{self, Seen};
use rundr_service::Outcome;

use crate::common::*;

#[test]
fn a_handover_ends_the_old_engine_releases_the_lease_and_lets_the_new_one_take_it() {
    let mut lab = lab();
    lab.start();
    let (mut client, record) = Client::to_running(lab.store().root(), lab.now(), Duration::from_secs(5)).expect("running");
    assert_eq!(record.version, lab.version);
    client.ask(Ask::Stop { handover: true }).expect("asked");
    let old = lab.handle.take().expect("the old engine");
    assert!(matches!(old.join(), Outcome::Ran(rundr_service::Exit::Handover)), "it ended as a handover");
    assert_eq!(lease::look(&lab.dir(), lab.now(), &lease::pid_alive), Seen::Absent, "and let go of the lease");
    lab.version = rundr_automations::lease::Version { semver: "0.1.0".into(), built: 2 };
    lab.start();
    assert!(matches!(lease::look(&lab.dir(), lab.now(), &lease::pid_alive), Seen::Running(r) if r.version.built == 2), "the newer build holds it now");
    let _ = By::Window;
}
