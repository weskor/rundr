//! A person's own send: the window's half of [`rundr_automations::explicit`].
//!
//! Ask the agent about a selection or a step, send notes to the agent, Rewind's "Send": each is **one call to herdr-core's `terminal.send`** with no `if` and never `force` ([`super::super::automations::core_send`]).
//! The core pastes the text, presses Enter, waits for what the person is typing and refuses a program that is asking something. rundr adds two things the core cannot know, both in
//! [`rundr_automations::explicit`]: a terminal the core has no status for (never reported, not a known agent) is confirmed first ("Send anyway"), and a refusal because the program is asking something
//! is shown in a dialog ([`crate::views::send_refused`]) that offers Copy instead and Cancel, never "send anyway". No setting turns this off.
//!
//! One machine per send (a ticket). A dialog is asked for one at a time: the next waits behind it.

use rundr_feature_review::traits::*;
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};

use rundr_automations::ask::{Agent, Told};
use rundr_automations::explicit::{self, Answer, Effect, Event, Send as Wanted, State};
use rundr_automations::gate::{Cause, Options, Why};
use rune::Tx;

use crate::state::{Overlay, Rundr};

/// A send on its way: where it goes, what it says, and what is done once it is sent.
#[derive(Clone, Debug)]
pub struct Send {
    pub space: String,
    pub agent: Agent,
    pub text: String,
    /// What the toast says was copied where the text goes to the clipboard instead ("question copied", "notes copied").
    pub copied: String,
    /// The notes this text is made of, stamped once it is sent (`change::tellnotes`); none for a question.
    pub told: Vec<Told>,
}

/// What a dialog asks the person.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub ticket: u64,
    pub why: Why,
    pub options: Options,
}

/// The window's sends: each ticket's machine and what it is, and the dialogs that ask, the first of them open.
pub struct Sends {
    sends: HashMap<u64, (Send, State)>,
    next: u64,
    /// The question the open dialog asks.
    pub asked: Option<Asked>,
    /// Questions that wait for the open one to be answered.
    waiting: VecDeque<Asked>,
    /// What a worker's call to the core answered, by ticket: taken at the next poll ([`Rundr::poll_sends`]).
    results: Sender<(u64, Event)>,
    done: Receiver<(u64, Event)>,
}

impl Default for Sends {
    fn default() -> Sends {
        let (results, done) = channel();
        Sends { sends: HashMap::new(), next: 0, asked: None, waiting: VecDeque::new(), results, done }
    }
}

impl Sends {
    /// The send the open dialog is about.
    pub fn asked_send(&self) -> Option<&Send> {
        self.asked.as_ref().and_then(|a| self.sends.get(&a.ticket)).map(|(send, _)| send)
    }
}

impl Rundr {
    /// Whether `address` is a terminal that runs a known agent program that has never reported a status: the window does not list it as an agent, but it is one.
    pub(crate) fn is_silent_agent(&self, address: &str) -> bool {
        self.live.get(address).is_some_and(crate::automations::silent_record)
    }

    /// What the core's record says of the terminal a person's send goes to, for [`explicit::Event::Start`]: `Err` where it is not a known agent, never reported a status, or cannot be reached.
    /// Working, or asking something, is not a reason here: the core decides what it refuses.
    fn send_record(&self, a: &Agent) -> Result<(), Why> {
        let is_agent = self.live.get(&a.address).is_some_and(|r| r["program"]["agent"] == true);
        if !is_agent && !self.is_silent_agent(&a.address) {
            // What it is now, not what it was when the send was asked for: the program may have ended since (a shell is in its place).
            let now = self.live.get(&a.address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty());
            let words = now.map_or_else(|| "this terminal is not running a known agent".to_owned(), |n| format!("this terminal runs {n}, which is not a known agent"));
            return Err(Why::new(Cause::NotAgent, words));
        }
        if let Some(why) = self.auto_unreachable(a) {
            return Err(why);
        }
        match self.auto_report_ready(a) {
            Err(why) if why.cause == Cause::Unknown => Err(why),
            _ => Ok(()),
        }
    }

    /// Sends `text` to `agent`'s terminal for `space`: the core's own record is read first, and the text is sent (no Enter of rundr's: the core's), or the person is asked
    /// ([`Rundr::send_answer`]). `copied`: what the toast says was copied where the text goes to the clipboard instead. `told`: notes to stamp once it was sent.
    pub fn send_to_agent(&mut self, space: &str, agent: &Agent, text: String, copied: &str, told: Vec<Told>, tx: &mut Tx) {
        self.sends.next += 1;
        let ticket = self.sends.next;
        let record = self.send_record(agent);
        let wanted = Wanted { ticket, terminal: agent.address.clone(), name: agent.name.clone(), text: text.clone() };
        self.sends.sends.insert(ticket, (Send { space: space.to_owned(), agent: agent.clone(), text, copied: copied.to_owned(), told }, State::Idle));
        self.sends_feed(ticket, Event::Start { send: wanted, record }, tx);
    }

    /// The window's turn for sends: what the core answered is given to its machine, and a dialog that was closed another way (the overlay popped by anything else) is a give-up. True when
    /// something changed.
    pub fn poll_sends(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(asked) = self.sends.asked.clone()
            && !self.overlays.iter().any(|o| matches!(o, Overlay::SendRefused))
        {
            self.sends.asked = None;
            if let Some(next) = self.sends.waiting.pop_front() {
                self.sends.asked = Some(next);
                self.open_overlay(Overlay::SendRefused);
            }
            self.sends_feed(asked.ticket, Event::Dismiss, tx);
            changed = true;
        }
        let answers: Vec<(u64, Event)> = self.sends.done.try_iter().collect();
        for (ticket, event) in answers {
            self.sends_feed(ticket, event, tx);
            changed = true;
        }
        changed
    }

    /// The person's answer to the dialog: copy the text, send it anyway, or cancel. What the dialog does not offer for this cause ([`gate::options`]) is not taken: the question stays.
    pub fn send_answer(&mut self, answer: Answer, tx: &mut Tx) {
        let Some(asked) = self.sends.asked.clone() else { return };
        let offered = match answer {
            Answer::Copy => asked.options.copy,
            Answer::Anyway => asked.options.anyway,
            Answer::Cancel => true,
        };
        if !offered {
            return;
        }
        self.sends_close_dialog();
        self.sends_feed(asked.ticket, Event::Answer(answer), tx);
    }

    /// The dialog was closed (Escape, its cross, a press outside it): the send is given up.
    pub fn send_dismiss(&mut self) {
        if let Some(asked) = self.sends.asked.clone() {
            self.sends_close_dialog();
            self.sends_feed(asked.ticket, Event::Dismiss, &mut Tx::default());
        }
    }

    /// Closes the open dialog and opens the next question, if one waits.
    fn sends_close_dialog(&mut self) {
        self.sends.asked = None;
        self.finish_overlay(crate::overlay::machine::Kind::SendRefused);
        if let Some(next) = self.sends.waiting.pop_front() {
            self.sends.asked = Some(next);
            self.open_overlay(Overlay::SendRefused);
        }
    }

    /// Gives send `ticket`'s machine `first` and carries out what it asks, and what the answers to that ask in turn.
    fn sends_feed(&mut self, ticket: u64, first: Event, tx: &mut Tx) {
        let mut queue: VecDeque<Event> = VecDeque::from([first]);
        while let Some(event) = queue.pop_front() {
            let Some((_, state)) = self.sends.sends.get_mut(&ticket) else { return };
            let effects = explicit::step(state, event);
            for effect in effects {
                self.sends_do(effect, &mut queue, tx);
            }
        }
    }

    fn sends_do(&mut self, effect: Effect, queue: &mut VecDeque<Event>, tx: &mut Tx) {
        match effect {
            Effect::Send { ticket, terminal, text } => {
                let Some(name) = self.sends.sends.get(&ticket).map(|(s, _)| s.agent.name.clone()) else { return };
                let Some(core) = self.core.clone() else {
                    let result = self.scene_send(&terminal, &text, None);
                    queue.push_back(Event::Sent { result });
                    return;
                };
                let results = self.sends.results.clone();
                self.host.spawn("rundr-send", move |host: crate::state::Host| {
                    let result = crate::automations::core_send(&core, &terminal, &text, None, "rundr", &name);
                    let _ = results.send((ticket, Event::Sent { result }));
                    // The window's own turn reads the answer: it is asked for at once.
                    host.post(|_: &mut Rundr, _: &mut Tx| {});
                });
            }
            Effect::Ask { ticket, why, options } => {
                let asked = Asked { ticket, why, options };
                if self.sends.asked.is_some() {
                    self.sends.waiting.push_back(asked);
                } else {
                    self.sends.asked = Some(asked);
                    self.open_overlay(Overlay::SendRefused);
                }
            }
            Effect::Done { ticket, .. } => {
                if let Some((send, _)) = self.sends.sends.remove(&ticket) {
                    self.toast_show(format!("Sent to {}", send.agent.name), &send.agent.address);
                    self.tell_mark(&send.space, &send.told, &send.agent.name, tx.clock());
                }
            }
            Effect::Copy { ticket, text } => {
                if let Some((send, _)) = self.sends.sends.remove(&ticket) {
                    self.ask_copy(text, format!("Not sent to {} \u{b7} {}", send.agent.name, send.copied), tx);
                }
            }
            Effect::Cancelled { ticket } => {
                self.sends.sends.remove(&ticket);
            }
            Effect::Failed { ticket, why, text } => {
                if let Some((send, _)) = self.sends.sends.remove(&ticket) {
                    self.ask_copy(text, format!("Could not send to {} ({}) \u{b7} {}", send.agent.name, why.words, send.copied), tx);
                }
            }
        }
    }
}
