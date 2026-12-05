//! The small dialog that edits the messages an automation holds for an agent before they are sent (`crate::automations::held`): OpenCode's Normal dialog preset like every confirmation: a field with the
//! text (what is sent is this and nothing else, as one plain line), what Send does under it, Cancel (the messages stay held) and the one filled button, "Send".

use opencode_ui::dialog::DialogSize;
use rundr_ui::tokens::ty;
use opencode_ui::palette::{Pal, kit};
use rune::{El, Tx, col, text};
use rune_kit::TextArea;
use rundr_ui::dialog::{self, Spec, cancel, focusable, primary};

use crate::views::dialogs::window;
use crate::state::Rundr;

/// The dialog, or nothing when no edit is open.
pub fn dialog(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let Some(edit) = &s.delivery.held_edit else { return Vec::new() };
    let one = edit.only.is_some();
    let title = if one { format!("Edit the queued message for {}", edit.agent) } else { format!("Edit the message for {}", edit.agent) };
    let input = TextArea::new(&edit.field)
        .placeholder("The message")
        .label(title.clone())
        .width(None)
        .auto_grow(4, 10)
        .on_edit(|s: &mut Rundr| &mut s.delivery.held_edit.as_mut().expect("the dialog is open").field)
        .build(kit(p))
        .key("held-edit-input");
    let dim = rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1);
    let body = col().key("held-edit-body").w_full().gap(8.0).child(input).child(text(if one { "Nothing is sent yet. Save keeps it in the queue as one line; it goes when the agent is idle." } else { "Nothing is sent yet. Send hands it over as one line; Cancel keeps it held." }.to_owned()).font(ty::NOTE).color(dim).wrap().w_full().key("held-edit-hint"));
    // The event's data after the instruction is the forge's and untrusted: shown as it is, in mono, not editable, and sent back after the instruction.
    let body = if edit.data.trim().is_empty() {
        body
    } else {
        let on = rundr_ui::tokens::On::Surface(rundr_ui::tokens::Surface::Layer2, rundr_ui::tokens::Ground::Layer1);
        let shown = rundr_ui::tokens::colors(p.dark).dim(on);
        body.child(col().key("held-edit-data").w_full().gap(4.0).child(text("Event data (untrusted, sent as is)").font(ty::COUNT).color(dim)).child(col().w_full().px(10.0).py(8.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer2).child(text(rundr_automations::prompt::read_block(&edit.data)).font(ty::MONO).color(shown).wrap_anywhere().selectable(true).w_full().key("held-edit-data-text"))))
    };
    // Send waits for the engine's answer: the button is disabled while it is out, and the dialog says why when the engine would not take it (Send again is "Try again").
    let key = rundr_feature_automations_ui::calls::keys::held_send(&edit.terminal);
    let sending = s.autos.calls.is_pending(&key);
    let body = match s.autos.calls.failure(&key) {
        Some(why) => body.child(text(format!("Not sent: {why}")).font(ty::NOTE).color(rundr_ui::tokens::colors(p.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)).wrap().w_full().key("held-edit-not-sent")),
        None => body,
    };
    let spec = Spec::new("held-edit", title, DialogSize::Normal, |s: &mut Rundr| s.held_edit_cancel())
        .body(body)
        .own_keys()
        .button(focusable(p, cancel(p, "held-edit-cancel", "Cancel", |s: &mut Rundr| s.held_edit_cancel())))
        .button(focusable(p, primary(p, "held-edit-send", if sending { "Sending\u{2026}" } else if one { "Save" } else { "Send" }, |s: &mut Rundr, _tx: &mut Tx| s.held_edit_send())));
    dialog::layer(s, p, window(s), spec)
}
