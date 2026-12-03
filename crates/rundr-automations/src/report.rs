//! What the core's record says an agent is doing, as the words of a row. An agent that supports the program-status protocol (OSC 7501) tells the core: `idle`, `working`, `done`, `blocked` (with a
//! `kind`: `permission`, `question`, `auth`) or `error`; one that sends nothing has no word at all, and nobody can tell what it is doing from that.
//!
//! **An agent at rest** is one that says `idle` or `done`: `done` is what an agent reports when its turn has ended and it waits for the next prompt, so an automation that waited for `idle` alone would
//! wait for ever on any agent that rests in `done`. The core's `terminal.send` has an atomic condition only for `idle` (`if: "idle"`: it types only when the word is exactly that, and answers
//! `status_mismatch` otherwise); it has none for `done` (`if` accepts `idle` or `working`), so [`Rest::Done`] is sent without one, after the record and the screen were checked. A program that is
//! `blocked` is refused by the core whatever `if` says. `error` may be waiting for the person, and a program with no word is not known to be at its input line: neither is at rest.
//!
//! [`judge`] is the judgement made first from the record rundr already has, so that a message that cannot go is not sent and its row says why in words, without a call. An answer of the core
//! that disagrees (the word changed in between) is mapped to the same words by the host.

use crate::gate::{Ask, Cause, Why};

/// What the host knows of one terminal's record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The program's name ("Claude Code").
    pub name: String,
    /// The status word, if the program ever reported one.
    pub word: Option<String>,
    /// `permission`, `question` or `auth`, for `blocked`.
    pub kind: Option<String>,
}

/// How an agent at rest says so: which word of the record put it there, and so what the call to `terminal.send` can ask of the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    /// `idle`: `terminal.send` is called with `if: "idle"`, so the core itself refuses a word that changed.
    Idle,
    /// `done`: the core has no `if` for it, so the call has none; what it answers says whether the word had changed ([`Rest::kept_in`]).
    Done,
}

impl Rest {
    /// Whether the status the core says the text went in on is still one of rest. For [`Rest::Idle`] the core's `if` guarantees it; for [`Rest::Done`] nothing did, and a word that is neither
    /// `done` nor `idle` (the agent turned `working` or reported an error between the check and the send, or it has no word any more) means the text went into an agent that was not at rest.
    pub fn kept_in(self, status: Option<&str>) -> bool {
        match self {
            Rest::Idle => true,
            Rest::Done => matches!(status, Some("idle" | "done")),
        }
    }
}

/// Whether the report puts the agent at rest (`idle`, or `done`), or why not, in the cause that decides what the row offers.
pub fn judge(report: &Report) -> Result<Rest, Why> {
    let who = &report.name;
    let Some(word) = report.word.as_deref() else {
        return Err(Why::new(Cause::Unknown, format!("{who} has not reported a status, so rundr cannot tell that it is at its input line")));
    };
    match word {
        "idle" => Ok(Rest::Idle),
        "done" => Ok(Rest::Done),
        "working" => Err(Why::new(Cause::Working, format!("{who} is working"))),
        "blocked" => {
            let (ask, words) = match report.kind.as_deref() {
                Some("permission") => (Ask::Permission, format!("{who} is asking for permission")),
                Some("question") => (Ask::Question, format!("{who} is asking a question")),
                Some("auth") => (Ask::SignIn, format!("{who} needs you to sign in")),
                _ => (Ask::Answer, format!("{who} is waiting for your answer")),
            };
            Err(Why::new(Cause::Asks(ask), words))
        }
        "error" => Err(Why::new(Cause::Asks(Ask::Failed), format!("{who} reported an error and may be waiting for you"))),
        other => Err(Why::new(Cause::Unknown, format!("{who} reported a status rundr does not know ({other})"))),
    }
}

/// How old a report is, for a line of `rundr automation why`: "12 s", "5 min".
pub fn age(ms: i64) -> String {
    match ms.max(0) / 1000 {
        s if s < 90 => format!("{s} s"),
        s if s < 5400 => format!("{} min", s / 60),
        s => format!("{} h", s / 3600),
    }
}
