//! The person's queue for one agent, in the window: what the pane's strip and the Changes list show ("2 queued for Claude Code") opens as one small dialog that lists the messages in the order they go,
//! each with Edit, Send now, Remove and its place (Alt+Up and Alt+Down move it). The queue itself is the engine's held store ([`rundr_automations::held`]): this file only reads it and asks the engine for
//! what the person chose ([`HeldAction`]); nothing here types anything, and nothing is sent until the agent is idle or the person says Send now.

use rundr_automations::engine::HeldAction;
use rundr_automations::held::Item;
use rune::Tx;

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};

/// The open dialog: whose queue, and which message has the keyboard (an index into [`Rundr::queue_items`]).
pub struct QueueDialog {
    pub workspace: String,
    pub terminal: String,
    pub agent: String,
    pub active: usize,
}

/// What the person chose for one queued message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAct {
    SendNow,
    Remove,
    Up,
    Down,
}

impl Rundr {
    /// "Show" on a queue strip: the dialog opens on the messages queued for `terminal`.
    pub fn queue_open(&mut self, workspace: &str, terminal: &str, _tx: &mut Tx) {
        let agent = self.live.get(terminal).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned();
        self.delivery.queue = Some(QueueDialog { workspace: workspace.to_owned(), terminal: terminal.to_owned(), agent, active: 0 });
        self.open_overlay(Overlay::Queue);
    }

    /// The messages the person queued for the dialog's agent, in the order they go (read from the engine each time).
    pub fn queue_items(&self) -> Vec<Item> {
        let Some(q) = &self.delivery.queue else { return Vec::new() };
        let held = self.automations.as_ref().and_then(|a| a.client.queued_for(&q.terminal));
        held.map(|h| h.items).unwrap_or_default()
    }

    /// The dialog's close: nothing changed.
    pub fn queue_close(&mut self) {
        if self.delivery.queue.take().is_some() {
            self.cancel_overlay(Kind::Queue);
        }
    }

    /// The keyboard moves to message `n` (kept within the list).
    pub fn queue_select(&mut self, n: usize) {
        let last = self.queue_items().len().saturating_sub(1);
        if let Some(q) = self.delivery.queue.as_mut() {
            q.active = n.min(last);
        }
    }

    /// What the person chose for the message at `n`: asked of the engine. A move follows the message with the keyboard.
    pub fn queue_do(&mut self, n: usize, act: QueueAct, tx: &mut Tx) {
        let items = self.queue_items();
        let Some(item) = items.get(n) else { return };
        let (uid, only) = (item.uid.clone(), items.len() == 1);
        let action = match act {
            QueueAct::SendNow => HeldAction::SendOne(uid),
            QueueAct::Remove => HeldAction::Remove(uid),
            QueueAct::Up => HeldAction::Move(uid, true),
            QueueAct::Down => HeldAction::Move(uid, false),
        };
        let Some((workspace, terminal)) = self.delivery.queue.as_ref().map(|q| (q.workspace.clone(), q.terminal.clone())) else { return };
        // Asked of the engine off the UI thread; the keyboard follows the message at once, and a refusal is said in the dialog.
        self.held_command(rundr_feature_automations_ui::calls::keys::held(&terminal), &workspace, &terminal, action);
        let moved = match act {
            QueueAct::Up => n.saturating_sub(1),
            QueueAct::Down => n + 1,
            QueueAct::SendNow | QueueAct::Remove => n,
        };
        self.queue_select(moved);
        // The engine's copy shows the change at the next look: the last message sent or removed is the end of the queue.
        if only && act != QueueAct::Up && act != QueueAct::Down {
            // The strip's Show, where a cancelled dialog hands the keyboard back, goes with the queue: the dialog is done, and the keyboard goes back to the terminal.
            self.delivery.queue = None;
            self.finish_overlay(Kind::Queue);
            self.keyboard_back(tx);
        }
    }

    /// "Edit" on the message at `n`: the dialog that edits held messages opens on this one only; Save puts the text back in its place.
    pub fn queue_edit(&mut self, n: usize, tx: &mut Tx) {
        let items = self.queue_items();
        let Some(item) = items.get(n).cloned() else { return };
        let Some((workspace, terminal)) = self.delivery.queue.as_ref().map(|q| (q.workspace.clone(), q.terminal.clone())) else { return };
        self.delivery.queue = None;
        self.finish_overlay(Kind::Queue);
        self.held_edit_open_one(&workspace, &terminal, &item, tx);
    }
}
