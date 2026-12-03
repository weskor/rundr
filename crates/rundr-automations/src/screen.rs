//! The one guard rundr keeps over the core's own checks for an **unattended** send: "the visible screen looks like a choice, a confirmation, a password prompt, a pager or an editor".
//!
//! herdr-core decides whether text goes in (`terminal.send --if idle`: the program's own status word, the person's draft, a blocked program). rundr adds one thing for messages nobody asked for at
//! this moment (an automation's, a replayed event): before sending it reads the terminal's visible screen (`terminal.read`, which touches nothing) and waits if the screen asks something a sent
//! line could answer, whatever the status word says (a program that reported `idle` and then opened a dialog it did not report). It has **one meaning** and nothing else is read off the screen:
//! it does not look for the agent's input line, for what is on it, or for whether the agent is working: the core's status word says those.
//!
//! [`PATTERNS`] is the table, a row per thing a screen can ask, with a test each (`screen_tests.rs`). The wording of those prompts is what the programs print, reconstructed from their strings; none
//! was checked against a real Claude Code, Codex, OpenCode or omp. A miss lets an unattended message through to a program that reports `idle` (the core's checks still apply); a false alarm
//! holds it, and says why in the row.
//!
//! No I/O: the host hands over the screen as text.

/// How many of the last rows that show something the patterns read.
pub const TAIL: usize = 12;

/// What kind of thing a refused screen is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Options to choose from.
    Choice,
    /// A question to confirm.
    Confirm,
    /// A password or a code.
    Secret,
    Pager,
    Editor,
}

/// How a pattern looks at the screen.
#[derive(Clone, Copy, Debug)]
pub enum Look {
    /// Two or more numbered options (`1. Yes`) in the last [`TAIL`] rows, one with a selection marker (`❯`, `›`, `>`, `▶`, `●`).
    Numbered,
    /// One of the words (compared in lower case) in one of the last `n` rows that show something.
    Last(usize, &'static [&'static str]),
    /// The last row that shows something is exactly one of these.
    Ends(&'static [&'static str]),
}

/// One thing a screen that must not be sent to can look like.
#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub name: &'static str,
    pub kind: Kind,
    pub look: Look,
}

/// The table: every screen is read against it, in this order. A pattern is one row here and one test in `screen_tests.rs`.
pub const PATTERNS: &[Pattern] = &[
    Pattern { name: "numbered-options", kind: Kind::Choice, look: Look::Numbered },
    Pattern { name: "menu-keys", kind: Kind::Choice, look: Look::Last(4, &["enter to select", "enter to confirm", "esc to cancel", "↑/↓ to navigate", "↑↓ to select", "press a number to choose", "enter confirm"]) },
    Pattern { name: "permission-dialog", kind: Kind::Confirm, look: Look::Last(TAIL, &["permission required", "allow once", "always allow"]) },
    Pattern { name: "yes-no", kind: Kind::Confirm, look: Look::Last(3, &["(y/n", "[y/n", "(yes/no)", "[yes/no]"]) },
    Pattern { name: "press-enter", kind: Kind::Confirm, look: Look::Last(3, &["press enter", "press return", "press any key", "hit enter to continue"]) },
    Pattern { name: "password", kind: Kind::Secret, look: Look::Last(2, &["password:", "password for ", "passphrase", "enter pin", "verification code:"]) },
    Pattern { name: "pager", kind: Kind::Pager, look: Look::Ends(&[":", "(END)", "--More--", "-- More --"]) },
    Pattern { name: "pager-help", kind: Kind::Pager, look: Look::Last(1, &["press h for help", "press q to quit", "(press q"]) },
    Pattern { name: "editor", kind: Kind::Editor, look: Look::Last(3, &["-- insert --", "-- visual", "-- replace --", "-- normal --", "vim - vi improved", "gnu nano", "^x exit", "^g get help", "^o write out"]) },
];

/// Why a screen was refused: the pattern that did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub pattern: &'static str,
    pub kind: Kind,
}

impl Refusal {
    /// Why, for the row of a message that waits; `who` is the program's name ("Claude Code").
    pub fn words(&self, who: &str) -> String {
        match self.kind {
            Kind::Choice => format!("{who} is asking you to choose"),
            Kind::Confirm => format!("{who} is asking you to confirm"),
            Kind::Secret => format!("a password is being asked for in {who}'s terminal"),
            Kind::Pager => format!("a pager is open in {who}'s terminal"),
            Kind::Editor => format!("an editor is open in {who}'s terminal"),
        }
    }

    /// What this refusal is, as a cause.
    pub const fn cause(&self) -> crate::gate::Cause {
        use crate::gate::{Ask, Cause};
        Cause::Asks(match self.kind {
            Kind::Choice => Ask::Choice,
            Kind::Confirm => Ask::Confirm,
            Kind::Secret => Ask::Secret,
            Kind::Pager => Ask::Pager,
            Kind::Editor => Ask::Editor,
        })
    }
}

/// [`guard`], saying what it matched: the rows of the screen that made the pattern match, as the screen shows them (trimmed at the end).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explained {
    pub refusal: Option<Refusal>,
    pub matched: Vec<String>,
}

/// Why an unattended message waits for this screen (the first pattern of [`PATTERNS`] that matches), or nothing when the screen asks nothing.
pub fn guard(screen: &str) -> Option<Refusal> {
    explain(screen).refusal
}

/// [`guard`], with the rows it matched.
pub fn explain(screen: &str) -> Explained {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).filter(|r| !r.trim().is_empty()).collect();
    for p in PATTERNS {
        let matched = p.look.matched(&rows);
        if !matched.is_empty() {
            return Explained { refusal: Some(Refusal { pattern: p.name, kind: p.kind }), matched };
        }
    }
    Explained { refusal: None, matched: Vec::new() }
}

impl Look {
    /// The rows of `rows` (the rows that show something) that make this look match (none: it does not).
    fn matched(&self, rows: &[&str]) -> Vec<String> {
        let tail = |n: usize| &rows[rows.len().saturating_sub(n)..];
        match *self {
            Look::Numbered => {
                let rows = tail(TAIL);
                if numbered(rows) { rows.iter().filter(|r| option_of(r).is_some()).map(|r| (*r).to_owned()).collect() } else { Vec::new() }
            }
            Look::Last(n, words) => tail(n).iter().filter(|r| words.iter().any(|w| r.to_lowercase().contains(&w.to_lowercase()))).map(|r| (*r).to_owned()).collect(),
            Look::Ends(ends) => rows.last().filter(|r| ends.contains(&r.trim())).map(|r| vec![(*r).to_owned()]).unwrap_or_default(),
        }
    }
}

/// The selection markers a menu draws before the chosen option.
const MARKERS: &[char] = &['❯', '›', '>', '▶', '▸', '►', '●', '◉', '➤', '→', '*'];

/// The characters a box or a bar is drawn with at the edge of a row.
const FRAME: &[char] = &['│', '┃', '║', '|'];

/// A row that is a numbered option: its marker (if it has one) and that it has a number, a dot or bracket and a word.
fn option_of(row: &str) -> Option<bool> {
    let t = row.trim_start_matches(|c: char| c.is_whitespace() || FRAME.contains(&c));
    let (marked, rest) = match t.chars().next() {
        Some(c) if MARKERS.contains(&c) => (true, t[c.len_utf8()..].trim_start()),
        _ => (false, t),
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let after = &rest[digits..];
    let numbered = (1..=2).contains(&digits) && (after.starts_with(". ") || after.starts_with(") "));
    numbered.then_some(marked)
}

fn numbered(tail: &[&str]) -> bool {
    let options: Vec<bool> = tail.iter().filter_map(|r| option_of(r)).collect();
    options.len() >= 2 && options.iter().any(|marked| *marked)
}
