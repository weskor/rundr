//! "When I run it" and the questions a script asks, end to end with no window: the engine over a fake core, the test playing the window (the socket and its session, `live.json`, the answer) and the agent's
//! program. A run from the palette is `RunNow` with the window's session; the question is read from `live.json`, as a window reads it.

use rundr_automations::asking::Waiting;
use rundr_automations::engine::{By, Command, live};
use rundr_automations::model::{Action, Mode, Outcome, Trigger};
use serde_json::json;

use crate::common::*;

const PICK: &str = "const range = await ui.pick({ title: 'Which range?', timeout: 3, items: [{ id: 'day', title: 'Yesterday' }, { id: 'week', title: 'A week' }] }); if (!range) return; return { send: { prompt: 'Summarise since ' + range } }";

fn code(source: &str) -> Action {
    Action::Code { code: source.to_owned(), args: None, to: None }
}

/// What a window reads of the questions that wait: `live.json`.
fn asking(lab: &Lab) -> Vec<Waiting> {
    live::read(&lab.dir()).map(|s| s.live.asking).unwrap_or_default()
}

fn run(lab: &Lab, id: &str) {
    lab.window(Command::RunNow { id: id.to_owned(), workspace: lab.key("rundr"), event: None }).expect("run it");
}

fn answer(lab: &Lab, id: &str, value: Option<serde_json::Value>) -> Result<rundr_automations::engine::Reply, String> {
    lab.window(Command::Answer { prompt: id.to_owned(), value })
}

mod slow {
    use super::*;

    /// Run from the palette → the question is in `live.json` for every window → the first answer wins → the prompt is typed into the agent once, `if: idle`, never forced. The script waited longer than its two seconds
    /// of its own time and was not stopped for it.
    #[test]
    fn a_run_from_the_palette_asks_waits_longer_than_the_scripts_own_time_and_types_the_answer_into_the_agent_once() {
        let mut lab = lab();
        lab.start();
        let id = lab.make("rundr", "Summarise", Trigger::Manual, code(PICK), Mode::Send);
        run(&lab, &id);
        assert!(lab.until(8.0, |l| asking(l).len() == 1), "the question is shown to the windows: {:?}", lab.said.lines());
        let q = asking(&lab).remove(0);
        assert_eq!((q.automation.as_str(), q.prompt.title.as_str()), (id.as_str(), "Which range?"));
        // Nobody answers for 2.4 seconds of real time: the script's own limit is 2 s, and it is not the script's time.
        std::thread::sleep(std::time::Duration::from_millis(2_400));
        assert!(lab.sends().is_empty() && asking(&lab).len() == 1, "it waits: {:?}", lab.said.lines());
        assert!(answer(&lab, &q.id, Some(json!("fortnight"))).is_err(), "a choice that was not offered is not taken");
        assert_eq!(asking(&lab).len(), 1, "and the question stays");
        answer(&lab, &q.id, Some(json!("week"))).expect("the first answer");
        assert!(answer(&lab, &q.id, Some(json!("day"))).is_err(), "another window's answer finds the question gone");
        assert!(lab.until(8.0, |l| l.sends().len() == 1), "the prompt arrived in the agent terminal: {:?}", lab.said.lines());
        let call = lab.sends().remove(0);
        assert_eq!((call.terminal.as_str(), call.only_if.as_deref(), call.force), ("t1", Some("idle"), false), "{call:?}");
        assert!(call.text.ends_with("Summarise since week"), "{call:?}");
        assert!(lab.until(5.0, |l| asking(l).is_empty() && !l.history("rundr").is_empty()));
        assert_eq!(lab.history("rundr").last().map(|r| r.outcome), Some(Outcome::Fired));
        lab.stop();
    }

    /// Escape gives the script `null`: this one then sends nothing. A question nobody answers ends the run, in the engine's time, as "nobody answered".
    #[test]
    fn a_cancelled_question_sends_nothing_and_one_nobody_answers_fails_the_run() {
        let mut lab = lab();
        lab.start();
        let id = lab.make("rundr", "Summarise", Trigger::Manual, code(PICK), Mode::Send);
        run(&lab, &id);
        assert!(lab.until(8.0, |l| asking(l).len() == 1));
        let q = asking(&lab).remove(0);
        answer(&lab, &q.id, None).expect("cancelled");
        assert!(lab.until(8.0, |l| l.history("rundr").iter().any(|r| r.automation == id)), "{:?}", lab.said.lines());
        assert!(lab.sends().is_empty());
        run(&lab, &id);
        assert!(lab.until(8.0, |l| asking(l).len() == 1));
        lab.advance(4_000);
        assert!(lab.until(8.0, |l| l.history("rundr").iter().filter(|r| r.automation == id).count() == 2), "{:?}", lab.said.lines());
        let last = lab.history("rundr").into_iter().rfind(|r| r.automation == id).expect("a run");
        assert_eq!(last.outcome, Outcome::Failed);
        assert!(last.output.contains("nobody answered"), "{:?}", last.output);
        // `live.json` is written after the history (it is debounced): the question leaves it a moment later.
        assert!(lab.until(8.0, |l| asking(l).is_empty()), "the question is gone from the windows: {:?}", lab.said.lines());
        assert!(lab.sends().is_empty());
        lab.stop();
    }
}

/// A run the command line started, or one a trigger started, opens no question for any window: nobody known to be a person is there to answer it.
#[test]
fn a_script_run_from_the_command_line_or_by_an_event_never_opens_a_question() {
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Summarise", Trigger::Manual, code(PICK), Mode::Send);
    // `rundr automation run`: shown what it does, `--yes`, and no session.
    let done = lab.claim(By::Cli, Command::RunNow { id: id.clone(), workspace: lab.key("rundr"), event: None }, None, true);
    assert!(done.is_ok(), "an automation set to When I run it may be run from the command line: {done:?}");
    assert!(lab.until(8.0, |l| l.history("rundr").iter().any(|r| r.automation == id)), "{:?}", lab.said.lines());
    let run = lab.history("rundr").remove(0);
    assert_eq!(run.outcome, Outcome::Failed);
    assert!(run.output.contains("never opens a question"), "{:?}", run.output);
    assert!(asking(&lab).is_empty() && lab.sends().is_empty());
    // Not confirmed, it is not run at all; and a timer's automation is not the command line's to run.
    let timer = lab.make("rundr", "Hourly", Trigger::Every { every: "1 hour".into(), tz: None }, code("return"), Mode::Send);
    assert!(lab.claim(By::Cli, Command::RunNow { id: id.clone(), workspace: lab.key("rundr"), event: None }, None, false).is_err());
    assert!(lab.claim(By::Cli, Command::RunNow { id: timer, workspace: lab.key("rundr"), event: None }, None, true).is_err());
    // The same with no session: a caller that only claims to be the window.
    assert!(lab.claim(By::Window, Command::RunNow { id, workspace: lab.key("rundr"), event: None }, None, false).is_err());
    lab.stop();
}
