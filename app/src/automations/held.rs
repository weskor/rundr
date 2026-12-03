//! The messages an automation holds for the person (wait mode), in the window: what the pane's header, the workspace's row, the toast and the Automations page show is read from the engine
//! (`Engine::held`); what the person does with them (Send, Edit, Discard) is [`rundr_automations::engine::Input::Held`]. This file is the small "Edit" dialog's state: the text of what is held, in
//! a field, and Send (everything goes as one message) or Cancel (the messages stay held). Nothing is sent until its own Send.

use rundr_automations::engine::{HeldAction, Input};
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
}

impl Rundr {
    /// "Edit" on the messages held for `address`: the engine marks them as being edited (they are not sent or expired meanwhile), and the dialog opens on their text.
    pub fn held_edit_open(&mut self, workspace: &str, address: &str, _tx: &mut Tx) {
        let now = rundr_feature_automations_ui::autos_now(self);
        self.auto_run(vec![Input::Held { workspace: workspace.to_owned(), terminal: address.to_owned(), now, action: HeldAction::Edit }]);
        let Some(held) = self.automations.as_ref().and_then(|a| a.engine.held_for(address)) else { return };
        let agent = self.live.get(address).and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned();
        let mut field = TextEdit::new(held.text);
        // At the start: the instruction first, the event's data after it.
        field.anchor = 0;
        field.focus = 0;
        field.focused = true;
        self.delivery.held_edit = Some(HeldEdit { workspace: workspace.to_owned(), terminal: address.to_owned(), agent, field });
        self.open_overlay(Overlay::HeldEdit);
    }

    /// The dialog's Send (or Return in its field): what it says is sent in place of what was held, as one message.
    pub fn held_edit_send(&mut self) {
        let Some(edit) = self.delivery.held_edit.take() else { return };
        self.finish_overlay(Kind::HeldEdit);
        let now = rundr_feature_automations_ui::autos_now(self);
        let text = edit.field.text.clone();
        self.auto_run(vec![Input::Held { workspace: edit.workspace.clone(), terminal: edit.terminal.clone(), now, action: HeldAction::EditDone(text) }]);
    }

    /// The dialog was closed any other way (Cancel, Escape, the scrim): the messages stay held, as they were.
    pub fn held_edit_cancel(&mut self) {
        let Some(edit) = self.delivery.held_edit.take() else { return };
        self.cancel_overlay(Kind::HeldEdit);
        let now = rundr_feature_automations_ui::autos_now(self);
        self.auto_run(vec![Input::Held { workspace: edit.workspace, terminal: edit.terminal, now, action: HeldAction::EditCancel }]);
    }
}
