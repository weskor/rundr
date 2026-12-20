//! `rundr show …` (docs/agent-panel.md): the process part of the command whose grammar and lines are `rundr_show::cli`. It reads the spec, asks the running engine ([`Engine`]: the engine's socket,
//! [`rundr_automations::ipc::Ask::Show`] and [`rundr_automations::ipc::Ask::ShowWait`], and the command [`rundr_automations::engine::Command::ShowClear`]) and, for `--wait`, asks again every
//! [`ASK_EVERY`] until the machine [`rundr_show::waiting`] has an outcome or the timeout passes. The engine decides whether the caller's terminal is one the core knows; this side says which terminal
//! the caller says it is (`HC_TERMINAL_ID`).
//!
//! **A show is done once:** it has one request id, and an answer that is lost is asked again with the same id on a new connection (for [`SHOW_RETRY_FOR`]), so the engine shows it once;
//! when that gives up the exit is 3 ("did not answer"), not 1: the spec may or may not be shown, and 1 means it was refused. A show the engine turned away for coming too soon after the last
//! ([`rundr_show::panels::TOO_FAST`]) waits the gap out and asks once more, since two commands of a script start well inside it. A wait asks again until its timeout whatever one ask lost, and a
//! timeout that follows a lost ask is exit 3, not "not answered yet". The clock and the sleep come in
//! ([`Pace`]), and so does the engine ([`Engine`]): the exit codes are tested without a socket or a second of waiting.

use std::io::Write;
use std::time::{Duration, Instant};

use rundr_automations::cli::Io;
use rundr_automations::engine::{By, Command, Reply};
use rundr_automations::ipc::{self, Ask};
use rundr_automations::store::Store;
use rundr_show::{MIN_SHOW_GAP_MS, TOO_FAST, Wait};
use rundr_show::cli::{self as grammar, ASK_EVERY, CLEARED_LINE, EXIT_NO_ENGINE, EXIT_OK, EXIT_REFUSED, EXIT_USAGE, Source, Verb};
use rundr_show::waiting::{Effect, Event, Outcome, State, step};

/// What a caller is told when no engine runs.
const NOT_RUNNING: &str = "the automation engine is not running: start rundr (or `rundr automation serve --ensure`) first";

/// Why the engine gave no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// No engine runs.
    NoEngine,
    /// The engine said no, in words for the caller.
    Refused(String),
    /// The engine said no because the terminal showed less than [`MIN_SHOW_GAP_MS`] ago: the one refusal that a moment later is not one.
    TooFast(String),
    /// Nothing answered that made sense: what went wrong on the way.
    Broken(String),
}

/// The engine, as this command asks it: three calls, so that a test hands in its own. [`Socket::engine`] is the real one.
pub struct Engine<'a> {
    /// Shows `spec` in `terminal` under the request id: the showing's number.
    pub show: &'a mut dyn FnMut(&str, &str, &str) -> Result<u64, Failed>,
    /// What the terminal's content says to a wait.
    pub wait: &'a mut dyn FnMut(&str) -> Result<Wait, Failed>,
    pub clear: &'a mut dyn FnMut(&str) -> Result<(), Failed>,
}

/// The time and the sleep of a wait, so that a test waits no second.
pub struct Pace<'a> {
    /// How long this command has been running.
    pub ran_for: &'a dyn Fn() -> Duration,
    pub sleep: &'a mut dyn FnMut(Duration),
}

/// How long one answer of the engine is waited for.
const READ: Duration = Duration::from_secs(10);

/// How long a show whose answer was lost waits between two asks with the same request id.
const RETRY_EVERY: Duration = Duration::from_secs(1);

/// How long a show keeps asking again for an answer that is lost (an agent's program gives a command about a minute, and this plus one read of [`READ`] ends inside it).
const SHOW_RETRY_FOR: Duration = Duration::from_secs(30);

/// The engine's socket.
pub struct Socket {
    store: Store,
    /// The time the command started, by the caller's clock; the lease is judged at this plus how long the command has run.
    began: i64,
    since: Instant,
}

impl Socket {
    pub fn new(store: Store, now: i64) -> Socket {
        Socket { store, began: now, since: Instant::now() }
    }

    fn connect(&self) -> Result<ipc::Client, Failed> {
        let now = self.began + self.since.elapsed().as_millis() as i64;
        match ipc::Client::to_running(self.store.root(), now, READ) {
            Ok((client, _)) => Ok(client),
            Err(ipc::Error::NotRunning) => Err(Failed::NoEngine),
            Err(e) => Err(Failed::Broken(e.to_string())),
        }
    }

    fn ask(&self, ask: Ask) -> Result<ipc::Answer, Failed> {
        self.connect()?.ask(ask).map_err(|e| match e {
            ipc::Error::Refused(why) if why.starts_with("not a request:") => Failed::Refused("the rundr engine that is running is older than this rundr and does not know `rundr show`: a person restarts it with `rundr automation engine restart`".to_owned()),
            ipc::Error::Refused(why) if why.starts_with(TOO_FAST) => Failed::TooFast(why),
            ipc::Error::Refused(why) => Failed::Refused(why),
            other => Failed::Broken(other.to_string()),
        })
    }
}

impl Socket {
    fn show(&mut self, terminal: &str, spec: &str, request: &str) -> Result<u64, Failed> {
        let ask = Ask::Show { terminal: Some(terminal.to_owned()), spec: spec.to_owned(), request: Some(request.to_owned()) };
        match self.ask(ask)?.reply {
            Some(Reply::Shown { seq }) => Ok(seq),
            _ => Err(Failed::Broken("the engine did not say which showing this made".to_owned())),
        }
    }

    fn wait(&mut self, terminal: &str) -> Result<Wait, Failed> {
        match self.ask(Ask::ShowWait { terminal: Some(terminal.to_owned()) })?.reply {
            Some(Reply::Waiting { wait }) => Ok(wait),
            _ => Err(Failed::Broken("the engine did not say what this terminal shows".to_owned())),
        }
    }

    fn clear(&mut self, terminal: &str) -> Result<(), Failed> {
        self.ask(Ask::Command { command: Box::new(Command::ShowClear { terminal: terminal.to_owned() }), by: By::Cli, token: None, confirmed: false, request: None }).map(|_| ())
    }
}

fn request_id() -> String {
    format!("show-{}", ipc::new_token().map(|t| t[..24].to_owned()).unwrap_or_default())
}

fn say(io: &mut Io, text: &str) {
    let _ = writeln!(io.stdout, "{text}");
}

/// Lines of plain characters on standard error.
fn complain(io: &mut Io, text: &str) {
    for line in text.lines() {
        let _ = writeln!(io.stderr, "{}", grammar::plain(line));
    }
}

fn refuse(io: &mut Io, text: &str) -> i32 {
    complain(io, text);
    EXIT_REFUSED
}

fn failed(io: &mut Io, why: Failed) -> i32 {
    match why {
        Failed::NoEngine => {
            complain(io, NOT_RUNNING);
            EXIT_NO_ENGINE
        }
        Failed::Refused(why) | Failed::TooFast(why) => refuse(io, &why),
        Failed::Broken(why) => {
            complain(io, &format!("the engine did not answer ({why}): the spec may or may not be shown; showing it again is safe (it replaces what is there)"));
            EXIT_NO_ENGINE
        }
    }
}

/// `rundr show <args>` against the engine of `io`'s home: its output on `io`, its exit code.
pub fn run(args: &[String], io: &mut Io) -> i32 {
    let socket = std::cell::RefCell::new(Socket::new(Store::at_home(&io.home), io.now));
    let began = Instant::now();
    let (mut show, mut wait, mut clear) = (|t: &str, spec: &str, id: &str| socket.borrow_mut().show(t, spec, id), |t: &str| socket.borrow_mut().wait(t), |t: &str| socket.borrow_mut().clear(t));
    run_with(args, io, &mut Engine { show: &mut show, wait: &mut wait, clear: &mut clear }, &mut Pace { ran_for: &|| began.elapsed(), sleep: &mut std::thread::sleep })
}

/// [`run`] with the engine and the clock of the caller's choosing.
pub fn run_with(args: &[String], io: &mut Io, engine: &mut Engine, pace: &mut Pace) -> i32 {
    let verb = match grammar::parse(args) {
        Ok(verb) => verb,
        Err(usage) => {
            complain(io, &format!("{}\n{}", usage.words, grammar::USAGE));
            return EXIT_USAGE;
        }
    };
    match verb {
        Verb::Help => {
            say(io, grammar::HELP.trim_end());
            return EXIT_OK;
        }
        Verb::Catalog => {
            say(io, rundr_show::docs().trim_end());
            return EXIT_OK;
        }
        _ => {}
    }
    let Some(terminal) = io.env.get("HC_TERMINAL_ID").filter(|t| !t.is_empty()).cloned() else { return refuse(io, &grammar::not_a_terminal("HC_TERMINAL_ID is not set here")) };
    match verb {
        Verb::Clear => match (engine.clear)(&terminal) {
            Ok(()) => {
                say(io, CLEARED_LINE);
                EXIT_OK
            }
            Err(why) => failed(io, why),
        },
        Verb::Show { spec } => {
            let seq = match show(io, engine, pace, &terminal, &spec) {
                Ok(seq) => seq,
                Err(code) => return code,
            };
            say(io, &grammar::shown_line(seq));
            EXIT_OK
        }
        Verb::Wait { spec, showing, timeout_s } => {
            let mut state = match (spec, showing) {
                (Some(spec), _) => match show(io, engine, pace, &terminal, &spec) {
                    Ok(seq) => State::for_showing(seq),
                    Err(code) => return code,
                },
                (None, Some(seq)) => State::for_showing(seq),
                (None, None) => State::Locating,
            };
            let timeout = Duration::from_secs(timeout_s);
            loop {
                // A lost ask is not an end: it is asked again, until the time is up.
                let (mut effects, lost) = match (engine.wait)(&terminal) {
                    Ok(wait) => (step(&mut state, Event::Saw(wait)), false),
                    Err(Failed::Broken(_)) => (Vec::new(), true),
                    Err(why) => return failed(io, why),
                };
                if effects.is_empty() && (pace.ran_for)() >= timeout {
                    effects = step(&mut state, if lost { Event::TimedOutUnheard } else { Event::TimedOut });
                }
                if let Some(Effect::Finish(outcome)) = effects.into_iter().next() {
                    return finish(io, &outcome);
                }
                (pace.sleep)(ASK_EVERY);
            }
        }
        Verb::Help | Verb::Catalog => EXIT_OK,
    }
}

/// The answer on standard output, anything else on standard error.
fn finish(io: &mut Io, outcome: &Outcome) -> i32 {
    let (code, line) = grammar::outcome_lines(outcome);
    if code == EXIT_OK {
        say(io, &line);
    } else {
        complain(io, &line);
    }
    code
}

/// Reads the spec and shows it, once: the number of the showing, or the exit code that says why not. An answer that is lost is asked again with the same request id for [`SHOW_RETRY_FOR`], and one turned away as too soon is asked once more after the gap.
fn show(io: &mut Io, engine: &mut Engine, pace: &mut Pace, terminal: &str, source: &Source) -> Result<u64, i32> {
    let text = match source {
        Source::Stdin => grammar::read_spec(&mut io.stdin),
        Source::File(name) => std::fs::File::open(io.cwd.join(name)).map_err(|e| format!("{name}: {e}")).and_then(|mut f| grammar::read_spec(&mut f)),
    };
    let text = text.map_err(|why| refuse(io, &why))?;
    let (id, began) = (request_id(), (pace.ran_for)());
    let mut waited_the_gap = false;
    loop {
        match (engine.show)(terminal, &text, &id) {
            Err(Failed::Broken(_)) if (pace.ran_for)().saturating_sub(began) < SHOW_RETRY_FOR => (pace.sleep)(RETRY_EVERY),
            Err(Failed::TooFast(_)) if !waited_the_gap => {
                waited_the_gap = true;
                (pace.sleep)(Duration::from_millis(MIN_SHOW_GAP_MS));
            }
            other => return other.map_err(|why| failed(io, why)),
        }
    }
}
