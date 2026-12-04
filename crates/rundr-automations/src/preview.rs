//! The Test panel's engine: what one run of an automation would do for an event, **without doing it**. It runs the same preparation a real run does ([`crate::work::prepare`]: the
//! confined script, or the template with its fields and its data block) over a [`Sample`] context whose reads (the job's log, the thread, the request) are fixed example text, so
//! nothing is read from a forge and nothing is sent, started, notified or saved. The result says what would be typed, where it would go, what the script returned and what state it
//! would keep.

use std::rc::Rc;

use serde_json::{Value, json};

use crate::deliver::Dest;
use crate::model::{Action, Event, Mode, Ms, Target};
use crate::prompt::flatten;
use crate::run::{self, Begin, Fail};
use crate::script::Space;
use crate::work::{self, Context};

/// The reads of a test: example text, plainly marked, in the shape the real reads have.
pub struct Sample;

pub const SAMPLE_LOG: &str = "(a sample log: a test never reads a forge)\n   Compiling app v0.1.0\nerror[E0308]: mismatched types\n  --> src/upload.rs:42:9\nerror: could not compile `app` (lib test) due to 1 previous error";

impl crate::work::Asks for Sample {}

impl Context for Sample {
    fn log_tail(&self, _: Option<&Event>, _: Option<&str>, lines: usize) -> Result<String, String> {
        let all: Vec<&str> = SAMPLE_LOG.lines().collect();
        Ok(all[all.len().saturating_sub(lines)..].join("\n"))
    }
    fn thread(&self, _: Option<&Event>) -> Result<Value, String> {
        Ok(json!({ "file": "src/upload.rs", "line": 42, "summary": "a thread of 1 comment from alice on src/upload.rs:42", "notes": [{ "login": "alice" }] }))
    }
    fn changed(&self) -> Result<(String, Vec<String>), String> {
        Ok(("Since the agent stopped".to_owned(), vec!["src/upload.rs".to_owned(), "src/retry.rs".to_owned()]))
    }
    fn request(&self) -> Result<Value, String> {
        Ok(json!({ "request": "!12", "number": 12, "title": "Add retries to the uploader", "state": "open", "target": "origin/main" }))
    }
    fn git_status(&self) -> Result<Value, String> {
        Ok(json!({ "branch": "feature/retries", "head": "a1b2c3d4e5f6", "target": "origin/main", "behindTarget": 0, "dirty": 2 }))
    }
    fn agent_state(&self) -> Result<Value, String> {
        Ok(json!({ "status": "idle", "since": null }))
    }
}

/// What to test: an automation as the editor has it, and the event to try it on.
pub struct Test<'a> {
    pub name: &'a str,
    pub action: &'a Action,
    pub mode: Mode,
    pub to: Option<&'a Target>,
    /// The terminal that created the automation: the default recipient.
    pub creator: Option<&'a str>,
    /// The event (an event trigger); none for a timer.
    pub event: Option<Event>,
    /// The script's saved state, and how many runs it has had.
    pub state: Option<Value>,
    pub runs: u64,
    pub space: Space,
    pub now: Ms,
}

/// What the run would do.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// A message would go out.
    Sends {
        /// The instruction: what the template or the script wrote, with its fields filled in.
        instruction: String,
        /// The data block that follows it, labelled as untrusted data, as it is typed.
        block: Option<String>,
        /// The one line that would be typed into the terminal (a line break there is Enter, so the text is on one line).
        typed: String,
        /// Where it would go, in words.
        to: String,
        /// Whether Enter would be pressed after it.
        enter: bool,
        /// A notification, not a message: nothing is sent anywhere.
        notice: bool,
    },
    /// The script decided to send nothing (an event it ignores).
    Nothing,
    /// A prompt that would not be sent (over 32 KiB).
    Skipped(String),
    /// The script failed, broke a limit or returned something malformed: the real run would be recorded as failed and never wake an agent.
    Failed(String),
    /// A shell command: shown, never run by a test.
    Shell(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub verdict: Verdict,
    /// The state the script would keep, when it returned one.
    pub state: Option<Value>,
    /// The script would end the automation.
    pub done: bool,
    /// What the program printed with `console.log`.
    pub logs: Option<String>,
}

/// Where a message goes, in words: the way the destination reads in a history line.
pub fn destination(dest: &Dest, creator: Option<&str>) -> String {
    match dest {
        Dest::Agent { preferred: Some(p), strict: true } => format!("the agent terminal {p}"),
        Dest::Agent { preferred: Some(p), strict: false } => format!("the terminal that created it ({p}), else the workspace's agent"),
        Dest::Agent { preferred: None, .. } => match creator {
            Some(c) => format!("the terminal that created it ({c}), else the workspace's agent"),
            None => "the workspace's agent terminal (the focused one, else the only one)".to_owned(),
        },
        Dest::Fresh { program, .. } => format!("a new {program} agent in a new tab of the workspace"),
        Dest::Notify { .. } => "a notification (no agent)".to_owned(),
    }
}

/// Runs the preparation of a run for `t` and says what it would do. Never reads a forge, a terminal or the disk, and never writes.
pub fn test(t: Test<'_>) -> Preview {
    if let Action::Shell { command } = t.action {
        return Preview { verdict: Verdict::Shell(command.clone()), state: None, done: false, logs: None };
    }
    let begin = Begin {
        id: "test".to_owned(),
        name: t.name.to_owned(),
        event: t.event.clone(),
        slot: None,
        late: false,
        action: t.action.clone(),
        mode: t.mode,
        to: t.to.cloned(),
        creator: t.creator.map(str::to_owned),
        state: t.state.clone(),
        runs: t.runs,
        failures: 0,
        shell: Err("a test runs nothing".to_owned()),
        wait_turn: false,
        tell_parent: false,
        by: Default::default(),
    };
    match work::prepare(&begin, t.space, Rc::new(Sample), t.now) {
        Err(Fail::Failed { words }) => Preview { verdict: Verdict::Failed(words), state: None, done: false, logs: None },
        Err(Fail::Skip { words }) => Preview { verdict: Verdict::Skipped(words), state: None, done: false, logs: None },
        Ok(p) => {
            let verdict = match p.send {
                None => Verdict::Nothing,
                Some(out) => {
                    let dest = run::dest_of(&begin, out.subagent.as_ref());
                    let notice = matches!(dest, Dest::Notify { .. });
                    let (instruction, block) = match out.text.split_once("\n\nExternal ") {
                        Some((before, after)) => (before.to_owned(), Some(format!("External {after}"))),
                        None => (out.text.clone(), None),
                    };
                    Verdict::Sends { typed: flatten(&out.text), to: destination(&dest, t.creator), enter: begin.mode == Mode::Send && !notice, instruction, block, notice }
                }
            };
            Preview { verdict, state: p.state, done: p.done, logs: p.logs }
        }
    }
}
