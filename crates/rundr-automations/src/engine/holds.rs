//! The messages held for the person (Hold for me): one [`held::State`] per terminal that has some, kept in the workspace's state file so a restart does not lose them, and settled into the history
//! with what became of each (sent, discarded, expired, failed). The window shows them (the pane's header, the workspace's row, a toast, the Automations page) and the person's Send, Edit and
//! Discard come back as [`Input::Held`](super::Input::Held).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Engine, Output};
use crate::held::{self, Item, Outcome as Ended};
use crate::model::{Delivered, Gate, Hold, Ms, Outcome, Run, WorkspaceState};

/// What the person did with the messages held for a terminal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HeldAction {
    /// Send them (together, as one message): `terminal.send`, never forced.
    Send,
    /// Send them if they are what the person was shown: the stamp ([`stamp`]) of the messages held when the strip or the row they pressed was drawn. Any other, and nothing is sent: the engine says so.
    SendAsked(String),
    /// Open their text in the dialog.
    Edit,
    /// Open their text in the dialog if they are what the person was shown (see [`HeldAction::SendAsked`]); else nothing opens and the engine says so.
    EditAsked(String),
    /// The dialog's text: sent as one message in place of them.
    EditDone(String),
    /// The dialog was closed without sending.
    EditCancel,
    /// Drop them (recorded).
    Discard,
    /// Drop them (recorded) if they are what the person was asked about: the stamp ([`stamp`]) of the messages held when the confirm opened. Any other, and nothing is dropped: the engine says so.
    DiscardAsked(String),
    /// Open one queued message (named by its `uid`) in the dialog: what comes back replaces it, and it stays queued.
    EditOne(String),
    /// Send one queued message now (never forced; no `if`).
    SendOne(String),
    /// Remove one queued message.
    Remove(String),
    /// Move one queued message a place up (`true`) or down.
    Move(String, bool),
}

/// Where the messages held for a terminal are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeldPhase {
    /// Waiting for the person.
    Waiting,
    /// The person is editing them in the dialog.
    Editing,
    /// `terminal.send` is in flight.
    Sending,
    /// The last send was refused or failed; they are kept.
    Failed,
}

/// The messages held for one terminal, for what shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldView {
    pub workspace: String,
    pub workspace_name: String,
    pub terminal: String,
    pub items: Vec<Item>,
    pub phase: HeldPhase,
    /// Why the last send failed, in words.
    pub failure: Option<String>,
    /// What would be sent: the messages joined, as one plain line.
    pub text: String,
}

/// What a Discard confirm names: each message by who held it, when and how long it is. A message that arrives after the question changes it; an edit that keeps the length does not change the time.
pub fn stamp(items: &[Item]) -> String {
    items.iter().map(|i| format!("{}:{}:{}:{}", i.uid, i.automation, i.at, i.text.len())).collect::<Vec<_>>().join("|")
}

impl HeldAction {
    /// The stamp of what the person was shown, for an action that carries one.
    pub fn asked(&self) -> Option<&str> {
        match self {
            HeldAction::SendAsked(asked) | HeldAction::EditAsked(asked) | HeldAction::DiscardAsked(asked) => Some(asked),
            _ => None,
        }
    }

    /// What the engine says when a Send or a Discard that carries a stamp meets a hold whose Edit dialog is open: the messages are being edited, and nothing was done. `one` says the dialog holds one queued
    /// message, not the held ones. An Edit has no words here: where it asks for what the dialog holds, a second Edit changes nothing and opens the dialog again where it is not on screen
    /// ([`Engine::editing_refusal`] says it for an Edit of anything else).
    pub fn editing_words(&self, one: bool) -> Option<&'static str> {
        match (self, one) {
            (HeldAction::SendAsked(_), false) => Some(SEND_EDITING),
            (HeldAction::DiscardAsked(_), false) => Some(DISCARD_EDITING),
            (HeldAction::SendAsked(_), true) => Some(SEND_EDITING_ONE),
            (HeldAction::DiscardAsked(_), true) => Some(DISCARD_EDITING_ONE),
            _ => None,
        }
    }

    /// What the engine says when this action was asked about messages that are no longer what is held: nothing was done.
    pub fn changed_words(&self) -> &'static str {
        match self {
            HeldAction::SendAsked(_) => SEND_CHANGED,
            HeldAction::EditAsked(_) => EDIT_CHANGED,
            _ => DISCARD_CHANGED,
        }
    }
}

/// What the engine says when a Send is asked of messages whose Edit dialog is open (the dialog's own Send sends what is edited).
/// A dialog that is not on screen (its window closed) leaves the hold as it was: Edit opens it again, and the words say so.
pub const SEND_EDITING: &str = "These messages are open in the Edit dialog, so nothing was sent. Send them from the dialog, or cancel it. If it is not on screen, choose Edit to open it again.";
/// What the engine says when a Discard is asked of messages whose Edit dialog is open.
pub const DISCARD_EDITING: &str = "These messages are open in the Edit dialog, so nothing was discarded. Cancel the dialog first. If it is not on screen, choose Edit to open it again.";
/// What the engine says when a Send is asked of messages while the Edit dialog holds one queued message: the held ones are not what the dialog has.
pub const SEND_EDITING_ONE: &str = "A queued message is open in the Edit dialog, so nothing was sent. Finish or cancel it there first. If the dialog is not on screen, choose Edit on that message to open it again.";
/// What the engine says when a Discard is asked of messages while the Edit dialog holds one queued message.
pub const DISCARD_EDITING_ONE: &str = "A queued message is open in the Edit dialog, so nothing was discarded. Finish or cancel it there first. If the dialog is not on screen, choose Edit on that message to open it again.";
/// What the engine says when an Edit is asked of something other than what the Edit dialog holds (held messages while one queued message is open, a queued message while the held ones or another are open).
pub const EDIT_ELSEWHERE: &str = "Other messages are open in the Edit dialog, so nothing was opened. Finish or cancel it there first. If the dialog is not on screen, choose Edit on what it holds to open it again.";
/// What the engine says when a Discard was asked about messages that are no longer what is held.
pub const DISCARD_CHANGED: &str = "What is held for this agent changed since you were asked, so nothing was discarded. Look at it and press Discard again.";
/// What the engine says when a Send was asked about messages that are no longer what is held.
pub const SEND_CHANGED: &str = "What is held for this agent changed since you were shown it, so nothing was sent. Look at it and press Send again.";
/// What the engine says when an Edit was asked about messages that are no longer what is held.
pub const EDIT_CHANGED: &str = "What is held for this agent changed since you were shown it, so nothing was opened. Look at it and press Edit again.";

impl HeldView {
    /// The earliest time one of them expires.
    pub fn expires(&self) -> Option<Ms> {
        self.items.iter().map(|i| i.expires).min()
    }
}

/// How long the queue waits after a message the core did not see the agent start on, with no sign that the turn went by ([`crate::model::Gate`]).
const UNSTARTED_WAIT: Ms = 120_000;

/// The text of a send that was being made when rundr closed is not known to have gone in: it is kept as a failure that says so.
const CLOSED_WHILE_SENDING: &str = "rundr was closed while it was being sent: look at the terminal before sending it again";

impl Engine {
    /// Every workspace's messages held for the person by automations (Hold for me), oldest first.
    pub fn held(&self) -> Vec<HeldView> {
        self.holds_of(false)
    }

    /// Every workspace's messages the person queued for an agent (they go by themselves when it is idle), oldest first.
    pub fn queued(&self) -> Vec<HeldView> {
        self.holds_of(true)
    }

    /// The person's queue in one workspace.
    pub fn queued_in(&self, workspace: &str) -> Vec<HeldView> {
        self.queued().into_iter().filter(|v| v.workspace == workspace).collect()
    }

    /// The person's queue for one terminal, if it has anything in it.
    pub fn queued_for(&self, terminal: &str) -> Option<HeldView> {
        self.queued().into_iter().find(|v| v.terminal == terminal)
    }

    fn holds_of(&self, mine: bool) -> Vec<HeldView> {
        let mut out: Vec<HeldView> = self
            .slots
            .values()
            .flat_map(|slot| {
                slot.holds.iter().filter_map(|(terminal, state)| {
                    let mut view = Self::held_view(&slot.ws.key, &slot.ws.name, terminal, state, mine)?;
                    // A read-only copy has no machine in flight: what the engine said the hold is doing stands in.
                    if self.reader && let Some(phase) = slot.phases.get(terminal) {
                        view.phase = *phase;
                    }
                    Some(view)
                })
            })
            .collect();
        out.sort_by_key(|v| v.items.first().map(|i| i.at));
        out
    }

    /// What the engine says to a Send or a Discard of the messages held for `terminal` while they are open in the Edit dialog (their window's copy shows what arrived since among them, which the engine's stamp does
    /// not hold until the dialog closes): none when no dialog is open for them.
    pub(crate) fn editing_refusal(&self, workspace: &str, terminal: &str, action: &HeldAction) -> Option<&'static str> {
        match self.slots.get(workspace)?.holds.get(terminal)? {
            held::State::Editing { only, .. } => {
                // An Edit of what the dialog holds is the way back to a dialog that is not on screen: the state is as it was, and the window opens the dialog on what is held. Of anything else it is no way back.
                let same = match (action, only) {
                    (HeldAction::Edit | HeldAction::EditAsked(_), None) => Some(true),
                    (HeldAction::EditOne(uid), Some(id)) => Some(self.hold_item(workspace, terminal, uid) == Some(*id)),
                    (HeldAction::Edit | HeldAction::EditAsked(_) | HeldAction::EditOne(_), _) => Some(false),
                    _ => None,
                };
                match same {
                    Some(true) => None,
                    Some(false) => Some(EDIT_ELSEWHERE),
                    None => action.editing_words(only.is_some()),
                }
            }
            _ => None,
        }
    }

    /// Whether what is held for `terminal` is what `asked` names ([`stamp`]): the one check a Discard that was asked about messages goes by, made on the engine's own state.
    pub(crate) fn held_is(&self, workspace: &str, terminal: &str, asked: &str) -> bool {
        self.held_of(workspace, terminal).is_some_and(|v| stamp(&v.items) == asked)
    }

    /// The messages held in one workspace.
    pub fn held_in(&self, workspace: &str) -> Vec<HeldView> {
        self.held().into_iter().filter(|v| v.workspace == workspace).collect()
    }

    /// The messages held for `terminal` in `workspace`: the pair together, as a terminal may be held in more than one workspace's layer.
    pub fn held_of(&self, workspace: &str, terminal: &str) -> Option<HeldView> {
        self.held().into_iter().find(|v| v.workspace == workspace && v.terminal == terminal)
    }

    /// The messages held for one terminal, if any (the first, in any workspace: the terminal that has the keyboard has one).
    pub fn held_for(&self, terminal: &str) -> Option<HeldView> {
        self.held().into_iter().find(|v| v.terminal == terminal)
    }

    /// What a hold is doing.
    pub(crate) fn phase_of(state: &held::State) -> Option<HeldPhase> {
        Some(match state {
            held::State::Editing { .. } => HeldPhase::Editing,
            held::State::Sending { .. } => HeldPhase::Sending,
            held::State::Failed { .. } => HeldPhase::Failed,
            _ => HeldPhase::Waiting,
        })
    }

    fn held_view(workspace: &str, name: &str, terminal: &str, state: &held::State, mine: bool) -> Option<HeldView> {
        let all = state.items();
        let items: Vec<Item> = all.iter().filter(|i| i.origin.queues() == mine).cloned().collect();
        if items.is_empty() {
            return None;
        }
        let items = &items[..];
        let phase = Self::phase_of(state).unwrap_or(HeldPhase::Waiting);
        Some(HeldView { workspace: workspace.to_owned(), workspace_name: name.to_owned(), terminal: terminal.to_owned(), items: items.to_vec(), phase, failure: state.failure().map(str::to_owned), text: held::text_of(items) })
    }

    /// The holds a workspace's state file kept: what was waiting still waits; a send that was in flight is a failure that says so.
    pub(crate) fn load_holds(state: &WorkspaceState, ids: &mut u64) -> BTreeMap<String, held::State> {
        let mut out = BTreeMap::new();
        for hold in &state.held {
            let mut items = hold.items.clone();
            for item in &mut items {
                *ids += 1;
                item.id = *ids;
            }
            if items.is_empty() {
                continue;
            }
            out.insert(hold.terminal.clone(), match &hold.failed {
                Some(why) => held::State::Failed { items, why: why.clone() },
                None => held::State::Held { items },
            });
        }
        out
    }

    /// What goes into the state file: the holds that are still the person's to deal with.
    fn saved_holds(slot: &super::Slot) -> Vec<Hold> {
        slot.holds
            .iter()
            .filter_map(|(terminal, state)| {
                let (items, failed) = match state {
                    held::State::Held { items } | held::State::Editing { items, .. } => (items.clone(), None),
                    held::State::Failed { items, why } => (items.clone(), Some(why.clone())),
                    held::State::Sending { items, .. } => (items.clone(), Some(CLOSED_WHILE_SENDING.to_owned())),
                    _ => return None,
                };
                let mut all = items;
                all.extend(state.queued().iter().cloned());
                (!all.is_empty()).then(|| Hold { terminal: terminal.clone(), items: all, failed })
            })
            .collect()
    }

    /// Writes the holds into the workspace's state (the next `save_state` saves them).
    pub(crate) fn sync_held(&mut self, workspace: &str) {
        let Some(slot) = self.slots.get(workspace) else { return };
        let saved = Self::saved_holds(slot);
        if let Some(slot) = self.slots.get_mut(workspace) {
            slot.state.held = saved;
        }
    }

    /// A message of automation `ticket`'s run is held for `terminal` of the workspace.
    pub(crate) fn hold(&mut self, workspace: &str, ticket: u64, terminal: &str, text: &str, clause: Option<(String, String)>, now: Ms) {
        let Some(t) = self.tickets.get(&ticket) else { return };
        let (automation, name) = (t.automation.clone(), self.definition(&t.automation).map(|d| d.name.clone()).unwrap_or_default());
        let hours = self.file.settings.held_hours.max(1);
        let item = Item { automation, name, text: crate::deliver::typed_text(text), clause, at: now, expires: now + (hours * 3_600_000) as Ms, id: ticket, origin: held::Origin::Automation, uid: format!("{now:x}-{ticket:x}"), record: None };
        let Some(slot) = self.slots.get_mut(workspace) else { return };
        match slot.holds.get_mut(terminal) {
            Some(state) => {
                held::step(state, held::Event::Add { item });
            }
            None => {
                slot.holds.insert(terminal.to_owned(), held::State::new(item));
            }
        }
        self.sync_held(workspace);
        self.save_state(workspace);
    }

    /// What the person did with the messages held for `terminal`, or what came of the send that did it.
    pub(crate) fn held_step(&mut self, workspace: &str, terminal: &str, event: held::Event, now: Ms, out: &mut Vec<Output>) {
        let Some(state) = self.slots.get_mut(workspace).and_then(|s| s.holds.get_mut(terminal)) else { return };
        let mine = state.items().iter().any(|i| i.origin.queues());
        let sent_event = matches!(event, held::Event::Delivered { .. }).then(|| (mine, event.clone()));
        let effects = held::step(state, event);
        let over = state.is_over();
        let queued: Vec<Item> = if over { state.queued().to_vec() } else { Vec::new() };
        let sending: Vec<Item> = if matches!(state, held::State::Sending { .. }) { state.items().to_vec() } else { Vec::new() };
        for effect in effects {
            match effect {
                held::Effect::Deliver { text, at } => {
                    let records = sending.iter().filter_map(|i| i.record.clone()).collect();
                    out.push(Output::SendHeld { workspace: workspace.to_owned(), terminal: terminal.to_owned(), text, at, records });
                }
                held::Effect::Read => out.push(Output::ReadHeld { workspace: workspace.to_owned(), terminal: terminal.to_owned() }),
                held::Effect::Settled { items, outcome } => {
                    for item in items {
                        let mine = item.origin.queues();
                        let (kind, words, delivered) = match &outcome {
                            Ended::Sent(d) if mine => (Outcome::Fired, format!("Queued {} sent: {}", item.from_words(), d.words()), Some(d.clone())),
                            Ended::Sent(d) => (Outcome::Fired, format!("Held message sent by you: {}", d.words()), Some(d.clone())),
                            Ended::Discarded if mine => (Outcome::Skipped, format!("Queued {} removed by you", item.from_words()), None),
                            Ended::Discarded => (Outcome::Skipped, "Held message discarded by you".to_owned(), None),
                            Ended::Expired => (Outcome::Expired, format!("Held message expired after {} hours: it was never sent", self.file.settings.held_hours.max(1)), None),
                        };
                        // A queued message that did not go in leaves nothing to follow: its send record goes with it.
                        if let (Some(record), false) = (&item.record, matches!(outcome, Ended::Sent(_))) {
                            out.push(Output::DropRecord { workspace: workspace.to_owned(), record: record.clone() });
                        }
                        self.held_row(workspace, &item, terminal, now, kind, words, delivered);
                    }
                }
                held::Effect::Failed { items, why } => {
                    for item in items.iter().take(1) {
                        self.held_row(workspace, item, terminal, now, Outcome::Failed, format!("Held message could not be sent: {why}"), None);
                    }
                }
                held::Effect::Changed | held::Effect::Wake(_) => {}
            }
        }
        // A message of the person's went in: the next waits for that turn to end.
        if let Some((true, held::Event::Delivered { delivered })) = sent_event
            && let Some(slot) = self.slots.get_mut(workspace)
        {
            slot.state.gates.insert(terminal.to_owned(), Gate { turn: delivered.turn, since: now, started: delivered.started == Some(true), left_rest: false });
        }
        if over && let Some(slot) = self.slots.get_mut(workspace) {
            slot.holds.remove(terminal);
            // What came while the others were edited or sent is held, in order, for the same terminal.
            if !queued.is_empty() {
                slot.holds.insert(terminal.to_owned(), held::State::Held { items: queued });
            }
        }
        self.sync_held(workspace);
        self.save_state(workspace);
        out.push(Output::Changed);
    }

    /// The engine's id of the held message named `uid` for `terminal`.
    pub(crate) fn hold_item(&self, workspace: &str, terminal: &str, uid: &str) -> Option<u64> {
        let state = self.slots.get(workspace)?.holds.get(terminal)?;
        state.items().iter().chain(state.queued()).find(|i| i.uid == uid).map(|i| i.id)
    }

    /// The person queues a message for `terminal`: it is held with the others, in order, and goes by itself when the agent is idle ([`crate::held`]). Its send record (`record`) follows it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn queue(&mut self, workspace: &str, terminal: &str, text: &str, origin: held::Origin, record: Option<String>, now: Ms, out: &mut Vec<Output>) {
        let text = crate::deliver::typed_text(text);
        if text.is_empty() || !self.slots.contains_key(workspace) {
            return;
        }
        self.next_hold += 1;
        let hours = self.file.settings.held_hours.max(1);
        let uid = format!("{now:x}-{:x}", self.next_hold);
        let item = Item { automation: String::new(), name: String::new(), text, clause: None, at: now, expires: now + (hours * 3_600_000) as Ms, id: self.next_hold, origin, uid, record };
        let Some(slot) = self.slots.get_mut(workspace) else { return };
        match slot.holds.get_mut(terminal) {
            Some(state) => {
                held::step(state, held::Event::Add { item });
            }
            None => {
                slot.holds.insert(terminal.to_owned(), held::State::new(item));
            }
        }
        self.sync_held(workspace);
        self.save_state(workspace);
        out.push(Output::Changed);
        // The agent may be idle already: the next look finds it, at once.
        out.push(Output::NeedView { workspace: workspace.to_owned() });
    }

    /// A look at the workspace's terminals: an agent at rest by the core's record, with a queued message waiting for it, gets the next one's screen read ([`held::Event::Rest`]). An agent that is working, blocked or
    /// silent is a reason to wait, and nothing is done.
    pub(crate) fn queue_look(&mut self, workspace: &str, view: &crate::deliver::View, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get_mut(workspace) else { return };
        let waiting: Vec<String> = slot.holds.iter().filter(|(_, state)| state.next_queued().is_some()).map(|(terminal, _)| terminal.clone()).collect();
        let mut due: Vec<(String, crate::report::Rest)> = Vec::new();
        let mut changed = false;
        for terminal in waiting {
            let Some(reach) = view.agents.iter().find(|a| a.address == terminal) else { continue };
            let turn = view.turns.get(&terminal).copied();
            let gate = slot.state.gates.get_mut(&terminal);
            match (&reach.ready, gate) {
                // Not at rest: a message in flight has begun, and the next waits for it to end.
                (Err(_), gate) => {
                    if let Some(gate) = gate
                        && !gate.left_rest
                    {
                        gate.left_rest = true;
                        changed = true;
                    }
                }
                (Ok(rest), Some(gate)) => {
                    let ended = gate.left_rest || turn.is_some_and(|t| t > gate.turn) || (!gate.started && now - gate.since >= UNSTARTED_WAIT);
                    if ended {
                        slot.state.gates.remove(&terminal);
                        changed = true;
                        due.push((terminal, *rest));
                    }
                }
                (Ok(rest), None) => due.push((terminal, *rest)),
            }
        }
        // The gate is kept with the journal: an engine that starts again between two messages finds it.
        if changed {
            self.save_state(workspace);
        }
        for (terminal, at) in due {
            self.held_step(workspace, &terminal, held::Event::Rest { at }, now, out);
        }
    }

    /// Expires what has been held for too long.
    pub(crate) fn tick_holds(&mut self, now: Ms, out: &mut Vec<Output>) {
        let due: Vec<(String, String)> = self
            .slots
            .iter()
            .flat_map(|(ws, slot)| slot.holds.iter().filter(|(_, h)| h.next_expiry().is_some_and(|t| t <= now)).map(|(t, _)| (ws.clone(), t.clone())))
            .collect();
        for (ws, terminal) in due {
            self.held_step(&ws, &terminal, held::Event::Tick { now }, now, out);
        }
    }

    /// A line of the history for a held message: what the person (or the clock) did with it.
    #[allow(clippy::too_many_arguments)]
    fn held_row(&mut self, workspace: &str, item: &Item, terminal: &str, now: Ms, outcome: Outcome, output: String, delivered: Option<Delivered>) {
        self.push_history(
            workspace,
            Run { at: now, automation: item.automation.clone(), name: item.name.clone(), outcome, event: None, output, sent: Some(item.text.chars().take(crate::run::HISTORY_TEXT_MAX).collect()), exit: None, kind: None, data: None, to: Some(terminal.to_owned()), replayed: false, delivered, turn_end: None, held: true, previous: false },
        );
    }
}
