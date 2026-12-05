//! What rundr sees in a terminal, and what it would do about sending there: the answer to "why isn't it sending?" (`rundr automation why`, the page's panel).
//!
//! The core's facts come first: whether the terminal is an agent, the status word it last reported, how old it is, whether any report was ever received, and so whether an unattended
//! `terminal.send` would be attempted at all, and how (`if: "idle"` for an agent that says `idle`, no `if` for one that says `done`: [`crate::report::judge`], the judgement the delivery machine
//! makes from the same record). The screen guard comes second ([`crate::screen`]): the one extra thing an
//! unattended send reads off the visible screen, whether it asks something a sent line could answer.
//!
//! No I/O: the host hands over what it observed ([`Observed`]).

use crate::gate::{self, Cause, Why};
use crate::integration;
use crate::model::Ms;
use crate::report::{self, Report, Rest};
use crate::screen;

/// What kind of terminal it is, as far as the host can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It reported itself as an agent.
    Agent,
    /// It runs a known agent program but has never reported a status (so the host does not list it as an agent).
    Silent,
    /// Neither.
    Other,
}

/// Everything the host saw of one terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct Observed {
    pub address: String,
    /// The workspace's name, where the host knows it.
    pub workspace: String,
    pub kind: Kind,
    /// The program's key (`claude`) and name ("Claude Code"); empty when unknown.
    pub program_key: String,
    pub program: String,
    /// The core's record of the status: the word, the kind of a block, how long ago the word last changed, and whether any report was ever received.
    pub word: Option<String>,
    pub report_kind: Option<String>,
    pub age: Option<Ms>,
    pub reported: bool,
    /// The visible screen as text (`terminal.read`), or why it could not be read.
    pub screen: Result<String, String>,
}

/// The judgement of one way of sending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub who: &'static str,
    /// Whether a call to `terminal.send` would be made.
    pub sends: bool,
    pub words: String,
}

/// What rundr makes of an [`Observed`] terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnosis {
    pub observed: Observed,
    /// Why an unattended `terminal.send` would not be attempted from the core's record (a terminal that is not an agent: why it is not); none: it would.
    pub report: Option<Why>,
    /// By which word the agent is at rest when it would be (`idle`: sent with `if: "idle"`; `done`: sent without `if`).
    pub rest: Option<Rest>,
    /// The screen guard: the pattern that holds an unattended message, and the rows that made it match.
    pub guard: Option<screen::Refusal>,
    pub matched: Vec<String>,
    pub decisions: Vec<Decision>,
    /// What to do about a terminal that never reports.
    pub hint: Option<String>,
}

/// The name the words use for the program.
fn who_of(o: &Observed) -> String {
    if o.program.is_empty() { "the terminal".to_owned() } else { o.program.clone() }
}

/// By which word the agent is at rest, or why an unattended `terminal.send` would not be attempted: not an agent, or the report's own reason (with what to do about it where it never reported).
fn judged(o: &Observed) -> Result<Rest, Why> {
    match o.kind {
        Kind::Other => Err(Why::new(Cause::NotAgent, format!("{} is not a known agent", who_of(o)))),
        Kind::Silent | Kind::Agent => report::judge(&Report { name: who_of(o), word: o.word.clone(), kind: o.report_kind.clone() }).map_err(|why| {
            let silent = why.cause == Cause::Unknown && o.word.is_none();
            if silent { why.hinted(Some(integration::hint(&o.program_key, &o.program))) } else { why }
        }),
    }
}

/// What an unattended send to an agent at rest by `rest` calls: the one thing that differs between the two words.
fn calls(rest: Rest) -> &'static str {
    match rest {
        Rest::Idle => "would call terminal.send with if: \"idle\" (never force)",
        Rest::Done => "would call terminal.send without if (the core has none for done; never force): the record and the screen are checked first, and if the agent turns out to be working by then the message goes in anyway and the history says so",
    }
}

/// What rundr makes of the terminal it observed.
pub fn diagnose(observed: Observed) -> Diagnosis {
    let judged = judged(&observed);
    let (rest, report) = (judged.as_ref().ok().copied(), judged.as_ref().err().cloned());
    let who = who_of(&observed);
    let hint = report.as_ref().and_then(|w| w.hint.clone());
    let (guard, matched) = match &observed.screen {
        Ok(text) => {
            let e = screen::explain(text);
            (e.refusal, e.matched)
        }
        Err(_) => (None, Vec::new()),
    };
    // An automation that sends: the core's record first, then the screen guard.
    let enter = match (&judged, &observed.screen, guard) {
        (Err(why), _, _) => Decision { who: "Automation, send mode", sends: false, words: format!("would wait: {}", why.words) },
        (Ok(_), Err(why), _) => Decision { who: "Automation, send mode", sends: false, words: format!("would wait: could not read the screen ({why})") },
        (Ok(_), Ok(_), Some(refusal)) => Decision { who: "Automation, send mode", sends: false, words: format!("would wait: {}", refusal.words(&who)) },
        (Ok(rest), Ok(_), None) => Decision { who: "Automation, send mode", sends: true, words: calls(*rest).to_owned() },
    };
    let held = Decision { who: "Automation, hold mode", sends: false, words: "would hold the message for you: it waits in rundr until you send, edit or discard it".to_owned() };
    // A person's own send: no `if`, no screen guard, never `force`; only a terminal the core has no word for is asked about first.
    let own = match &report {
        Some(why) if gate::options(why.cause).anyway => {
            Decision { who: "Your own send", sends: false, words: format!("would ask first: \"{}\" (Send anyway, Copy instead, Cancel)", why.cause.headline(&gate::headline_subject(&who, &observed.workspace))) }
        }
        _ => Decision { who: "Your own send", sends: true, words: "would call terminal.send (no if, never force): the core waits for your draft, and refuses a blocked program".to_owned() },
    };
    Diagnosis { observed, report, rest, guard, matched, decisions: vec![held, enter, own], hint }
}

impl Diagnosis {
    /// What was seen, one fact a row: `(what, what rundr sees)`. The rows of the page's panel and the first block of [`Diagnosis::render`]: the core's facts first, the screen guard second.
    pub fn facts(&self) -> Vec<(String, String)> {
        let o = &self.observed;
        let mut lines: Vec<(String, String)> = Vec::new();
        let place = if o.workspace.is_empty() { String::new() } else { format!(" in {}", o.workspace) };
        let program = if o.program.is_empty() { "unknown program".to_owned() } else if o.program_key.is_empty() { o.program.clone() } else { format!("{} ({})", o.program, o.program_key) };
        lines.push((
            "Terminal".to_owned(),
            format!(
                "{}{place}: {program}, {}",
                o.address,
                match o.kind {
                    Kind::Agent => "an agent",
                    Kind::Silent => "a known agent program that has not reported a status",
                    Kind::Other => "not a known agent",
                }
            ),
        ));
        lines.push(("Status word".to_owned(), match &o.word {
            Some(word) => format!("{word}{}", o.report_kind.as_deref().map(|k| format!(" ({k})")).unwrap_or_default()),
            None if o.reported => "none now (it reported before, and the status was cleared)".to_owned(),
            None => "none".to_owned(),
        }));
        lines.push(("Status age".to_owned(), o.age.map_or("not known".to_owned(), |a| rundr_when::since(a.max(0) as u64))));
        lines.push(("Ever reported".to_owned(), if o.reported || o.word.is_some() { "yes".to_owned() } else { "no: the core has never had a report from it".to_owned() }));
        lines.push((
            "Unattended send".to_owned(),
            match (&self.report, self.rest) {
                (Some(why), _) => format!("would not be attempted: {}", why.words),
                (None, Some(Rest::Done)) => "would be attempted without if: the core says it is done, and it has no if for done".to_owned(),
                (None, _) => "would be attempted with if: \"idle\": the core says it is idle".to_owned(),
            },
        ));
        lines.push((
            "Screen guard".to_owned(),
            match (&o.screen, &self.guard) {
                (Err(why), _) => format!("the screen could not be read: {why}"),
                (Ok(_), Some(r)) => format!("holds an unattended message: the pattern \"{}\" ({})", r.pattern, r.words(&who_of(o))),
                (Ok(_), None) => "the screen asks nothing a sent line could answer".to_owned(),
            },
        ));
        for (i, row) in self.matched.iter().enumerate() {
            // The box the agent draws around its dialog is not what matched (and is not in every font): the words are.
            let words = row.trim_matches(|c: char| c.is_whitespace() || "│┃║╭╮╰╯─".contains(c));
            lines.push((if i == 0 { "Matched lines" } else { "" }.to_owned(), format!("\u{201c}{words}\u{201d}")));
        }
        lines
    }

    /// The whole answer, as the lines `rundr automation why` prints and the page's panel copies.
    pub fn render(&self) -> String {
        let lines = self.facts();
        let width = lines.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
        let mut out = String::new();
        for (k, v) in &lines {
            out.push_str(&format!("{k:<width$}  {v}\n"));
        }
        out.push('\n');
        let width = self.decisions.iter().map(|d| d.who.chars().count()).max().unwrap_or(0);
        for d in &self.decisions {
            out.push_str(&format!("{:<width$}  {}\n", d.who, d.words));
        }
        if let Some(hint) = &self.hint {
            out.push_str(&format!("\n{hint}\n"));
        }
        out
    }
}
