//! The Agent panel in the engine's host (docs/agent-panel.md): `rundr show` reaches the engine as [`Ask::Show`] and [`Ask::ShowWait`], and a window's answer or the panel's close as a command. The table of what
//! every terminal shows is the engine's ([`rundr_automations::engine::Engine::show`]); what is here is what only the host knows, the core's picture of the terminals, and what it does with a change:
//! the log line, and the file the windows read ([`rundr_automations::showfile`]), written whole whenever the table changed.
//!
//! **Who may show, or wait:** only a terminal the core has now (a wait may also name one the table holds as ended). A caller outside one (no `HC_TERMINAL_ID`, or an id the core does not list) is refused in words that say so, and nothing is written. A terminal
//! the core stops listing ends its content ([`Host::show_follow`]), which stays to be read.
//!
//! The log says what happened and where, never what: a show (the terminal, how many elements, whether it asks), an answer (the terminal and the control's key, never what was typed), a clear, an end.

use rundr_automations::engine::{Command, Reply};
use rundr_automations::ipc::Answer;
use rundr_automations::model::Ms;
use rundr_automations::showfile::{self, ShowFile};
use rundr_show::Wait;
use rundr_show::cli::not_a_terminal;

use crate::run::Host;

impl Host {
    /// The caller's terminal, when the core has it.
    fn show_terminal(&self, terminal: Option<&str>) -> Result<String, String> {
        let Some(t) = terminal.filter(|t| !t.is_empty()) else { return Err(not_a_terminal("HC_TERMINAL_ID is not set here")) };
        if self.records.live.contains_key(t) {
            return Ok(t.to_owned());
        }
        let why = if self.core.is_some() { format!("herdr-core has no terminal {t:?}") } else { format!("the engine is not connected to herdr-core, so it cannot tell whether {t:?} is one of its terminals") };
        Err(not_a_terminal(&why))
    }

    /// `rundr show <spec>`: shown, and the number of the showing. A retry with the request id of one that was shown answers the same number and shows nothing again.
    pub(crate) fn show_ask(&mut self, terminal: Option<&str>, spec: &str, request: Option<&str>, now: Ms) -> Answer {
        if !self.phase.takes_runs() {
            return Answer::failed(0, "the automation engine is stopping");
        }
        let terminal = match self.show_terminal(terminal) {
            Ok(t) => t,
            Err(why) => return Answer::failed(0, why),
        };
        match self.engine.show(&terminal, spec, request, now) {
            Ok(showing) => {
                if !showing.replayed {
                    self.said("show", &format!("{terminal}: shown, {} elements, {}", showing.elements, if showing.asks { "asks" } else { "does not ask" }));
                    self.show_write();
                }
                let mut a = Answer::done(0);
                a.reply = Some(Reply::Shown { seq: showing.seq });
                a
            }
            Err(why) => Answer::failed(0, why),
        }
    }

    /// What `rundr show --wait` asks: what the terminal's content says now. The caller must be in a terminal the core has, as for a show, unless the table still holds the terminal as ended (its answer
    /// is still to be read): the check is for a caller that names a terminal that never was.
    pub(crate) fn show_wait(&self, terminal: Option<&str>) -> Answer {
        let wait = match terminal.filter(|t| !t.is_empty()).map(|t| self.engine.show_wait(t)) {
            Some(Wait::Nothing) | None => match self.show_terminal(terminal) {
                Ok(t) => self.engine.show_wait(&t),
                Err(why) => return Answer::failed(0, why),
            },
            Some(held) => held,
        };
        let mut a = Answer::done(0);
        a.reply = Some(Reply::Waiting { wait });
        a
    }

    /// The log line of a command that changes what a terminal shows, made before the command is done (a clear of nothing says nothing).
    pub(crate) fn show_note(&self, command: &Command) -> Option<String> {
        match command {
            Command::ShowAnswer { terminal, answer, .. } => Some(format!("{terminal}: answered, control {}", crate::log::plain(&answer.element, 80))),
            Command::ShowClear { terminal } if self.engine.shows(terminal) => Some(format!("{terminal}: cleared")),
            _ => None,
        }
    }

    /// The command was done: say so and write the file.
    pub(crate) fn show_noted(&mut self, note: Option<String>) {
        if let Some(note) = note {
            self.said("show", &note);
            self.show_write();
        }
    }

    /// The core's terminals changed: what a terminal that is no longer there showed ends, and stays to be read.
    pub(crate) fn show_follow(&mut self) {
        let live = &self.records.live;
        let ended = self.engine.show_follow(|t| live.contains_key(t));
        for terminal in &ended {
            self.said("show", &format!("{terminal}: ended"));
        }
        if !ended.is_empty() {
            self.show_write();
        }
    }

    /// The table, for the windows: written whole, with the engine that wrote it.
    pub(crate) fn show_write(&mut self) {
        let record = self.lease.record();
        let file = ShowFile { pid: record.pid, started: record.started, snapshot: self.engine.show_snapshot() };
        if let Err(e) = showfile::write(&self.dir, &file) {
            self.said("error", &format!("cannot write {}: {e}", showfile::FILE));
        }
    }
}
