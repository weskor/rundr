//! A command asked of the running engine over its socket under one request id is done once, through the engine's restart: "Try again" after a timeout never makes a second automation.

use rundr_automations::engine::{Command, Reply};
use rundr_automations::model::{Mode, Request, Scope, Source};

use crate::common::*;

fn create(lab: &Lab) -> Command {
    let dir = lab.folder("alpha");
    let request = Request { name: "fix it".to_owned(), trigger: checks_failed(), action: prompt("Fix {job}."), expires: None, directory: Some(dir.clone()), session_id: None, scope: Some(Scope::Workspace), mode: Some(Mode::Hold), catch_up: None, max_runs: None, wait_turn: None, tell_parent: None };
    Command::Create { request, source: Source::User, directory: Some(dir), workspace_name: "alpha".to_owned(), paused: false }
}

/// The automations the person made (the engine seeds its shipped ones, paused, besides).
fn definitions(lab: &Lab) -> usize {
    lab.store().load().expect("the store").automations.iter().filter(|d| d.name == "fix it").count()
}

#[test]
fn a_create_asked_again_with_its_request_id_makes_one_automation_and_so_does_a_retry_after_the_engine_restarted() {
    let mut lab = lab();
    lab.start();
    let Reply::Created { definition } = lab.window_once(create(&lab), "w1-1").expect("created") else { panic!("a creation says what it made") };
    let Reply::Created { definition: again } = lab.window_once(create(&lab), "w1-1").expect("answered") else { panic!("the first answer") };
    assert_eq!(again.id, definition.id, "the same automation");
    assert_eq!(definitions(&lab), 1);
    // The engine stops and another starts over the same files: the id was kept with them.
    lab.stop();
    lab.start();
    let Reply::Created { definition: after } = lab.window_once(create(&lab), "w1-1").expect("answered") else { panic!("the first answer") };
    assert_eq!(after.id, definition.id);
    assert_eq!(definitions(&lab), 1, "still one");
    // Another press is another request.
    lab.window_once(create(&lab), "w1-2").expect("created");
    assert_eq!(definitions(&lab), 2);
    lab.stop();
}
