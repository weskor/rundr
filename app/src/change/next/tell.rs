//! The preview of "Send notes to the agent", in OpenCode's dialog language (the rules, the message and the seam it is typed through are `change::tellnotes`
//! and `requests::ask`): a Large dialog with where the text goes in one muted line, the exact text in a `layer2` block in the code's face (what is typed is
//! this and nothing else), how many notes it holds and what it leaves out, an "Include" box for the notes that were sent already, `Cancel` (which the dialog opens
//! on, so Enter types nothing) and the one filled button, named for what it does: "Type into Claude Code", "Choose an agent…" or "Copy".
//! The view behind it is both Changes views': this dialog is the window's.

use super::super::tellnotes::Preview;
use super::dialog::{self, Spec, cancel, primary};
use super::dialogs::{focusable, window};
use crate::requests::ask::{Agent, Choice, choose};
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rune::{El, Tx, col, row, text};
use rune_kit::Checkbox;

const CODE: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).mono().lh(18.0);

/// Where the text goes, as one muted sentence, and the label of the button that sends it.
pub fn target(s: &Rundr, space: &str) -> (String, String) {
    let enter = if s.tell_setting(space).enter { "Then Enter is pressed: the agent acts on it." } else { "No Enter is pressed: you press it." };
    match choose(s.ask_agents(space)) {
        Choice::One(Agent { name, tab_title, .. }) => (format!("Typed into {name}, in the {tab_title} tab. {enter}"), format!("Type into {name}")),
        Choice::Many(agents) => (format!("This space has {} agents: you choose which one next. {enter}", agents.len()), "Choose an agent\u{2026}".to_owned()),
        Choice::Away(agent) => (format!("{} is in another tab, so the text is copied instead.", agent.name), "Copy".to_owned()),
        Choice::None => ("This space runs no agent, so the text is copied instead.".to_owned(), "Copy".to_owned()),
    }
}

/// The dialog for `preview`.
pub fn dialog(s: &Rundr, p: &'static Pal, preview: &Preview) -> Vec<El> {
    let nk = kit(p);
    let draft = preview.draft();
    let (goes, button) = target(s, &preview.space);
    let n = draft.included.len();
    let notes = if n == 1 { "1 note".to_owned() } else { format!("{n} notes") };
    let mut body = col()
        .key("tell-body")
        .w_full()
        .gap(12.0)
        .child(text(goes).font(UI.lh(20.0)).color(p.muted).wrap().key("tell-goes"))
        .child(col().key("tell-text-block").w_full().radius(6.0).fill(p.layer2).padding(12.0).child(text(draft.text.clone()).font(CODE).color(p.text).wrap().selectable(true).key("tell-text")));
    let mut counts = vec![if draft.text.is_empty() { "Nothing to send.".to_owned() } else { format!("{notes} in this message.") }];
    if draft.left > 0 {
        counts.push(format!("{} did not fit in {} characters and stay for another send.", if draft.left == 1 { "1 note".to_owned() } else { format!("{} notes", draft.left) }, super::super::tellnotes::MESSAGE_MAX));
    }
    if draft.skipped > 0 {
        counts.push(format!("{} already sent, left out.", if draft.skipped == 1 { "1 note was".to_owned() } else { format!("{} notes were", draft.skipped) }));
    }
    body = body.child(text(counts.join(" ")).font(UI.lh(20.0)).color(p.muted).wrap().key("tell-counts"));
    let sent = preview.sent_count();
    if sent > 0 {
        let (label, again) = (if sent == 1 { "Include the note already sent".to_owned() } else { format!("Include the {sent} notes already sent") }, preview.again);
        body = body.child(row().key("tell-again").w_full().child(Checkbox::new(again).label(label).on_toggle_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_tell_notes_again(!again)).build(nk).key("tell-again-box")));
    }
    let title = if preview.single { "Send this note to the agent?" } else { "Send notes to the agent?" };
    let mut spec = Spec::new("tell-notes", title, DialogSize::Large, Rundr::change_tell_notes_close)
        .own_keys()
        .body(body.pb(4.0))
        .button(focusable(p, cancel(p, "tell-cancel", "Cancel", Rundr::change_tell_notes_close)).autofocus());
    // With every note left out there is nothing to type: only Cancel.
    if !draft.text.is_empty() {
        spec = spec.button(focusable(p, primary(p, "tell-confirm", &button, |s: &mut Rundr, tx: &mut Tx| s.change_tell_notes_send(tx))));
    }
    dialog::layer(s, p, window(s), spec)
}

/// "Send to agent…" as a ghost for the footers and the notes popover that list the notes: it opens the preview and types nothing (`change.tell_notes`).
pub fn button(p: &Pal) -> El {
    super::frame::ghost_button(p, "tell-notes-button", "Send to agent\u{2026}")
        .on_press(|s: &mut Rundr| {
            if let Err(why) = s.change_tell_notes_open(None) {
                s.toast("Send notes to the agent", why, false, None);
            }
        })
        .help("Preview one message with every note not yet sent to the agent")
}
