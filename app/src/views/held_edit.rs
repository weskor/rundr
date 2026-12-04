//! The small dialog that edits the messages an automation holds for an agent before they are sent (`crate::automations::held`): OpenCode's Normal dialog preset like every confirmation: a field with the
//! text (what is sent is this and nothing else, as one plain line), what Send does under it, Cancel (the messages stay held) and the one filled button, "Send".

use opencode_ui::dialog::DialogSize;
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
    let body = col().key("held-edit-body").w_full().gap(8.0).child(input).child(text(if one { "Nothing was typed: Save keeps this message in the queue, in its place, as one line (line breaks become spaces). It is sent when the agent is idle." } else { "Nothing was typed: Send puts this in the agent\u{2019}s terminal as one line (line breaks become spaces) and presses Enter. Cancel keeps the message held." }.to_owned()).font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.faint).wrap().w_full().key("held-edit-hint"));
    let spec = Spec::new("held-edit", title, DialogSize::Normal, |s: &mut Rundr| s.held_edit_cancel())
        .body(body)
        .own_keys()
        .button(focusable(p, cancel(p, "held-edit-cancel", "Cancel", |s: &mut Rundr| s.held_edit_cancel())))
        .button(focusable(p, primary(p, "held-edit-send", if one { "Save" } else { "Send" }, |s: &mut Rundr, _tx: &mut Tx| s.held_edit_send())));
    dialog::layer(s, p, window(s), spec)
}
