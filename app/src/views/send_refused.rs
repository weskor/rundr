//! The dialog a person's own send asks when it was **not sent** yet (`requests::send`): what rundr sees, in plain words, and what can be done about it. It is OpenCode's Normal dialog preset
//! (`change::dialog`) like every confirmation: the title is what rundr sees ("Claude Code in herdr-core is asking a question", "This terminal is not a known agent", "herdr-core has no status for this
//! terminal"), the body says that nothing was sent and why, with the text that would have gone, and the footer is Cancel (the button it opens on, so Enter sends nothing and copies nothing),
//! "Send anyway" only where [`gate::options`] allows it for that cause, and the one filled button, "Copy instead".
//!
//! "Send anyway" is for the cases where sending cannot answer anything: herdr-core has no status for the terminal, or it is not a known agent. Where the program asks the person something it is not drawn
//! and the machine would not take it; the core would refuse it as well.

use rundr_automations::explicit::Answer;
use rundr_ui::tokens::ty;
use rundr_automations::gate::{self, Cause};

use rundr_ui::dialog::{self, Spec, cancel, primary};
use crate::views::dialogs::window;
use rundr_ui::dialog::focusable;
use rundr_ui::buttons::ghost_button;
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::style::CODE;
use rune::{El, Tx, col, row, text};

/// The dialog, or nothing when no send asks.
pub fn dialog(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let Some(asked) = &s.sends.asked else { return Vec::new() };
    let Some(send) = s.sends.asked_send() else { return Vec::new() };
    let workspace = s.model.space(&send.space).map(|sp| s.model.space_name(sp, &s.home())).unwrap_or_default();
    let headline = asked.why.cause.headline(&gate::headline_subject(&send.agent.name, &workspace));
    // A title is a short question; where sending anyway is the choice, that is the question, and what rundr sees is the first line of the body.
    let title = if asked.options.anyway { "Send anyway?".to_owned() } else { headline.clone() };
    let mut body = col().key("send-refused-body").w_full().gap(8.0);
    // Where sending anyway is the choice: one sentence of why it is asked, then the text; what rundr saw is the line after it, and how to put it right is the foot's "Why?" tooltip.
    let mut why = None;
    if asked.options.anyway {
        let sentence = match asked.why.cause {
            Cause::Unknown => format!("Rundr can\u{2019}t tell whether {} is at its input line.", send.agent.name),
            _ => "Rundr doesn\u{2019}t know this terminal as an agent, so it can\u{2019}t tell whether it is at an input line.".to_owned(),
        };
        body = body.child(text(sentence).key("send-refused-headline").font(ty::BODY).color(p.muted).wrap().w_full());
        // What rundr saw is in the body, not behind a hover: a person who sends anyway has read it. How to put it right is the tooltip of "Why?".
        body = body.child(text(format!("What rundr saw: {}.", asked.why.words)).key("send-refused-saw").font(ty::BODY).color(p.muted).wrap().w_full());
        let tip = format!("What rundr saw: {}.{}", asked.why.words, asked.why.hint.as_ref().map(|h| format!(" {h}")).unwrap_or_default());
        why = Some(focusable(p, ghost_button(p, "send-refused-why", "Why?").help(tip)));
    } else {
        body = body.child(text(asked.why.cause.detail()).key("send-refused-detail").font(ty::BODY).color(p.muted).wrap().w_full());
        // What rundr saw, where the title does not say it all (a report that never came, a status that is too old); how to put it right is the tooltip of "Why?".
        if matches!(asked.why.cause, Cause::Unknown | Cause::NotAgent | Cause::Retry | Cause::Away) {
            let mut saw = row().key("send-refused-saw-row").w_full().gap(8.0).items_start().child(text(format!("What rundr saw: {}.", asked.why.words)).key("send-refused-saw").font(ty::BODY).color(p.muted).wrap().grow(1.0).shrink().min_w(0.0));
            if let Some(hint) = &asked.why.hint {
                saw = saw.child(focusable(p, ghost_button(p, "send-refused-why", "Why?").help(hint.clone())));
            }
            body = body.child(saw);
        } else if let Some(hint) = &asked.why.hint {
            body = body.child(text(hint.clone()).key("send-refused-hint").font(ty::BODY).color(p.muted).wrap().w_full());
        }
    }
    body = body.child(
        col()
            .key("send-refused-text")
            .w_full()
            .max_h(96.0)
            .padding(8.0).radius(rundr_ui::tokens::radius::SMALL)
            .fill(p.layer2).clip_rounded(rundr_ui::tokens::radius::SMALL)
            .child(text(send.text.clone()).key("send-refused-text-words").font(CODE).color(p.text).wrap().w_full().selectable(true)),
    );
    let mut spec = Spec::new("send-refused", title, DialogSize::Normal, Rundr::send_dismiss).body(body).own_keys().button(focusable(p, cancel(p, "send-refused-cancel", "Cancel", Rundr::send_dismiss)).autofocus());
    if let Some(why) = why {
        spec = spec.lead(why);
    }
    if asked.options.anyway {
        spec = spec.button(focusable(p, ghost_button(p, "send-refused-anyway", "Send anyway").on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.send_answer(Answer::Anyway, tx))));
    }
    if asked.options.copy {
        spec = spec.button(focusable(p, primary(p, "send-refused-copy", "Copy instead", |s: &mut Rundr, tx: &mut Tx| s.send_answer(Answer::Copy, tx))));
    }
    dialog::layer(s, p, window(s), spec)
}
