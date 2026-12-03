//! A person's own send as the delivery machine's second origin: the window's half.
//!
//! Ask the agent about a selection or a step, send notes to the agent, Rewind's "Send": each is **the same machine** ([`rundr_automations::deliver`]) an automation's message goes through, with
//! `Origin::Explicit` ([`rundr_automations::gate`]). It is judged by the same report and the same screen and the same two looks; when they pass, the text is typed as an automation's is (never with
//! Enter); when they do not, **nothing is typed**: the machine asks ([`Effect::Refused`]), and the dialog ([`crate::views::send_refused`]) says what rundr sees and offers what
//! [`gate::options`] allows for that cause: "Copy instead" always, "Type anyway" only where rundr merely cannot tell (no report, a screen it does not know, a terminal that is not a known agent),
//! never where something asks the person (a prompt, a dialog, the agent's own question, a pager, an editor) or text is on the input line. No setting turns this off.
//!
//! This file carries the machine's effects out: the screen it asks for is the window's own copy of the terminal (a person's send only goes to a terminal the window shows), the typing is the
//! keyboard's path ([`Rundr::type_into`]), and the answer to a dialog is an event. The machine is one for the window, so a second send made while the first is asked about waits behind it.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use rundr_automations::deliver::{self, Answer, Dest, Effect, Event, Offer, Reach, State, View};
use rundr_automations::gate::{Cause, Options, Why};
use rundr_automations::model::Ms;
use rune::Tx;

use rundr_automations::ask::Agent;
use rundr_automations::ask::Told;
use crate::state::{Overlay, Rundr};

/// A send on its way: where it goes, what it says, and what is done once it is typed.
#[derive(Clone, Debug)]
pub struct Send {
    pub space: String,
    pub agent: Agent,
    pub text: String,
    /// What the toast says was copied where the text goes to the clipboard instead ("question copied", "notes copied").
    pub copied: String,
    /// The notes this text is made of, stamped once it is typed (`change::tellnotes`); none for a question.
    pub told: Vec<Told>,
}

/// What a refused send asks the person.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub ticket: u64,
    pub why: Why,
    pub options: Options,
}

/// The window's sends: the machine, what each ticket is, when the machine wants to look again, and the question being asked.
#[derive(Default)]
pub struct Sends {
    machine: State,
    sends: HashMap<u64, Send>,
    next: u64,
    wake: Option<Ms>,
    /// The question the open dialog asks.
    pub asked: Option<Asked>,
    /// Sends the person gave up on (a dialog closed): the machine is told at the next poll, which has a `Tx`.
    gave_up: Vec<u64>,
    /// Terminals the person typed in since the last poll.
    typed: Vec<String>,
}

impl Sends {
    /// The send the open dialog is about.
    pub fn asked_send(&self) -> Option<&Send> {
        self.asked.as_ref().and_then(|a| self.sends.get(&a.ticket))
    }
}

impl Rundr {
    /// Whether `address` is a terminal that runs a known agent program that has never reported a status: the window does not list it as an agent, but it is one.
    pub(crate) fn is_silent_agent(&self, address: &str) -> bool {
        self.live.get(address).is_some_and(crate::automations::silent_record)
    }

    /// Why a person's send to `a` is not typed on its report alone: the terminal is not a known agent, or its machine or the core cannot be reached, or its own report does not put it at its input line.
    fn send_blocked(&self, a: &Agent) -> Option<Why> {
        let is_agent = self.live.get(&a.address).is_some_and(|r| r["program"]["agent"] == true);
        if !is_agent && !self.is_silent_agent(&a.address) {
            // What it is now, not what it was when the send was asked for: the program may have ended since (a shell is in its place).
            let now = self.live.get(&a.address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty());
            let words = now.map_or_else(|| "this terminal is not running a known agent".to_owned(), |n| format!("this terminal runs {n}, which is not a known agent"));
            return Some(Why::new(Cause::NotAgent, words));
        }
        self.auto_blocked(a)
    }

    /// What the machine sees of the terminals the sends go to.
    fn sends_view(&self) -> View {
        let mut agents: Vec<Reach> = Vec::new();
        for send in self.sends.sends.values() {
            if !agents.iter().any(|r| r.address == send.agent.address) {
                agents.push(Reach { address: send.agent.address.clone(), name: send.agent.name.clone(), blocked: self.send_blocked(&send.agent) });
            }
        }
        View { agents, ..View::default() }
    }

    /// Sends `text` to `agent`'s terminal for `space`: the delivery machine decides, with the same evidence an automation's message gets, and the text is typed (no Enter ever), or nothing is typed and
    /// the person is asked ([`Rundr::send_answer`]). `copied`: what the toast says was copied where the text goes to the clipboard instead. `told`: notes to stamp once it was typed.
    ///
    /// A terminal the person typed in during the last ten seconds is left alone as before: the text is copied. The agent must be one the window shows (`Choice::One` or one the person picked): a
    /// send is typed through the window's own copy of the terminal, which is also what the screen is read from.
    pub fn send_to_agent(&mut self, space: &str, agent: &Agent, text: String, copied: &str, told: Vec<Told>, tx: &mut Tx) {
        if let Err(refusal) = self.tell.quiet(&agent.key, Instant::now()) {
            self.ask_copy(text, format!("{} \u{b7} {copied}", refusal.words()), tx);
            return;
        }
        self.sends.next += 1;
        let ticket = self.sends.next;
        self.sends.sends.insert(ticket, Send { space: space.to_owned(), agent: agent.clone(), text: text.clone(), copied: copied.to_owned(), told });
        let now = rundr_feature_automations_ui::autos_now(self);
        let offer = Offer { ticket, text, clause: None, enter: false, dest: Dest::Explicit { terminal: agent.address.clone() } };
        self.sends_feed(Event::Offer { offer, now }, tx);
        let view = self.sends_view();
        self.sends_feed(Event::Look { now, view }, tx);
    }

    /// The window's turn for sends (every poll, not twice a second: a look at a screen is due 400 ms after the first): what the person gave up on is let go of, a dialog that closed another way is a
    /// give-up, and the machine looks again when it asked to.
    pub fn poll_sends(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !self.overlays.iter().any(|o| matches!(o, Overlay::SendRefused))
            && let Some(asked) = self.sends.asked.take()
        {
            self.sends.gave_up.push(asked.ticket);
        }
        for ticket in std::mem::take(&mut self.sends.gave_up) {
            let now = rundr_feature_automations_ui::autos_now(self);
            self.sends_feed(Event::Answer { now, ticket, answer: Answer::Cancel }, tx);
            changed = true;
        }
        for terminal in std::mem::take(&mut self.sends.typed) {
            if self.sends.machine.busy() {
                let now = rundr_feature_automations_ui::autos_now(self);
                self.sends_feed(Event::PersonTyped { terminal, now }, tx);
                changed = true;
            }
        }
        let Some(at) = self.sends.wake else { return changed };
        let now = rundr_feature_automations_ui::autos_now(self);
        if now < at {
            return changed;
        }
        self.sends.wake = None;
        let view = self.sends_view();
        self.sends_feed(Event::Look { now, view }, tx);
        true
    }

    /// The person's answer to the dialog: copy the text, type it anyway, or cancel. What the dialog does not offer for this cause ([`gate::options`]) is not taken: the question stays.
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
        self.sends.asked = None;
        self.finish_overlay(crate::overlay::machine::Kind::SendRefused);
        let now = rundr_feature_automations_ui::autos_now(self);
        self.sends_feed(Event::Answer { now, ticket: asked.ticket, answer }, tx);
    }

    /// The dialog was closed (Escape, its cross, a press outside it): the send is given up; the machine hears of it at the next poll.
    pub fn send_dismiss(&mut self) {
        if let Some(asked) = self.sends.asked.take() {
            self.sends.gave_up.push(asked.ticket);
        }
        self.cancel_overlay(crate::overlay::machine::Kind::SendRefused);
    }

    /// The person typed in `address`: the machine hears of it at the next poll and asks instead of typing over them.
    pub(crate) fn sends_person_typed(&mut self, address: &str) {
        if self.sends.machine.busy() {
            self.sends.typed.push(address.to_owned());
        }
    }

    /// Gives the machine `first` and carries out what it asks, and what the answers to that ask in turn.
    fn sends_feed(&mut self, first: Event, tx: &mut Tx) {
        let mut queue: VecDeque<Event> = VecDeque::from([first]);
        while let Some(event) = queue.pop_front() {
            let effects = deliver::step(&mut self.sends.machine, event);
            for effect in effects {
                self.sends_do(effect, &mut queue, tx);
            }
        }
    }

    fn send_for(&self, terminal: &str) -> Option<(u64, &Send)> {
        self.sends.sends.iter().find(|(_, s)| s.agent.address == terminal).map(|(t, s)| (*t, s))
    }

    fn sends_do(&mut self, effect: Effect, queue: &mut VecDeque<Event>, tx: &mut Tx) {
        match effect {
            Effect::Read { terminal } => {
                let result = self.send_for(&terminal).and_then(|(_, s)| self.terms.get(&s.agent.key)).map(|slot| crate::automations::screen_of(slot.term.snapshot())).ok_or_else(|| "the window has no copy of its screen".to_owned());
                queue.push_back(Event::Screen { now: rundr_feature_automations_ui::autos_now(self), terminal, result });
            }
            Effect::Type { terminal, bytes, tickets, .. } => {
                let at = rundr_feature_automations_ui::autos_now(self);
                // What the program echoes is not its own output: the report's age is not judged by it.
                self.autos.outputs.entry(terminal.clone()).or_default().explained(at);
                let found = tickets.first().and_then(|t| self.sends.sends.get(t)).map(|s| (s.agent.key.clone(), s.space.clone()));
                let result = match found {
                    Some((key, space)) if self.type_into(&key, &bytes) => {
                        self.tell.sent(&space, bytes, Instant::now());
                        Ok(())
                    }
                    _ => Err("the terminal went away".to_owned()),
                };
                queue.push_back(Event::Sent { now: rundr_feature_automations_ui::autos_now(self), result });
            }
            Effect::Accepted { ticket, .. } => {
                if let Some(send) = self.sends.sends.remove(&ticket) {
                    self.toast_show(format!("Typed into {}", send.agent.name), &send.agent.address);
                    self.tell_mark(&send.space, &send.told, &send.agent.name, tx.clock());
                }
            }
            Effect::Refused { ticket, why, options } => {
                self.sends.asked = Some(Asked { ticket, why, options });
                self.open_overlay(Overlay::SendRefused);
            }
            Effect::Copy { ticket, text } => {
                if let Some(send) = self.sends.sends.remove(&ticket) {
                    self.ask_copy(text, format!("Not typed into {} \u{b7} {}", send.agent.name, send.copied), tx);
                }
            }
            Effect::Cancelled { ticket } => {
                self.sends.sends.remove(&ticket);
            }
            Effect::Skipped { ticket, why } => {
                if let Some(send) = self.sends.sends.remove(&ticket) {
                    self.ask_copy(send.text, format!("Could not type into {} ({why}) \u{b7} {}", send.agent.name, send.copied), tx);
                }
            }
            Effect::Wake(at) => {
                self.sends.wake = Some(self.sends.wake.map_or(at, |w| w.min(at)));
                tx.wake_after(Duration::from_millis(u64::try_from((at - rundr_feature_automations_ui::autos_now(self)).max(1)).unwrap_or(1)));
            }
            // A person's send waits for nothing but its own look; it never presses Enter, starts an agent, notifies or gives up a run.
            Effect::Waiting { .. } | Effect::Press { .. } | Effect::Spawn { .. } | Effect::Notify { .. } | Effect::GaveUp { .. } => {}
        }
    }
}
