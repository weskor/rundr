//! The messages held for the person (wait mode): one [`held::State`] per terminal that has some, kept in the workspace's state file so a restart does not lose them, and settled into the history
//! with what became of each (sent, discarded, expired, failed). The window shows them (the pane's header, the workspace's row, a toast, the Automations page) and the person's Send, Edit and
//! Discard come back as [`Input::Held`](super::Input::Held).

use std::collections::BTreeMap;

use super::{Engine, Output};
use crate::held::{self, Item, Outcome as Ended};
use crate::model::{Delivered, Hold, Ms, Outcome, Run, WorkspaceState};

/// What the person did with the messages held for a terminal.
#[derive(Clone, Debug, PartialEq)]
pub enum HeldAction {
    /// Send them (together, as one message): `terminal.send`, never forced.
    Send,
    /// Open their text in the dialog.
    Edit,
    /// The dialog's text: sent as one message in place of them.
    EditDone(String),
    /// The dialog was closed without sending.
    EditCancel,
    /// Drop them (recorded).
    Discard,
}

/// Where the messages held for a terminal are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

impl HeldView {
    /// The earliest time one of them expires.
    pub fn expires(&self) -> Option<Ms> {
        self.items.iter().map(|i| i.expires).min()
    }
}

/// The text of a send that was being made when rundr closed is not known to have gone in: it is kept as a failure that says so.
const CLOSED_WHILE_SENDING: &str = "rundr was closed while it was being sent: look at the terminal before sending it again";

impl Engine {
    /// Every workspace's held messages, oldest first.
    pub fn held(&self) -> Vec<HeldView> {
        let mut out: Vec<HeldView> = self.slots.values().flat_map(|slot| slot.holds.iter().filter_map(|(terminal, state)| Self::held_view(&slot.ws.key, &slot.ws.name, terminal, state))).collect();
        out.sort_by_key(|v| v.items.first().map(|i| i.at));
        out
    }

    /// The messages held in one workspace.
    pub fn held_in(&self, workspace: &str) -> Vec<HeldView> {
        self.held().into_iter().filter(|v| v.workspace == workspace).collect()
    }

    /// The messages held for one terminal, if any.
    pub fn held_for(&self, terminal: &str) -> Option<HeldView> {
        self.held().into_iter().find(|v| v.terminal == terminal)
    }

    fn held_view(workspace: &str, name: &str, terminal: &str, state: &held::State) -> Option<HeldView> {
        let items = state.items();
        if items.is_empty() {
            return None;
        }
        let phase = match state {
            held::State::Editing { .. } => HeldPhase::Editing,
            held::State::Sending { .. } => HeldPhase::Sending,
            held::State::Failed { .. } => HeldPhase::Failed,
            _ => HeldPhase::Waiting,
        };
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
        let item = Item { automation, name, text: crate::deliver::typed_text(text), clause, at: now, expires: now + (hours * 3_600_000) as Ms, id: ticket };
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
        let effects = held::step(state, event);
        let over = state.is_over();
        let queued: Vec<Item> = if over { state.queued().to_vec() } else { Vec::new() };
        for effect in effects {
            match effect {
                held::Effect::Deliver { text } => out.push(Output::SendHeld { workspace: workspace.to_owned(), terminal: terminal.to_owned(), text }),
                held::Effect::Settled { items, outcome } => {
                    for item in items {
                        let (kind, words, delivered) = match &outcome {
                            Ended::Sent(d) => (Outcome::Fired, format!("Held message sent by you: {}", d.words()), Some(d.clone())),
                            Ended::Discarded => (Outcome::Skipped, "Held message discarded by you".to_owned(), None),
                            Ended::Expired => (Outcome::Expired, format!("Held message expired after {} hours: it was never sent", self.file.settings.held_hours.max(1)), None),
                        };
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
