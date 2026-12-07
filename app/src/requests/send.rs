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

use rundr_automations::ask::{Agent, Payload};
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
    /// What the text is made of: the notes stamped once it is sent (`change::tellnotes`), and what it is about, for the record of the send.
    pub payload: Payload,
    /// The tree just before the text went in (a snapshot's id), for the record of the send; none where it was not taken.
    pub snapshot: Option<String>,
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
    results: Sender<(u64, Event, Option<String>)>,
    done: Receiver<(u64, Event, Option<String>)>,
    /// What the window knows of its sends' records: where they are kept and what the core's turns made of them ([`rundr_automations::ledger`]).
    pub ledger: rundr_automations::ledger::Ledger,
    /// The terminals a send just reached while they were in view: the window's clock when each one's brief "Sent" mark in its pane header ends ([`Rundr::sent_mark`]).
    marks: HashMap<String, f64>,
}

/// How long the pane's "Sent" mark stays, in seconds.
const MARK_SECS: f64 = 4.0;

impl Default for Sends {
    fn default() -> Sends {
        let (results, done) = channel();
        Sends { sends: HashMap::new(), next: 0, asked: None, waiting: VecDeque::new(), results, done, ledger: Default::default(), marks: HashMap::new() }
    }
}

impl Sends {
    /// The tickets of the sends in flight (what a test finds its send by).
    #[cfg(test)]
    pub fn sends_keys(&self) -> Vec<u64> {
        self.sends.keys().copied().collect()
    }

    /// Whether a note or a question sent to an agent was answered and not looked at yet: the Changes tab's dot.
    pub fn any_unseen(&self) -> bool {
        self.ledger.any_unseen()
    }

    /// Whether `address` has a "Sent" mark in its pane.
    pub fn marked(&self, address: &str) -> bool {
        self.marks.contains_key(address)
    }

    /// The ticket of the send to `address` that the core is holding for the person's draft, if one is: what its pane's strip is for.
    pub fn waiting_ticket(&self, address: &str) -> Option<u64> {
        self.sends.iter().find(|(_, (send, state))| state.is_waiting() && send.agent.address == address).map(|(t, _)| *t)
    }

    /// The ids of the notes of `space` that a send still here carries (typed, held for the person's typing, asking a question): they are on their way until it is done, failed, copied or cancelled.
    pub fn flying<'a>(&'a self, space: &'a str) -> impl Iterator<Item = &'a str> {
        self.sends.values().filter(move |(s, _)| s.space == space).flat_map(|(s, _)| s.payload.told.iter().map(|t| t.id.as_str()))
    }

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
    /// ([`Rundr::send_answer`]). `copied`: what the toast says was copied where the text goes to the clipboard instead. `payload`: notes to stamp once it was sent, and what it is about.
    pub fn send_to_agent(&mut self, space: &str, agent: &Agent, text: String, copied: &str, payload: Payload, tx: &mut Tx) {
        if agent.queueable && !payload.now {
            self.queue_to_agent(space, agent, text, payload, tx);
            return;
        }
        self.sends.next += 1;
        let ticket = self.sends.next;
        let record = self.send_record(agent);
        let wanted = Wanted { ticket, terminal: agent.address.clone(), name: agent.name.clone(), text: text.clone() };
        self.sends.sends.insert(ticket, (Send { space: space.to_owned(), agent: agent.clone(), text, copied: copied.to_owned(), payload, snapshot: None }, State::Idle));
        self.sends_feed(ticket, Event::Start { send: wanted, record, now: tx.clock() }, tx);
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
        let now = tx.clock();
        // A send the core is holding (for the person's draft) says so after two seconds; one that has taken too long is unsure.
        let waiting: Vec<u64> = self.sends.sends.iter().filter(|(_, (_, state))| matches!(state, State::Sending { .. } | State::Waiting { .. })).map(|(t, _)| *t).collect();
        for ticket in waiting {
            let before = self.sends.sends.get(&ticket).map(|(_, state)| state.is_waiting());
            self.sends_feed(ticket, Event::Tick { now }, tx);
            changed |= before != self.sends.sends.get(&ticket).map(|(_, state)| state.is_waiting());
        }
        let before = self.sends.marks.len();
        self.sends.marks.retain(|_, until| *until > now);
        changed |= self.sends.marks.len() != before;
        let answers: Vec<(u64, Event, Option<String>)> = self.sends.done.try_iter().collect();
        for (ticket, event, snapshot) in answers {
            if let Some((send, _)) = self.sends.sends.get_mut(&ticket) {
                send.snapshot = snapshot;
            }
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
        self.sends_feed(asked.ticket, Event::Answer { answer, now: tx.clock() }, tx);
    }

    /// Cancel on a pane's "Waiting for you to finish typing in the terminal…": the window stops waiting. The core may still type it, so the person is told to check the terminal.
    pub fn send_give_up(&mut self, address: &str, tx: &mut Tx) {
        if let Some(ticket) = self.sends.waiting_ticket(address) {
            self.sends_feed(ticket, Event::GiveUp, tx);
        }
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

    /// Whether the terminal at `address` is on screen: a pane of the tab shown in the selected space, with the terminals not hidden under a maximised panel or a page.
    pub(crate) fn terminal_in_view(&self, address: &str) -> bool {
        let Some(pane) = self.model.pane_of(address) else { return false };
        // The floating pane is in view while its card is on screen (a capsule is not); it is in no tab's tree.
        if self.float_pane() == Some(pane.as_str()) {
            return self.float_shows() == Some(pane.as_str());
        }
        !self.page_front() && !self.side_state().is_maximised() && self.model.active_tab().is_some_and(|t| self.tree_blocks(t).iter().any(|n| n.id == pane))
    }

    /// Gives send `ticket`'s machine `first` and carries out what it asks, and what the answers to that ask in turn.
    pub(crate) fn sends_feed(&mut self, ticket: u64, first: Event, tx: &mut Tx) {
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
                let Some((name, about, space)) = self.sends.sends.get(&ticket).map(|(s, _)| (s.agent.name.clone(), s.payload.seed.is_some(), s.space.clone())) else { return };
                let Some(core) = self.core.clone() else {
                    let result = self.scene_send(&terminal, &text, None);
                    queue.push_back(Event::Sent { result });
                    return;
                };
                let results = self.sends.results.clone();
                // The tree as it is just before the text goes in: what "Since your note" reads against. Only a send about lines or notes has a record, and only where snapshots are on.
                let (folder, home) = (std::path::PathBuf::from(self.folder_for(&space)), rundr_settings::home_dir());
                let take = about && self.settings.change_snapshots && !self.change_is_remote(&space);
                self.host.spawn("rundr-send", move |host: crate::state::Host| {
                    let snapshot = if take { rundr_automations::ledger::snapshot_before_send(&folder, &home, rundr_service::system_now()) } else { None };
                    let result = crate::automations::core_send(&core, &terminal, &text, None, "rundr", &name);
                    let _ = results.send((ticket, Event::Sent { result }, snapshot));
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
            Effect::Done { ticket, delivered } => {
                if let Some((send, _)) = self.sends.sends.remove(&ticket) {
                    self.record_send(&send, &delivered, tx);
                    // The agent is beside the panel the person sent from (or in the tab they are at): its pane says so for a moment, and the keyboard stays where it was. An agent they cannot see
                    // (another tab, another space, the panel maximised over it) is said in the toast, with the button that shows it: nothing switches tabs for them.
                    let went = |place: &str| rundr_feature_review::tellnotes::went(send.payload.told.len(), "sent to", &format!("{}{place}", send.agent.name));
                    if self.terminal_in_view(&send.agent.address) {
                        self.sends.marks.insert(send.agent.address.clone(), tx.clock() + MARK_SECS);
                        tx.wake_after(std::time::Duration::from_secs_f64(MARK_SECS));
                        self.toast(went(""), "", false, None);
                    } else {
                        let pane = self.model.pane_of(&send.agent.address);
                        let space = pane.as_deref().and_then(|p| self.model.space_of(p)).map(|sp| sp.id.clone());
                        let tab = pane.as_deref().and_then(|p| self.model.tab_of(p)).map(|t| t.id.clone());
                        let place = if space != self.model.active {
                            " in another space"
                        } else if tab.is_some() && tab != self.model.active_tab().map(|t| t.id.clone()) {
                            " in another tab"
                        } else {
                            ""
                        };
                        self.toast_show(went(place), &send.agent.address);
                    }
                    self.tell_mark(&send.space, &send.payload.told, &send.agent.name, tx.clock());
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
            // The window stopped waiting and does not know. There is no "Try again" (the core has no message id and may still type it): the person is told, with the button that shows the terminal. The send stays,
            // so an answer that comes later still lands (a delivery is recorded; a refusal is shown).
            Effect::Unsure { ticket, gave_up } => {
                let Some(address) = self.sends.sends.get(&ticket).map(|(s, _)| s.agent.address.clone()) else { return };
                let title = if gave_up { format!("{}. It may still be typed when you stop typing there", explicit::MAY_HAVE_BEEN_SENT) } else { explicit::MAY_HAVE_BEEN_SENT.to_owned() };
                self.toast_show(title, &address);
            }
            Effect::WakeAt(at) => tx.wake_at(at),
            Effect::Failed { ticket, why, text } => {
                if let Some((send, _)) = self.sends.sends.remove(&ticket) {
                    self.ask_copy(text, format!("Could not send to {} ({}) \u{b7} {}", send.agent.name, why.words, send.copied), tx);
                }
            }
        }
    }
}
