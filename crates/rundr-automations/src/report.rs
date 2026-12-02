//! Whether an agent's own report says it is at its input line, and how much that report can be trusted.
//!
//! An agent that supports the program-status protocol (OSC 7501) tells the core what it is doing: `idle`, `working`, `done`, `blocked` (with a `kind`: `permission`, `question`, `auth`) or
//! `error`. The core stamps the word with the time it changed (`status_ms`). An agent that sends nothing has no word at all, and rundr cannot tell what it is doing from that.
//!
//! [`ready`] is the **positive** rule: only `idle` and `done` (the agent finished and waits for input) let anything be typed, and only while the word is not older than the terminal's own output
//! (below). Every other case is a reason, in words, why not: working, asking a question, no report, a word this version does not know, a report with no time, a report that has been overtaken.
//!
//! **Stale.** A report is a claim made at one moment. If the agent has been producing output since, by more than [`STALE_AFTER`], the claim is out of date (a hook that did not fire: the
//! agent started a turn and never said `working`). The host knows the time of the terminal's last output only for terminals it shows ([`Output`]); output the person's own keystrokes
//! and resizes cause is not the agent's ([`EXPLAINED`]). For other terminals the screen itself is the check (`crate::deliver` reads it twice, a moment apart, and wants it unchanged).

use crate::gate::{Ask, Cause, Why};
use crate::model::Ms;

/// A report is out of date when the terminal's own output is newer than it by more than this.
pub const STALE_AFTER: Ms = 10_000;

/// Output within this long after a keystroke, a resize or an attach is that, not the agent's.
pub const EXPLAINED: Ms = 1_500;

/// What the host knows of one terminal's report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The program's name ("Claude Code").
    pub name: String,
    /// The status word, if the program ever reported one.
    pub word: Option<String>,
    /// `permission`, `question` or `auth`, for `blocked`.
    pub kind: Option<String>,
    /// When the word last changed, in milliseconds since the epoch.
    pub since: Option<Ms>,
    /// When the terminal last produced output that was the agent's, as far as the host can tell (only for a terminal it shows).
    pub output: Option<Ms>,
}

/// `Ok` when the report says the agent is at its input line and the report is current; else why not, as the words of a row ("Claude Code is working").
pub fn ready(report: &Report) -> Result<(), String> {
    unready(report).map_or(Ok(()), |why| Err(why.words))
}

/// Why the report does not put the agent at its input line, with the kind of reason it is ([`Cause`]); nothing when it does and it is current.
pub fn unready(report: &Report) -> Option<Why> {
    let who = &report.name;
    let Some(word) = report.word.as_deref() else {
        return Some(Why::new(Cause::Unknown, format!("{who} has not reported a status, so rundr cannot tell that it is at its input line")));
    };
    match word {
        "idle" | "done" => {}
        "working" => return Some(Why::new(Cause::Working, format!("{who} is working"))),
        "blocked" => {
            let (ask, words) = match report.kind.as_deref() {
                Some("permission") => (Ask::Permission, format!("{who} is asking for permission")),
                Some("question") => (Ask::Question, format!("{who} is asking a question")),
                Some("auth") => (Ask::SignIn, format!("{who} needs you to sign in")),
                _ => (Ask::Answer, format!("{who} is waiting for your answer")),
            };
            return Some(Why::new(Cause::Asks(ask), words));
        }
        "error" => return Some(Why::new(Cause::Asks(Ask::Failed), format!("{who} reported an error and may be waiting for you"))),
        other => return Some(Why::new(Cause::Unknown, format!("{who} reported a status rundr does not know ({other})"))),
    }
    let Some(since) = report.since else {
        return Some(Why::new(Cause::Unknown, format!("{who}'s status has no time, so rundr cannot tell how old it is")));
    };
    if let Some(output) = report.output.filter(|o| *o > since + STALE_AFTER) {
        return Some(Why::new(Cause::Unknown, format!("{who}'s status ({word}) is {} older than what its terminal has shown since", seconds(output - since))));
    }
    None
}

fn seconds(ms: Ms) -> String {
    match ms / 1000 {
        s if s < 90 => format!("{s} s"),
        s => format!("{} min", s / 60),
    }
}

/// When a terminal last produced output that was the agent's: its bytes, less what a keystroke, a resize or an attach explains. Fed by the host for each terminal it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Output {
    last: Option<Ms>,
    explained_until: Ms,
}

impl Output {
    /// Output arrived.
    pub fn bytes(&mut self, now: Ms) {
        if now >= self.explained_until {
            self.last = Some(now);
        }
    }

    /// The person typed, the terminal was resized or attached: the output of the next [`EXPLAINED`] is not the agent's.
    pub fn explained(&mut self, now: Ms) {
        self.explained_until = self.explained_until.max(now + EXPLAINED);
    }

    /// The last output that was the agent's.
    pub fn agent(&self) -> Option<Ms> {
        self.last
    }
}
