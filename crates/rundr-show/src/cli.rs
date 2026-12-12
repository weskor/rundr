//! `rundr show`: the grammar, the lines and the exit codes, all pure. [`parse`] turns the words after `show` into a [`Verb`]; the process that runs it (`rundr_service::show_cli`) reads the spec,
//! asks the engine and loops until the wait is over, and says what happened in the lines here. Exit codes (docs/agent-panel.md, "The command"): [`EXIT_OK`], [`EXIT_REFUSED`], [`EXIT_USAGE`],
//! [`EXIT_NO_ENGINE`], [`EXIT_NO_ANSWER`], [`EXIT_ENDED`].

use std::io::Read;
use std::time::Duration;

use crate::answer::Answer;
use crate::spec::{Issue, MAX_BYTES};
use crate::waiting::Outcome;

/// Shown; with `--wait`, answered.
pub const EXIT_OK: i32 = 0;
/// Refused: the catalog, a limit, a terminal the core does not know, the table is full, the engine is stopping. Never a connection that broke: that is [`EXIT_NO_ENGINE`].
pub const EXIT_REFUSED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
/// No engine runs, or it did not answer.
pub const EXIT_NO_ENGINE: i32 = 3;
/// The time passed with no answer: `rundr show --wait --showing N` asks again.
pub const EXIT_NO_ANSWER: i32 = 4;
/// It ended without an answer: cleared, replaced, or the terminal is gone.
pub const EXIT_ENDED: i32 = 5;

/// How long a wait lasts when `--timeout` is not given, and the least and the most it may be, in seconds.
pub const DEFAULT_TIMEOUT_S: u64 = 90;
pub const MIN_TIMEOUT_S: u64 = 1;
pub const MAX_TIMEOUT_S: u64 = 3600;

/// How often a wait asks the engine again.
pub const ASK_EVERY: Duration = Duration::from_millis(300);

/// Where a spec is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(String),
    Stdin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    /// The help text: `--help`, `-h`.
    Help,
    /// Print the catalog ([`crate::docs`]): no engine is needed.
    Catalog,
    /// Take this terminal's content away.
    Clear,
    /// Show a spec.
    Show { spec: Source },
    /// Wait for the answer; with a spec, show it first; with `showing`, wait for that showing and no other. With neither, wait for whatever the terminal shows now.
    Wait { spec: Option<Source>, showing: Option<u64>, timeout_s: u64 },
}

/// What is wrong with the words given, as a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub words: String,
}

pub const USAGE: &str = "usage: rundr show <file|-> | --wait [--timeout S] [--showing N | <file|->] | --clear | --catalog";

/// What `rundr show --help` prints (exit 0).
pub const HELP: &str = "\
rundr show: put something in this terminal's Agent panel, and wait for the person's answer (it needs rundr's engine to run, and runs in a terminal of rundr's: it reads HC_TERMINAL_ID).

  rundr show <file|->                         show this spec in place of what this terminal shows (`-` reads it from standard input)
  rundr show --wait <file|->                  show it and wait for the answer: one line of JSON on standard output
  rundr show --wait --showing N [--timeout S] wait for the answer to showing N (the number `shown (#N)` said) and to no other; S is 1 to 3600 seconds (default 90)
  rundr show --wait [--timeout S]             wait for the answer to whatever this terminal shows now, whichever showing that is (prefer --showing N)
  rundr show --clear                          take this terminal's content away
  rundr show --catalog                        print the components, their props, the answer and the limits

Exit codes: 0 shown (with --wait: answered), 1 refused (the words say why), 2 usage, 3 the engine is not running or did not answer,
4 no answer yet (the time passed; the line names the `rundr show --wait --showing N` that asks again and does not show again),
5 it ended without an answer (cleared, replaced by another showing, or the terminal is gone).
";

fn usage(words: impl Into<String>) -> Usage {
    Usage { words: words.into() }
}

/// The words after `show` as a [`Verb`]. An option that is not known is refused, never ignored.
pub fn parse(args: &[String]) -> Result<Verb, Usage> {
    if args.iter().take_while(|a| *a != "--").any(|a| matches!(a.as_str(), "-h" | "--help" | "help")) {
        return Ok(Verb::Help);
    }
    let (mut wait, mut clear, mut catalog) = (false, false, false);
    let mut timeout: Option<u64> = None;
    let mut showing: Option<u64> = None;
    let mut sources: Vec<Source> = Vec::new();
    let mut options_over = false;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if options_over || word == "-" || !word.starts_with('-') {
            sources.push(if word == "-" { Source::Stdin } else { Source::File(word.to_owned()) });
            continue;
        }
        match word {
            "--" => options_over = true,
            "--wait" => wait = true,
            "--clear" => clear = true,
            "--catalog" => catalog = true,
            "--timeout" => {
                let value = words.next().ok_or_else(|| usage("--timeout needs the seconds to wait."))?;
                timeout = Some(seconds(value)?);
            }
            "--showing" => {
                let value = words.next().ok_or_else(|| usage("--showing needs the number of the showing: `shown (#N)` said it."))?;
                showing = Some(number(value)?);
            }
            _ if word.starts_with("--showing=") => showing = Some(number(&word["--showing=".len()..])?),
            _ if word.starts_with("--timeout=") => timeout = Some(seconds(&word["--timeout=".len()..])?),
            other => return Err(usage(format!("{other:?} is not an option of rundr show."))),
        }
    }
    if sources.len() > 1 {
        return Err(usage("Give one spec: a file, or - for standard input."));
    }
    let source = sources.pop();
    if clear || catalog {
        if wait || timeout.is_some() || showing.is_some() || source.is_some() || (clear && catalog) {
            return Err(usage("--clear and --catalog stand alone: they do not go with a spec, --wait, --showing, --timeout or each other."));
        }
        return Ok(if clear { Verb::Clear } else { Verb::Catalog });
    }
    if timeout.is_some() && !wait {
        return Err(usage("--timeout is for --wait."));
    }
    if showing.is_some() && (!wait || source.is_some()) {
        return Err(usage("--showing N is for --wait with no spec: it waits for that showing."));
    }
    match (wait, source) {
        (true, spec) => Ok(Verb::Wait { spec, showing, timeout_s: timeout.unwrap_or(DEFAULT_TIMEOUT_S) }),
        (false, Some(spec)) => Ok(Verb::Show { spec }),
        (false, None) => Err(usage("Say what to show: a file, or - for standard input.")),
    }
}

fn number(text: &str) -> Result<u64, Usage> {
    text.parse::<u64>().map_err(|_| usage(format!("--showing is the number of a showing, as `shown (#N)` says it; {text:?} is not.")))
}

fn seconds(text: &str) -> Result<u64, Usage> {
    match text.parse::<u64>() {
        Ok(s) if (MIN_TIMEOUT_S..=MAX_TIMEOUT_S).contains(&s) => Ok(s),
        _ => Err(usage(format!("--timeout is a whole number of seconds, {MIN_TIMEOUT_S} to {MAX_TIMEOUT_S}; {text:?} is not."))),
    }
}

/// A spec read from `reader`: at most [`MAX_BYTES`], and no further than one byte past them (a stream that goes on is never read to its end).
pub fn read_spec(reader: &mut dyn Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| format!("the spec cannot be read: {e}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("the spec is longer than {MAX_BYTES} bytes, which is the most a spec may be"));
    }
    String::from_utf8(bytes).map_err(|_| "the spec is not UTF-8 text".to_owned())
}

/// Text as one line of plain characters: what comes back may quote the agent's own spec, and a control character in it would be sent to the terminal.
pub fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

/// Every issue, one a line, in [`Issue`]'s own words.
pub fn issue_lines(issues: &[Issue]) -> String {
    issues.iter().map(|i| plain(&i.to_string())).collect::<Vec<_>>().join("\n")
}

/// What is said to a caller that is not in a terminal the core knows. `why`: what the engine found.
pub fn not_a_terminal(why: &str) -> String {
    format!("rundr show is for an agent in a rundr terminal: {why}")
}

/// The line of a spec that was shown.
pub fn shown_line(seq: u64) -> String {
    format!("shown (#{seq})")
}

pub const CLEARED_LINE: &str = "cleared";

/// The answer as the agent reads it: one line of JSON.
pub fn answer_line(answer: &Answer) -> String {
    serde_json::to_string(answer).unwrap_or_default()
}

/// How a wait ended, as the exit code and the line (the answer on standard output, everything else on standard error).
pub fn outcome_lines(outcome: &Outcome) -> (i32, String) {
    match outcome {
        Outcome::Answered(answer) => (EXIT_OK, answer_line(answer)),
        Outcome::NoAnswerYet { showing: Some(seq) } => (EXIT_NO_ANSWER, format!("the person has not answered yet: `rundr show --wait --showing {seq}` waits again for this showing (it does not show again)")),
        Outcome::NoAnswerYet { showing: None } => (EXIT_NO_ANSWER, "the person has not answered yet: `rundr show --wait` waits again (it does not show again)".to_owned()),
        Outcome::NotHeard { showing: Some(seq) } => (EXIT_NO_ENGINE, format!("the engine did not answer in time: it is not known whether the person answered; `rundr show --wait --showing {seq}` asks again for this showing (it does not show again)")),
        Outcome::NotHeard { showing: None } => (EXIT_NO_ENGINE, "the engine did not answer in time: it is not known what this terminal shows".to_owned()),
        Outcome::Nothing => (EXIT_ENDED, "nothing is shown in this terminal: there is nothing to wait for".to_owned()),
        Outcome::Cleared => (EXIT_ENDED, "it ended without an answer: what this terminal showed was cleared".to_owned()),
        Outcome::Ended => (EXIT_ENDED, "it ended without an answer: the terminal ended".to_owned()),
        Outcome::Replaced => (EXIT_ENDED, "it ended without an answer: something newer replaced what was waited for".to_owned()),
    }
}
