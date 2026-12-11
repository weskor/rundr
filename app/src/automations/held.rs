//! The messages an automation holds for the person (Hold for me), in the window: what the pane's header, the workspace's row, the toast and the Automations page show is read from the engine
//! (`Engine::held`); what the person does with them (Send, Edit, Discard) is [`rundr_automations::engine::Input::Held`]. This file is the small "Edit" dialog's state: the text of what is held, in
//! a field, and Send (everything goes as one message) or Cancel (the messages stay held). Nothing is sent until its own Send.

use rundr_automations::engine::{Command, HeldAction};
use rundr_feature_automations_ui::calls;
use rune::{TextEdit, Tx};

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};

/// The open "Edit" dialog: whose messages, and the field with their text.
pub struct HeldEdit {
    pub workspace: String,
    pub terminal: String,
    /// The program's name, for the title.
    pub agent: String,
    pub field: TextEdit,
    /// The event's data block that follows the instruction, with the blanks before it: the forge's and untrusted, so not editable; it is put back after the field's text when this is sent.
    pub data: String,
    /// One queued message (its `uid`) is edited: what comes back replaces it, and it stays queued. None: the messages an automation holds, joined, and what comes back is sent.
    pub only: Option<String>,
}

impl Rundr {
    /// "Edit" on the messages held for `address`: the engine is asked to mark them as being edited (they are not sent or expired meanwhile); the dialog opens on their text when it says yes.
    pub fn held_edit_open(&mut self, workspace: &str, address: &str, asked: Option<&str>, _tx: &mut Tx) {
        self.delivery.opening_edit = Some((workspace.to_owned(), address.to_owned(), None));
        let action = asked.map_or(HeldAction::Edit, |a| HeldAction::EditAsked(a.to_owned()));
        self.held_command(calls::keys::held_edit(address), workspace, address, action);
    }

    /// "Edit" on one queued message: the engine is asked to mark it as being edited (it is not sent meanwhile); the dialog opens on its text when it says yes.
    pub fn held_edit_open_one(&mut self, workspace: &str, address: &str, item: &rundr_automations::held::Item, _tx: &mut Tx) {
        self.delivery.opening_edit = Some((workspace.to_owned(), address.to_owned(), Some(item.clone())));
        self.held_command(calls::keys::held_edit(address), workspace, address, HeldAction::EditOne(item.uid.clone()));
    }

    fn held_edit_opened(&mut self) {
        let Some((workspace, address, one)) = self.delivery.opening_edit.take() else { return };
        // A dialog already open keeps what was typed in it: a second Edit changes nothing.
        if self.delivery.held_edit.is_some() { return; }
        let agent = self.live.get(&address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned();
        // At the start: the instruction first, the event's data after it.
        let (text, only) = match one {
            Some(item) => (item.text.clone(), Some(item.uid.clone())),
            None => match self.automations.as_ref().and_then(|a| a.client.held_for(&address)) {
                Some(held) => (held.text, None),
                None => return,
            },
        };
        // The instruction is what is edited; the event's data after it is shown beside it, as it is, and goes back after the edited text.
        let (text, data) = match rundr_automations::prompt::split_one_block(&text) {
            Some(end) => (text[..end].to_owned(), text[end..].to_owned()),
            None => (text, String::new()),
        };
        let mut field = TextEdit::new(text);
        field.anchor = 0;
        field.focus = 0;
        field.focused = true;
        self.delivery.held_edit = Some(HeldEdit { workspace, terminal: address, agent, field, data, only });
        self.open_overlay(Overlay::HeldEdit);
    }

    /// The dialog's Send (or Return in its field): the engine is asked to send what it says in place of what was held, as one message; the dialog closes when it says yes, and says why when it will not.
    pub fn held_edit_send(&mut self) {
        let Some(edit) = self.delivery.held_edit.as_ref() else { return };
        // An instruction emptied (or only spaces) sends nothing: the engine's rule for an emptied dialog ("the messages stay held") sees an empty text, never the event's data block alone.
        let text = if rundr_automations::deliver::typed_text(&edit.field.text).is_empty() { String::new() } else { format!("{}{}", edit.field.text, edit.data) };
        let (workspace, terminal) = (edit.workspace.clone(), edit.terminal.clone());
        self.held_command(calls::keys::held_send(&terminal), &workspace, &terminal, HeldAction::EditDone(text));
    }

    /// The dialog was closed any other way (Cancel, Escape, the scrim): the messages stay held, as they were; the engine is asked to put them back.
    pub fn held_edit_cancel(&mut self) {
        let Some(edit) = self.delivery.held_edit.take() else { return };
        self.cancel_overlay(Kind::HeldEdit);
        self.held_command(calls::keys::held_cancel(&edit.terminal), &edit.workspace, &edit.terminal, HeldAction::EditCancel);
    }

    /// What the person did with the messages held for a terminal, asked of the engine **off the UI thread** ([`rundr_feature_automations_ui::autos_send`]).
    pub(super) fn held_command(&mut self, key: String, workspace: &str, terminal: &str, action: HeldAction) {
        rundr_feature_automations_ui::autos_send(self, key, Command::Held { workspace: workspace.to_owned(), terminal: terminal.to_owned(), action });
    }

    /// The engine's answer to a command the window sent for itself (the page's own are `autos_answered`'s): what a yes opens, closes or says, and what a refusal does.
    pub(crate) fn engine_answered_here(&mut self, key: &str, result: Result<(), String>, tx: &mut Tx) {
        let kind = key.split_once(':').map_or(key, |(kind, _)| kind);
        match (kind, result) {
            ("held-edit", Ok(())) => self.held_edit_opened(),
            ("held-edit", Err(why)) => {
                self.delivery.opening_edit = None;
                self.autos.calls.dismiss(key);
                self.toast("Automations", why, true, None);
            }
            ("held-send", Ok(())) => {
                if self.delivery.held_edit.take().is_some() {
                    self.finish_overlay(Kind::HeldEdit);
                    // The Edit button the dialog came from is gone with the message: the keyboard goes back to the terminal, not to the strip's neighbour.
                    self.keyboard_to_terminal(tx);
                }
            }
            ("held-cancel", Err(why)) => {
                self.autos.calls.dismiss(key);
                self.toast("Automations", why, true, None);
            }
            ("queue", result) => self.queued_to_agent_answered(key, result, tx),
            ("show-answer" | "show-clear", result) => rundr_feature_agent_panel::answered(self, key, result),
            _ => {}
        }
    }
}
