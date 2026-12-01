//! What sending a review looks like (the rules are `send`): the "Send review…" button of the closing summary and the notes list, and the "Sent" words of a note
//! that went. The dialogs of a send (the preview, one that is going on, one that failed) are `change::next::send`'s, in OpenCode's presets.

use super::layout::space;
use super::overview;
use super::send::{Ready, comments};
use crate::state::Rundr;
use rune::{El, Tx, row};
use rune_kit::{Button, ButtonVariant, Kit};
use rundr_explain::forge::post::Progress;
use rundr_explain::forge;
use rundr_explain::model::Note;

pub const BUTTON: &str = "send-review-button";
pub const CAVEAT: &str = "caveat-send";

/// "Sent 2h ago", and " · edited since" after it where the note was written to after it went: what the note's row and the notes list say of a sent note.
pub fn sent_words(note: &Note, now_ms: u64) -> Option<String> {
    let mark = note.posted.as_ref()?;
    let then = forge::parse_time(&mark.at)?;
    Some(format!("Sent {}{}", overview::ago(now_ms, then), if note.edited_since_posted() { " \u{b7} edited since" } else { "" }))
}

/// The "Send review…" button of a panel's footer, with what is wrong beside it when it is off: nothing at all while the setting is off. "Refresh first"
/// where the request has moved on (or this view does not have its head).
pub fn button(s: &Rundr, k: &Kit, space: &str) -> Option<El> {
    let ready = s.send_ready(space)?;
    let (label, enabled) = match &ready {
        Ready::Go(_) => ("Send review\u{2026}", true),
        Ready::Refresh => ("Refresh first", true),
        Ready::No(_) => ("Send review\u{2026}", false),
    };
    let press = Button::new(label).variant(ButtonVariant::Neutral).disabled(!enabled);
    let press = match &ready {
        Ready::Refresh => press.on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_send_refresh(tx)),
        _ => press.on_press(|s: &mut Rundr| {
            if let Err(why) = s.change_send_open() {
                s.toast("Send review", why, false, None);
            }
        }),
    };
    let mut button = press.build(k).key(BUTTON);
    let mut group = row().key("send-review-group").items_center().gap(space::SM);
    match &ready {
        Ready::Go(n) => button = button.help(format!("Preview {} to send as one review", comments(*n))),
        Ready::Refresh => {
            let why = "The request is not at the commit you read, so nothing can be placed on it. Refresh, then send.";
            button = button.help(why);
            group = group.child(super::caveat::mark(k, CAVEAT, why));
        }
        Ready::No(why) => group = group.child(super::caveat::mark(k, CAVEAT, why.clone())),
    }
    Some(group.child(button))
}

/// The progress words of a send that is going on.
pub fn progress_words(progress: Progress) -> String {
    match progress {
        Progress::Checking => "Checking the request\u{2026}".to_owned(),
        Progress::Creating { n, of } => format!("Creating comment {n} of {of}\u{2026}"),
        Progress::Publishing => "Publishing the review\u{2026}".to_owned(),
    }
}
