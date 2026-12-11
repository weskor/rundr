//! `rundr show …` (docs/agent-panel.md): the process part of the command whose grammar and lines are `rundr_show::cli`. It reads the spec, asks the running engine ([`Engine`]: the engine's socket,
//! [`rundr_automations::ipc::Ask::Show`] and [`rundr_automations::ipc::Ask::ShowWait`], and the command [`rundr_automations::engine::Command::ShowClear`]) and, for `--wait`, asks again every
//! [`ASK_EVERY`] until the machine [`rundr_show::waiting`] has an outcome or the timeout passes. The engine decides whether the caller's terminal is one the core knows; this side says which terminal
//! the caller says it is (`HC_TERMINAL_ID`, as `rundr board` reads it).
//!
//! **A show is done once:** it has one request id, and an answer that is lost is asked again with the same id on a new connection, so the engine shows it once. The clock and the sleep come in
//! ([`Pace`]), and so does the engine ([`Engine`]): the exit codes are tested without a socket or a second of waiting.

use std::io::Write;
use std::time::{Duration, Instant};

use rundr_automations::cli::Io;
use rundr_automations::engine::{By, Command, Reply};
use rundr_automations::ipc::{self, Ask};
use rundr_automations::store::Store;
use rundr_show::Wait;
use rundr_show::cli::{self as grammar, ASK_EVERY, CLEARED_LINE, EXIT_NO_ENGINE, EXIT_OK, EXIT_REFUSED, EXIT_USAGE, Source, Verb};
use rundr_show::waiting::{Effect, Event, Outcome, State, step};

use crate::board_cli::NOT_RUNNING;

/// Why the engine gave no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// No engine runs.
    NoEngine,
    /// The engine said no, in words for the caller.
    Refused(String),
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

/// How many times a show whose answer was lost is asked, with the same request id.
const TRIES: usize = 4;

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
            ipc::Error::Refused(why) => Failed::Refused(why),
            other => Failed::Broken(other.to_string()),
        })
    }
}

impl Socket {
    fn show(&mut self, terminal: &str, spec: &str, request: &str) -> Result<u64, Failed> {
        let ask = Ask::Show { terminal: Some(terminal.to_owned()), spec: spec.to_owned(), request: Some(request.to_owned()) };
        let mut last = String::new();
        for attempt in 0..TRIES {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            match self.ask(ask.clone()) {
                Ok(answer) => {
                    return match answer.reply {
                        Some(Reply::Shown { seq }) => Ok(seq),
                        _ => Err(Failed::Broken("the engine did not say which showing this made".to_owned())),
                    };
                }
                Err(Failed::Broken(why)) => last = why,
                Err(other) => return Err(other),
            }
        }
        Err(Failed::Broken(format!("{last}; it may have been shown: `rundr show --wait` says what this terminal shows")))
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
        Failed::Refused(why) => refuse(io, &why),
        Failed::Broken(why) => refuse(io, &format!("the engine did not answer: {why}")),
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
            let seq = match show(io, engine, &terminal, &spec) {
                Ok(seq) => seq,
                Err(code) => return code,
            };
            say(io, &grammar::shown_line(seq));
            EXIT_OK
        }
        Verb::Wait { spec, timeout_s } => {
            let mut state = match spec {
                Some(spec) => match show(io, engine, &terminal, &spec) {
                    Ok(seq) => State::for_showing(seq),
                    Err(code) => return code,
                },
                None => State::Locating,
            };
            let timeout = Duration::from_secs(timeout_s);
            loop {
                let wait = match (engine.wait)(&terminal) {
                    Ok(wait) => wait,
                    Err(why) => return failed(io, why),
                };
                let mut effects = step(&mut state, Event::Saw(wait));
                if effects.is_empty() && (pace.ran_for)() >= timeout {
                    effects = step(&mut state, Event::TimedOut);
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

/// Reads the spec and shows it, once: the number of the showing, or the exit code that says why not.
fn show(io: &mut Io, engine: &mut Engine, terminal: &str, source: &Source) -> Result<u64, i32> {
    let text = match source {
        Source::Stdin => grammar::read_spec(&mut io.stdin),
        Source::File(name) => std::fs::File::open(io.cwd.join(name)).map_err(|e| format!("{name}: {e}")).and_then(|mut f| grammar::read_spec(&mut f)),
    };
    let text = text.map_err(|why| refuse(io, &why))?;
    (engine.show)(terminal, &text, &request_id()).map_err(|why| failed(io, why))
}
