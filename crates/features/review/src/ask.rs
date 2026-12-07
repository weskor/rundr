//! Asking the agent about lines of the change, the view's side (the rules of what is typed, where and how are `requests::ask`).
//!
//! `a` (or the palette's "Ask the agent about this selection", the button beside the composer's) opens a one-line prompt under the diff
//! for the selection, or the cursor's line where there is none: "Ask the agent about src/a.rs:12-14". Enter sends, Escape cancels, an empty
//! question is allowed. In the Read layout the same prompt opens for the line of an excerpt that has the cursor. What is sent is a reference to the
//! lines (`[rundr] src/a.rs:12-14 (new side, all changes): <question>`), never the code. Where the space has several agents the person picks one
//! from a short list first. While the prompt is open it has the keyboard, as the search has; once it is sent or cancelled the keyboard is the
//! view's again.

use crate::prelude::*;
use rundr_settings::seq::Act;
use rundr_change::layers::Panel;
use rundr_change::Mode;
use rundr_automations::ask::{ASK_INPUT, About, Ask, Choice, PICKER, Payload, Pending, choose};
use rune::{TextEdit, Tx};
pub trait AskActs: ReviewHost {
    /// The dialog of the front view (the agent chooser, the ask prompt, a panel) is closed from outside it: nothing is sent, nothing is chosen.
    fn change_dialog_close(&mut self) {
        self.change_ask_dismiss();
        self.change_panel_close();
    }

    /// The prompt's act, and the keys of the list of agents while it is open (which takes every act: nothing reaches the view behind it).
    /// Whether `act` was taken.
    fn change_ask_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        if self.view(id).is_some_and(|v| matches!(v.ask, Some(Ask::Pick(_)))) {
            return self.change_ask_pick_act(id, act, tx);
        }
        if act != Act::Ask {
            return false;
        }
        self.change_ask_open(id, tx);
        true
    }

    /// `a` and the button: the prompt for the lines the view's mode names, or a toast that says why not.
    fn change_ask_open(&mut self, id: &str, tx: &mut Tx) {
        let Some(v) = self.view(id) else { return };
        let WalkRead { reading: read, line: read_line } = self.walk_read();
        let found = match v.mode {
            Mode::Review if v.writing.panel != Panel::None || v.browse.buffer.is_some() => Err("Close the list or the file to ask about a line of the diff.".to_owned()),
            Mode::Review => v.ask_review(),
            Mode::Walkthrough if read && v.walk_ready() && !v.lesson.walk.closing => v.ask_read(read_line),
            _ => Err("Ask the agent about lines in Review, or on a line of an excerpt in the Read layout.".to_owned()),
        };
        match found {
            Ok(about) => self.change_ask_begin(id, about, tx),
            Err(message) => self.toast("Ask the agent", &message, false),
        }
    }

    /// The button beside the composer: the prompt for the lines it is open on.
    fn change_ask_composer(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(about) = self.view(&id).and_then(Change::ask_composer) {
            self.change_ask_begin(&id, about, tx);
        }
    }

    /// The prompt opens for `about`, empty, with the keyboard.
    fn change_ask_begin(&mut self, id: &str, about: About, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        v.ask = Some(Ask::Prompt(about));
        self.review_mut().ask_edit = TextEdit::new("");
        self.review_mut().ask_edit.focused = true;
        tx.focus(ASK_INPUT, false);
    }

    /// The keyboard goes back: to the composer where one is open under the lines asked about, else to the view.
    fn change_ask_leave(&mut self, id: &str, tx: &mut Tx) {
        self.review_mut().ask_edit = TextEdit::new("");
        if self.view(id).is_some_and(|v| v.writing.compose.is_some()) {
            tx.focus(rundr_change::ids::COMPOSE_INPUT, false);
        } else {
            tx.blur();
        }
    }

    /// Enter in the prompt: the question is sent (see [`Self::ask_the_agent`]); to an agent that is working, when it is idle.
    fn change_ask_send(&mut self, tx: &mut Tx) {
        self.change_ask_send_as(false, tx);
    }

    /// "Send now" in the prompt: typed now, whatever the agent is doing.
    fn change_ask_send_now(&mut self, tx: &mut Tx) {
        self.change_ask_send_as(true, tx);
    }

    fn change_ask_send_as(&mut self, now: bool, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(about) = self.view_mut(&id).and_then(|v| match v.ask.take() {
            Some(Ask::Prompt(about)) => Some(about),
            other => {
                v.ask = other;
                None
            }
        }) else {
            return;
        };
        let question = self.review_mut().ask_edit.text.clone();
        self.change_ask_leave(&id, tx);
        let text = about.message(&question);
        let asked = !rundr_automations::text::clean(&question, rundr_automations::text::MESSAGE_MAX).is_empty();
        let mut payload = self.view(&id).map(|v| Payload::asked(v.ask_seed(&about))).unwrap_or_default();
        payload.now = now;
        self.ask_route(&id, text, asked, payload, tx);
    }

    /// Escape in the prompt, or in the list of agents: nothing is sent.
    fn change_ask_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let ask = self.view_mut(&id).and_then(|v| v.ask.take());
        if let Some(ask) = ask {
            self.ask_dropped(&id, ask);
            self.change_ask_leave(&id, tx);
        }
    }

    /// The list of agents was closed by its own button or a press outside it: nothing is sent.
    fn change_ask_dismiss(&mut self) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(ask) = self.view_mut(&id).and_then(|v| v.ask.take()) {
            self.ask_dropped(&id, ask);
        }
    }

    /// `ask` was closed without a send: the notes a list of agents waited with are not on their way any more.
    fn ask_dropped(&mut self, id: &str, ask: Ask) {
        if let Ask::Pick(pending) = ask {
            self.tell_release(id, &pending.payload.told);
        }
    }

    /// The one path of a question that is ready (`text`; `question`: it was not empty), the Review's prompt and the Read layout's step questions
    /// alike: typed into the space's agent where there is one, the person's choice where there are several, else copied.
    fn ask_the_agent(&mut self, id: &str, text: String, question: bool, tx: &mut Tx) {
        self.ask_route(id, text, question, Payload::default(), tx);
    }

    /// [`Self::ask_the_agent`] for a text made of notes (`told`, see `tellnotes`): the same seam and rules, and the notes are stamped once the text was typed (not
    /// when it was copied instead).
    fn ask_route(&mut self, id: &str, text: String, question: bool, payload: Payload, tx: &mut Tx) {
        let copied = (!payload.told.is_empty()).then(|| crate::tellnotes::copied(payload.told.len()));
        match choose(self.ask_agents(id)) {
            Choice::One(agent) => match copied {
                Some(copied) => self.ask_deliver_as(id, &agent, text, payload, &copied, tx),
                None => self.ask_deliver(id, &agent, text, payload, tx),
            },
            Choice::Many(agents) => {
                if let Some(v) = self.view_mut(id) {
                    v.ask = Some(Ask::Pick(Pending { text, question, agents, active: 0, payload, always: false }));
                    tx.focus(PICKER, false);
                }
            }
            unreachable => match copied {
                Some(copied) => {
                    self.ask_unreachable_as(&unreachable, text, &copied, tx);
                    self.tell_release(id, &payload.told);
                }
                None => self.ask_unreachable(&unreachable, text, tx),
            },
        }
    }

    /// The picker's "Always use this agent for this workspace" box.
    fn change_ask_always(&mut self) {
        if let Some(Ask::Pick(pending)) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)).and_then(|v| v.ask.as_mut()) {
            pending.toggle_always();
        }
    }

    /// `j`, `k` and `Enter` in the list of agents; every other key is the list's too.
    fn change_ask_pick_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::Down | Act::Up => {
                if let Some(Ask::Pick(pending)) = self.view_mut(id).and_then(|v| v.ask.as_mut()) {
                    pending.moved(act == Act::Down);
                    tx.scroll_into_view(rundr_automations::ask::agent_key(pending.active));
                }
            }
            Act::Activate => {
                let active = self.view(id).and_then(|v| if let Some(Ask::Pick(p)) = &v.ask { Some(p.active) } else { None });
                if let Some(active) = active {
                    self.change_ask_choose(active, tx);
                }
            }
            _ => {}
        }
        true
    }

    /// A press on agent `n` of the list, or `Enter` on it: the text goes there.
    fn change_ask_choose(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(Ask::Pick(pending)) = self.view_mut(&id).and_then(|v| v.ask.take()) else { return };
        tx.blur();
        if let Some(agent) = pending.agents.get(n) {
            if pending.always {
                self.set_main_agent(&id, agent);
            }
            if pending.payload.told.is_empty() {
                self.ask_deliver(&id, agent, pending.text.clone(), pending.payload.clone(), tx);
            } else {
                self.ask_deliver_as(&id, agent, pending.text.clone(), pending.payload.clone(), &crate::tellnotes::copied(pending.payload.told.len()), tx);
            }
        }
    }
}
impl<H: ReviewHost> AskActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait AskExt {
    /// What the Read layout's key asks about: the line of the excerpt that has the cursor.
    fn ask_read(&self, cursor: Option<(usize, u32)>) -> Result<About, String>;
}

impl<V: ReviewViews> AskExt for Change<V> {
    /// What the Read layout's key asks about: the line of the excerpt that has the cursor.
    fn ask_read(&self, cursor: Option<(usize, u32)>) -> Result<About, String> {
        let Some((i, k)) = cursor else {
            return Err("Move to a line of an excerpt (the arrows) to ask about it.".to_owned());
        };
        let Some(e) = self.steps().get(self.lesson.walk.step).and_then(|s| s.excerpt_at(i)) else { return Err("Move to a line of an excerpt (the arrows) to ask about it.".to_owned()) };
        let Some((f, h)) = self.excerpt_place(&e) else {
            return Err("This excerpt is not in this diff, so a question cannot be asked about it.".to_owned());
        };
        let line = e.line_start + k;
        self.ask_about(f, h, line, line).ok_or_else(|| "That line is not in this diff.".to_owned())
    }
}
