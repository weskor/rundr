//! Asking the agent about lines of the change, the view's side (the rules of what is typed, where and how are `requests::ask`).
//!
//! `a` (or the palette's "Ask the agent about this selection", the button beside the composer's) opens a one-line prompt under the diff
//! for the selection, or the cursor's line where there is none: "Ask the agent about src/a.rs:12-14". Enter sends, Escape cancels, an empty
//! question is allowed. In the Read layout the same prompt opens for the line of an excerpt that has the cursor. What is sent is a reference to the
//! lines (`[rundr] src/a.rs:12-14 (new side, all changes): <question>`), never the code. Where the space has several agents the person picks one
//! from a short list first. While the prompt is open it has the keyboard, as the search has; once it is sent or cancelled the keyboard is the
//! view's again.

use super::commits::Source;
use super::keys::Act;
use super::read::Stop;
use super::rows::Row;
use super::{ChangeView, Mode, Panel};
use crate::requests::ask::{About, Choice, Pending, Side, choose};
use crate::requests::tell;
use crate::state::Rundr;
use rune::{TextEdit, Tx};
use rune_kit::diff::LineKind;

/// The prompt's input.
pub const ASK_INPUT: &str = "change-ask-input";
/// The list of agents the keys move in.
pub const PICKER: &str = "ask-agents";

/// What of asking is on screen: the prompt for lines, or the choice of agent for a text that is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Prompt(About),
    Pick(Pending),
}

impl ChangeView {
    /// Whether the prompt has the keyboard.
    pub fn ask_typing(&self) -> bool {
        matches!(self.ask, Some(Ask::Prompt(_)))
    }

    /// What the view shows, as a reference says it.
    pub(super) fn source_words(&self) -> String {
        match &self.source {
            Source::All => "all changes".to_owned(),
            Source::Commit(c) => format!("commit {}", super::commits::short(&c.sha)),
            Source::Worktree => "uncommitted".to_owned(),
            Source::Since(kind) => super::since::words(*kind).to_owned(),
        }
    }

    /// Lines `from` to `to` (indices into the hunk's lines, either way round) of hunk `h` of file `f`, as a question names them: the old side for a
    /// range that starts on a removed line, else the new; the numbers are the ones the lines have on that side.
    pub fn ask_about(&self, f: u32, h: u32, from: u32, to: u32) -> Option<About> {
        let file = self.diff.files().get(f as usize)?;
        let lines = &file.hunks.get(h as usize)?.lines;
        let (first, last) = (from.min(to) as usize, from.max(to) as usize);
        let side = if lines.get(first)?.kind == LineKind::Removed { Side::Old } else { Side::New };
        let numbers: Vec<u32> = lines.iter().skip(first).take(last - first + 1).filter_map(|l| if side == Side::Old { l.old } else { l.new }).collect();
        Some(About { path: file.path().to_owned(), start: *numbers.first()?, end: *numbers.last()?, side, source: self.source_words() })
    }

    /// What Review's key asks about: the selection, else the cursor's line. Says why when the cursor is on neither.
    pub fn ask_review(&self) -> Result<About, String> {
        let about = match (self.selection, self.row(self.cursor)) {
            (Some(sel), _) => {
                let (from, to) = sel.range();
                self.ask_about(sel.f, sel.h, from, to)
            }
            (None, Some(Row::Line { f, h, i })) => self.ask_about(f, h, i, i),
            _ => return Err("Put the cursor on a line of a hunk, or select some lines, to ask about them.".to_owned()),
        };
        about.ok_or_else(|| "Those lines are not in this diff.".to_owned())
    }

    /// What the composer is open on, for the button beside it: its lines (none for a note on a hunk).
    pub fn ask_composer(&self) -> Option<About> {
        match self.compose?.target {
            super::note::Target::Lines { f, h, start, end } => self.ask_about(f, h, start, end),
            super::note::Target::Hunk { .. } => None,
        }
    }

    /// What the Read layout's key asks about: the line of the excerpt that has the cursor.
    pub fn ask_read(&self) -> Result<About, String> {
        let Some(Stop::Line(i, k)) = self.read_cursor() else {
            return Err("Move to a line of an excerpt (the arrows) to ask about it.".to_owned());
        };
        let Some(e) = self.steps().get(self.walk.step).and_then(|s| s.excerpt_at(i)) else { return Err("Move to a line of an excerpt (the arrows) to ask about it.".to_owned()) };
        let Some((f, h)) = self.excerpt_place(&e) else {
            return Err("This excerpt is not in this diff, so a question cannot be asked about it.".to_owned());
        };
        let line = e.line_start + k;
        self.ask_about(f, h, line, line).ok_or_else(|| "That line is not in this diff.".to_owned())
    }
}

impl Rundr {
    /// The prompt's act, and the keys of the list of agents while it is open (which takes every act: nothing reaches the view behind it).
    /// Whether `act` was taken.
    pub(super) fn change_ask_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        if self.changes.get(id).is_some_and(|v| matches!(v.ask, Some(Ask::Pick(_)))) {
            return self.change_ask_pick_act(id, act, tx);
        }
        if act != Act::Ask {
            return false;
        }
        self.change_ask_open(id, tx);
        true
    }

    /// `a` and the button: the prompt for the lines the view's mode names, or a toast that says why not.
    pub fn change_ask_open(&mut self, id: &str, tx: &mut Tx) {
        let Some(v) = self.changes.get(id) else { return };
        let read = self.walk_is_read();
        let found = match v.mode {
            Mode::Review if v.panel != Panel::None || v.buffer.is_some() => Err("Close the list or the file to ask about a line of the diff.".to_owned()),
            Mode::Review => v.ask_review(),
            Mode::Walkthrough if read && v.walk_ready() && !v.walk.closing => v.ask_read(),
            _ => Err("Ask the agent about lines in Review, or on a line of an excerpt in the Read layout.".to_owned()),
        };
        match found {
            Ok(about) => self.change_ask_begin(id, about, tx),
            Err(message) => self.toast("Ask the agent", message, false, None),
        }
    }

    /// The button beside the composer: the prompt for the lines it is open on.
    pub fn change_ask_composer(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(about) = self.changes.get(&id).and_then(ChangeView::ask_composer) {
            self.change_ask_begin(&id, about, tx);
        }
    }

    /// The prompt opens for `about`, empty, with the keyboard.
    fn change_ask_begin(&mut self, id: &str, about: About, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        v.ask = Some(Ask::Prompt(about));
        self.change_ask_edit = TextEdit::new("");
        self.change_ask_edit.focused = true;
        tx.focus(ASK_INPUT, false);
    }

    /// The keyboard goes back: to the composer where one is open under the lines asked about, else to the view.
    fn change_ask_leave(&mut self, id: &str, tx: &mut Tx) {
        self.change_ask_edit = TextEdit::new("");
        if self.changes.get(id).is_some_and(|v| v.compose.is_some()) {
            tx.focus(super::view::COMPOSE_INPUT, false);
        } else {
            tx.blur();
        }
    }

    /// Enter in the prompt: the question is sent (see [`Rundr::ask_the_agent`]).
    pub fn change_ask_send(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(about) = self.changes.get_mut(&id).and_then(|v| match v.ask.take() {
            Some(Ask::Prompt(about)) => Some(about),
            other => {
                v.ask = other;
                None
            }
        }) else {
            return;
        };
        let question = self.change_ask_edit.text.clone();
        self.change_ask_leave(&id, tx);
        let text = about.message(&question);
        self.ask_the_agent(&id, text, !tell::clean(&question, tell::MESSAGE_MAX).is_empty(), tx);
    }

    /// Escape in the prompt, or in the list of agents: nothing is sent.
    pub fn change_ask_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.changes.get_mut(&id).is_some_and(|v| v.ask.take().is_some()) {
            self.change_ask_leave(&id, tx);
        }
    }

    /// The list of agents was closed by its own button or a press outside it: nothing is sent.
    pub fn change_ask_dismiss(&mut self) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.ask = None;
        }
    }

    /// The one path of a question that is ready (`text`; `question`: it was not empty), the Review's prompt and the Read layout's step questions
    /// alike: typed into the space's agent where there is one, the person's choice where there are several, else copied.
    pub fn ask_the_agent(&mut self, id: &str, text: String, question: bool, tx: &mut Tx) {
        self.ask_route(id, text, question, Vec::new(), tx);
    }

    /// [`Rundr::ask_the_agent`] for a text made of notes (`told`, see `tellnotes`): the same seam and rules, and the notes are stamped once the text was typed (not
    /// when it was copied instead).
    pub fn ask_route(&mut self, id: &str, text: String, question: bool, told: Vec<super::tellnotes::Told>, tx: &mut Tx) {
        let copied = if told.is_empty() { None } else { Some(super::tellnotes::COPIED) };
        match choose(self.ask_agents(id)) {
            Choice::One(agent) => match copied {
                Some(copied) => {
                    if self.ask_deliver_as(id, &agent, text, question, copied, tx) {
                        self.tell_mark(id, &told, &agent.name, tx.clock());
                    }
                }
                None => self.ask_deliver(id, &agent, text, question, tx),
            },
            Choice::Many(agents) => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.ask = Some(Ask::Pick(Pending { text, question, agents, active: 0, told }));
                    tx.focus(PICKER, false);
                }
            }
            unreachable => match copied {
                Some(copied) => self.ask_unreachable_as(&unreachable, text, copied, tx),
                None => self.ask_unreachable(&unreachable, text, tx),
            },
        }
    }

    /// `j`, `k` and `Enter` in the list of agents; every other key is the list's too.
    fn change_ask_pick_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::Down | Act::Up => {
                if let Some(Ask::Pick(pending)) = self.changes.get_mut(id).and_then(|v| v.ask.as_mut()) {
                    pending.moved(act == Act::Down);
                    tx.scroll_into_view(super::askview::agent_key(pending.active));
                }
            }
            Act::Activate => {
                let active = self.changes.get(id).and_then(|v| if let Some(Ask::Pick(p)) = &v.ask { Some(p.active) } else { None });
                if let Some(active) = active {
                    self.change_ask_choose(active, tx);
                }
            }
            _ => {}
        }
        true
    }

    /// A press on agent `n` of the list, or `Enter` on it: the text goes there.
    pub fn change_ask_choose(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(Ask::Pick(pending)) = self.changes.get_mut(&id).and_then(|v| v.ask.take()) else { return };
        tx.blur();
        if let Some(agent) = pending.agents.get(n) {
            if pending.told.is_empty() {
                self.ask_deliver(&id, agent, pending.text.clone(), pending.question, tx);
            } else if self.ask_deliver_as(&id, agent, pending.text.clone(), pending.question, super::tellnotes::COPIED, tx) {
                self.tell_mark(&id, &pending.told, &agent.name, tx.clock());
            }
        }
    }
}
