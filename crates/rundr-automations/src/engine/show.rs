//! What the engine keeps of the Agent panel (docs/agent-panel.md): the table of what every terminal shows ([`rundr_show::Panels`]), in memory only. The host decides which terminals may show something (it
//! has the core's picture of them) and writes the table for the windows ([`crate::showfile`]); what is here is the check of a spec, the request id that makes a show happen once, and the reads.

use rundr_show::{Kind, Panels, State, Wait, check};

use super::{Engine, Reply};
use crate::model::Ms;
use crate::once::{Class, Verdict};

/// What a show did: the number of the showing, what it holds (for the engine's log, never its text), and whether it was a retry that was answered with the first answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Showing {
    pub seq: u64,
    pub elements: usize,
    pub asks: bool,
    pub replayed: bool,
}

impl Engine {
    /// `terminal` shows the spec `text`, in place of what it showed. The spec is checked first, and everything wrong with it is the refusal, one issue a line. With a request id ([`crate::once`]) the
    /// same id again answers the same number and shows nothing twice.
    pub fn show(&mut self, terminal: &str, text: &str, request: Option<&str>, now: Ms) -> Result<Showing, String> {
        let dir = crate::lease::dir_of(self.store.root());
        let request = request.filter(|r| !r.is_empty());
        if let Some(id) = request {
            let table = self.once.get_or_insert_with(|| crate::once::Table::read(&dir));
            table.prune(now);
            if let Verdict::Replay(Reply::Shown { seq }) = table.check(id, Class::Repeat) {
                return Ok(Showing { seq, elements: 0, asks: false, replayed: true });
            }
        }
        let checked = check(text).map_err(|issues| rundr_show::cli::issue_lines(&issues))?;
        let nodes = checked.nodes();
        let (elements, asks) = (nodes.len(), nodes.iter().any(|n| matches!(n.kind(), Kind::Button | Kind::Pick | Kind::Input)));
        let seq = self.show.show(terminal, checked, now.max(0) as u64)?;
        if let Some(id) = request {
            let table = self.once.get_or_insert_with(|| crate::once::Table::read(&dir));
            table.finish(id, &Reply::Shown { seq }, now);
            // A write that fails leaves a retry to show again: the table is in memory and the retry is a new showing, which is what a person sees as the same panel.
            let _ = table.write(&dir);
        }
        Ok(Showing { seq, elements, asks, replayed: false })
    }

    /// What the terminal's content says to a wait.
    pub fn show_wait(&self, terminal: &str) -> Wait {
        self.show.wait(terminal)
    }

    /// Whether the terminal has content now (what a clear takes away).
    pub fn shows(&self, terminal: &str) -> bool {
        matches!(self.show.state(terminal), Some(State::Shown(_) | State::Answered(..) | State::Ended(..)))
    }

    /// What the windows read: every terminal that shows something.
    pub fn show_snapshot(&self) -> rundr_show::Snapshot {
        self.show.snapshot()
    }

    /// The terminals the core no longer has end their content. The ones that ended now.
    pub fn show_follow(&mut self, live: impl Fn(&str) -> bool) -> Vec<String> {
        if self.show.is_empty() {
            return Vec::new();
        }
        let before: Vec<String> = self.show.terminals().filter(|(_, s)| matches!(s, State::Shown(_) | State::Answered(..))).map(|(t, _)| t.to_owned()).collect();
        if !self.show.keep_live(live) {
            return Vec::new();
        }
        before.into_iter().filter(|t| matches!(self.show.state(t), Some(State::Ended(..)))).collect()
    }

    /// An engine that starts has nothing shown, and no request id of an old show answers a new one: the ones it kept are forgotten. Its showings are numbered from its start time `now`, so none has the
    /// number of one an earlier engine made (a window keeps a person's draft and what was sent by that number).
    pub fn forget_shows(&mut self, now: Ms) {
        self.show = Panels::starting_after(now.max(0) as u64);
        let dir = crate::lease::dir_of(self.store.root());
        let table = self.once.get_or_insert_with(|| crate::once::Table::read(&dir));
        let before = table.entries.len();
        table.entries.retain(|e| !matches!(e.reply, Some(Reply::Shown { .. })));
        if table.entries.len() != before {
            let _ = table.write(&dir);
        }
    }
}
