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

/// A run that waits for a person's answer does not hold up a handover (it would wait for the whole grace, two minutes, on a person): its question fails with "the engine restarted", the run ends as
/// failed and is settled in the history, the question leaves `live.json`, and the old engine goes.
#[test]
fn a_question_nobody_answered_does_not_hold_up_a_handover() {
    use rundr_automations::engine::{Command, live};
    use rundr_automations::model::{Action, Mode, Outcome as Ran, Trigger};
    let mut lab = lab();
    lab.start();
    let source = "const r = await ui.pick({ title: 'Which?', items: [{ id: 'a', title: 'A' }] }); return";
    let id = lab.make("rundr", "Ask", Trigger::Manual, Action::Code { code: source.to_owned(), args: None, to: None }, Mode::Send);
    lab.window(Command::RunNow { id: id.clone(), workspace: lab.key("rundr"), event: None }).expect("run it");
    let waiting = |l: &Lab| live::read(&l.dir()).map(|s| s.live.asking.len()).unwrap_or(0);
    assert!(lab.until(8.0, |l| waiting(l) == 1), "the question waits: {:?}", lab.said.lines());
    let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), Duration::from_secs(5)).expect("running");
    client.ask(Ask::Stop { handover: true }).expect("asked");
    assert!(lab.until(8.0, |l| l.history("rundr").iter().any(|r| r.automation == id)), "the run was settled while the engine drained: {:?}", lab.said.lines());
    let last = lab.history("rundr").into_iter().rfind(|r| r.automation == id).expect("a run");
    assert_eq!(last.outcome, Ran::Failed);
    assert!(last.output.contains("the engine restarted"), "{:?}", last.output);
    let old = lab.handle.take().expect("the old engine");
    assert!(matches!(old.join(), Outcome::Ran(rundr_service::Exit::Handover)), "and it ended as a handover, with no clock moved: it did not wait out the grace");
    assert_eq!(waiting(&lab), 0, "no question is left for a window to show");
}
