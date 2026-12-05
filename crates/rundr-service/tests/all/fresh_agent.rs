//! A fresh agent started by the engine: the core starts it, in the workspace's folder, labelled so a window adopts it as a tab and the core's own records say which automation made it; it is kept
//! and the message reaches it as an ordinary send once the core says it is at rest, not as a guess at when it is ready.

use rundr_automations::model::{Action, Mode, Target};

use crate::common::*;

#[test]
fn a_fresh_agent_is_started_by_the_core_in_the_workspace_folder_labelled_for_its_space_and_is_sent_the_message_once_it_reports() {
    let mut lab = lab();
    lab.start();
    let action = Action::Prompt { prompt: "Fix {job}.".to_owned(), to: Some(Target::Subagent { subagent: "claude".to_owned() }) };
    let id = lab.make("rundr", "Fix it in a new agent", checks_failed(), action, Mode::Send);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(10.0, |l| !l.fake.runs().is_empty()), "the core was asked to start a terminal: {:?}", lab.said.lines());
    let run = lab.fake.runs().remove(0);
    assert_eq!(run.cwd.as_deref(), Some(lab.folder("rundr").as_str()), "in the workspace's folder");
    assert_eq!(run.labels["herdr.space"], "sp1", "a window adopts it as a tab of the space");
    assert_eq!(run.labels["rundr.automation"], id.as_str(), "and the core's records say which automation made it");
    assert!(run.name.is_none() && !run.argv.is_empty(), "started by its program's command: {run:?}");
    let address = run.address.clone();
    assert!(lab.until(10.0, |l| l.sends().iter().any(|c| c.terminal == address)), "the message followed to the new terminal: {:?}", lab.said.lines());
    let call = lab.sends().into_iter().find(|c| c.terminal == address).expect("a send");
    assert_eq!((call.only_if.as_deref(), call.force), (Some("idle"), false), "an ordinary send, never forced: {call:?}");
    assert!(call.text.starts_with("Fix [job]."), "{:?}", call.text);
}

/// A program whose command is empty starts nothing: the core is never asked to run an empty argv, and the automation says why it did not.
#[test]
fn a_program_with_an_empty_command_is_refused_and_starts_nothing() {
    let mut lab = lab();
    lab.start();
    let action = Action::Prompt { prompt: "Fix {job}.".to_owned(), to: Some(Target::Subagent { subagent: "hollow".to_owned() }) };
    let id = lab.make("rundr", "Fix it in a hollow agent", checks_failed(), action, Mode::Send);
    lab.run_now("rundr", &id, "e1");
    assert!(lab.until(10.0, |l| l.said.lines().iter().any(|line| line.contains("is not an agent rundr knows how to start"))), "{:?}", lab.said.lines());
    assert!(lab.fake.runs().is_empty(), "nothing was started: {:?}", lab.fake.runs());
}
