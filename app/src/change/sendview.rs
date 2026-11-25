//! What sending a review looks like (the rules are `send`): the "Send review…" button of the closing summary and the notes list, the preview dialog, the
//! dialog of a send that is going on, the dialog of one that failed, and the "Sent" words of a note that went. Kit tokens only; the kit's `Dialog`, `Button`
//! and `Spinner`; nothing has a colour of its own.
//!
//! **The preview** (`send-review`): the title "Send 5 comments to !565?", the request's title and where it merges, "As <login> on <host>", every comment exactly
//! as it will be posted (`send-item-<n>`: where it goes, `label`, and its text in a readable block, `body`, in the interface's own type: no monospace), the
//! notes that are not sent and why (`send-unsent-<n>`, with "Send again" where a note was sent before and written to since), and two buttons: "Cancel" (keyed
//! `send-cancel`, focused when the dialog opens, so Enter sends nothing) and the primary "Send 5 comments" (`send-confirm`, the screen's one accent). Tab
//! moves between them as it does between any two buttons.

use super::overview;
use super::send::{Phase, Ready, Sending, comments, notes_as_comments};
use crate::state::Rundr;
use rune::{El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit, Markdown, Spinner};
use rundr_explain::forge::post::{Place, PostError, Progress, Why};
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
    let mut group = row().key("send-review-group").items_center().gap(8.0);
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

/// One kit dialog per phase, each under a key of its own, so that each opens as a dialog does: with its autofocus (Cancel in the preview, Close after a
/// failure) and not with the focus the phase before it left.
fn dialog(key: &'static str, title: String) -> Dialog {
    Dialog::new(key, title).width(620.0).open(true).on_close(|s: &mut Rundr| s.change_send_dismiss())
}

/// The dialog of the send in `Rundr.send`, in whatever phase it is.
pub fn build(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let Some(send) = s.send.as_ref() else { return };
    match &send.phase {
        Phase::Preview => preview(k, send, layer),
        Phase::Working { progress, cancel } => working(k, send, *progress, cancel.load(std::sync::atomic::Ordering::SeqCst), layer),
        Phase::Failed(error) => failed(k, send, error, layer),
    }
}

fn muted(k: &Kit, words: impl Into<String>) -> El {
    text(words.into()).font(k.ty.small).color(k.c.text_muted).wrap()
}

fn preview(k: &Kit, send: &Sending, layer: &mut Vec<El>) {
    let c = &k.c;
    let plan = &send.plan;
    let count = plan.items.len();
    let who = match &send.login {
        Some(login) => format!("As {login} on {}", plan.host),
        None => format!("As your signed-in account on {}", plan.host),
    };
    let head = col()
        .key("send-head")
        .w_full()
        .gap(4.0)
        .child(text(plan.title.clone()).font(k.ty.ui_medium).color(c.text_base).wrap().key("send-title"))
        .child(muted(k, format!("Merges into {}", plan.target_branch)).key("send-target"))
        .child(muted(k, who).key("send-as"));
    let items: Vec<El> = plan
        .items
        .iter()
        .enumerate()
        .map(|(n, item)| {
            let again = send.again.contains(&item.note.id);
            let id = item.note.id.clone();
            let mut top = row().key("send-item-head").w_full().gap(8.0).items_center().child(text(item.label.clone()).font(k.ty.small_medium).color(c.text_base).truncate_head().min_w(0.0).key("label"));
            if matches!(item.place, Place::General) {
                top = top.child(text("not on a line").font(k.ty.small).color(c.text_faint).single_line().key("general"));
            }
            if again {
                // Sent before and written to since, and included here: a new comment next to the first. Unchecking leaves it out; the count of the button follows.
                top = top.child(Checkbox::new(true).label("Included: posts as a new comment").on_toggle_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_send_again(&id, false)).build(k).key(format!("send-leave-{n}")));
            }
            if item.cut {
                top = top.child(super::caveat::mark(k, "caveat-send-cut", "This note is longer than 60 KB and is cut there."));
            }
            top = top.child(row().key("space").grow(1.0).a11y_hidden());
            // The comment as the forge draws it: Markdown (a code span is code, not backticks), with no link that could be pressed from here.
            let rendered = Markdown::new(item.body.clone()).autolink(false).selectable(true).build(k).key("body");
            let block = col().key("body-block").w_full().px(10.0).py(8.0).radius(k.radius.md).fill(c.layer_02).child(rendered);
            col().key(format!("send-item-{n}")).w_full().gap(4.0).label(format!("{}: {}", item.label, item.body)).child(top).child(block)
        })
        .collect();
    let list = col().key("send-items").w_full().gap(12.0).max_h(420.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(items);
    let mut body = col().key("send-body").w_full().px(16.0).pb(16.0).gap(12.0).child(head).child(list);
    if !plan.unsent.is_empty() || plan.already_sent > 0 {
        let mut rows: Vec<El> = Vec::new();
        for (n, u) in plan.unsent.iter().enumerate() {
            let id = u.note.id.clone();
            let mut r = row().key(format!("send-unsent-{n}")).w_full().gap(8.0).items_start().label(format!("Not sent, {}: {}", u.label, u.reason));
            r = r.child(
                col()
                    .key("words")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text(u.label.clone()).font(k.ty.small_medium).color(c.text_base).truncate_head().key("label"))
                    .child(muted(k, u.reason.clone()).key("reason")),
            );
            if u.why == Why::Edited {
                r = r.child(Checkbox::new(false).label("Include: posts it as a new comment").on_toggle_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_send_again(&id, true)).build(k).key(format!("send-again-{n}")));
            }
            rows.push(r);
        }
        let mut section = col().key("send-unsent").w_full().gap(8.0).child(text(format!("Not sent ({})", plan.unsent.len())).font(k.ty.small_medium).color(c.text_faint).key("send-unsent-head"));
        section = section.children(rows);
        if plan.already_sent > 0 {
            section = section.child(muted(k, format!("{} already sent, left out.", if plan.already_sent == 1 { "1 note was".to_owned() } else { format!("{} notes were", plan.already_sent) })).key("send-already"));
        }
        body = body.child(el().key("rule").w_full().h(1.0).fill(c.border_weak).a11y_hidden()).child(col().key("send-unsent-box").w_full().max_h(180.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(section));
    }
    let cancel = Button::new("Cancel").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.change_send_cancel()).build(k).key("send-cancel").autofocus();
    let send = Button::new(format!("Send {}", comments(count))).variant(ButtonVariant::Contrast).on_press(|s: &mut Rundr| s.change_send_confirm()).build(k).key("send-confirm");
    body = body.child(row().key("send-buttons").w_full().gap(8.0).justify_end().child(cancel).child(send));
    dialog("send-review", format!("Send {} to {}?", notes_as_comments(count), plan.reference())).fit().child(body).build(k, layer);
}

/// The progress words of a send that is going on.
pub fn progress_words(progress: Progress) -> String {
    match progress {
        Progress::Checking => "Checking the request\u{2026}".to_owned(),
        Progress::Creating { n, of } => format!("Creating comment {n} of {of}\u{2026}"),
        Progress::Publishing => "Publishing the review\u{2026}".to_owned(),
    }
}

fn working(k: &Kit, send: &Sending, progress: Progress, cancelling: bool, layer: &mut Vec<El>) {
    let c = &k.c;
    let plan = &send.plan;
    let words = if cancelling { "Stopping, and taking away what was made\u{2026}".to_owned() } else { progress_words(progress) };
    let status = row().key("send-progress").w_full().gap(10.0).items_center().child(Spinner::new().size(14.0).color(c.icon_accent).build(k)).child(text(words).font(k.ty.ui).color(c.text_base).wrap().key("send-progress-text"));
    let note = if progress == Progress::Publishing { "The comments are made; this is the last step, and it cannot be cancelled." } else { "Nothing is visible to anyone until the last step." };
    let mut buttons = row().key("send-buttons").w_full().gap(8.0).justify_end();
    if progress != Progress::Publishing && !cancelling {
        buttons = buttons.child(Button::new("Cancel").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.change_send_cancel()).build(k).key("send-cancel"));
    }
    let body = col().key("send-body").w_full().px(16.0).pb(16.0).gap(12.0).child(status).child(muted(k, note).key("send-note")).child(buttons);
    dialog("send-review-progress", format!("Sending {} to {}", notes_as_comments(plan.items.len()), plan.reference())).fit().child(body).build(k, layer);
}

fn failed(k: &Kit, send: &Sending, error: &PostError, layer: &mut Vec<El>) {
    let plan = &send.plan;
    let url = forge::safe_url(&plan.url, &plan.host).map(str::to_owned);
    let mut buttons = row().key("send-buttons").w_full().gap(8.0).justify_end();
    if let Some(url) = url.filter(|_| error.drafts_left() > 0) {
        buttons = buttons.child(Button::new("Open request").variant(ButtonVariant::Neutral).on_press(move |_s: &mut Rundr| super::overview::open_url(&url)).build(k).key("send-open"));
    }
    buttons = buttons.child(Button::new("Close").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.change_send_cancel()).build(k).key("send-cancel").autofocus());
    let body = col()
        .key("send-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(text(error.explain()).font(k.ty.ui).color(k.c.text_base).wrap().selectable(true).key("send-failure"))
        .child(buttons);
    dialog("send-review-failed", error.title()).fit().child(body).build(k, layer);
}
