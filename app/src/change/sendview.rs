//! Sending a review in the Changes view's language (the rules, the state and the one write to a forge are `change::send` and `rundr_explain::forge::post`,
//! unchanged: this is what each phase looks like). The preview is a Large dialog: the request's title and where it merges, who it is sent as, every comment exactly
//! as it will be posted (its place in the code's face, muted, and its words under it, with a hairline between them and no card round any), the notes that are
//! not sent and why, with an "Include" row where a note that was sent and written to since can go again, and `Cancel` (which the dialog opens on, so Enter sends
//! nothing) and the one filled `Send 5 comments`. A send that goes on is a Normal dialog with its ring and `Cancel` until the last step; one that failed says
//! what happened and what was taken away, with `Open request` where drafts were left, and `Close`.

use rundr_ui::caveat;
use rundr_change::send::{Phase, Sending, comments, notes_as_comments};
use rundr_ui::dialog::{self, Spec, cancel, primary};
use super::dialogs::window;
use rundr_ui::dialog::focusable;
use rundr_ui::buttons::ghost_button;
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_MED};
use rune::{El, Tx, col, row, text};
use rune_kit::{Checkbox, Markdown, MarkdownStyle};
use rundr_explain::forge;
use rundr_explain::forge::post::{Place, PostError, Progress, Why};
use rundr_ui::layout::space;
use rundr_change::send::Ready;
use rune_kit::{Button, ButtonVariant, Kit};
use rundr_explain::model::Note;

const SMALL: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).lh(18.0);
const CODE: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).mono().lh(16.0);
const BODY: rune::TextStyle = rune::TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04);

/// The dialog of the send in `Rundr.send`, in whatever phase it is.
pub fn dialog(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let Some(send) = s.changes.send.as_ref() else { return Vec::new() };
    match &send.phase {
        Phase::Preview => preview(s, p, send),
        Phase::Working { progress, cancel } => working(s, p, send, *progress, cancel.load(std::sync::atomic::Ordering::SeqCst)),
        Phase::Failed(error) => failed(s, p, send, error),
    }
}

fn muted(p: &Pal, words: impl Into<String>) -> El {
    text(words.into()).font(UI.lh(20.0)).color(p.muted).wrap()
}

fn preview(s: &Rundr, p: &'static Pal, send: &Sending) -> Vec<El> {
    let nk = kit(p);
    let plan = &send.plan;
    let count = plan.items.len();
    let who = match &send.login {
        Some(login) => format!("As {login} on {}", plan.host),
        None => format!("As your signed-in account on {}", plan.host),
    };
    let head = col()
        .key("send-head")
        .w_full()
        .gap(2.0)
        .child(text(plan.title.clone()).font(UI_MED).color(p.text).wrap().key("send-title"))
        .child(muted(p, format!("Merges into {}", plan.target_branch)).key("send-target"))
        .child(muted(p, who).key("send-as"));
    let mut list = col().key("send-items").w_full();
    for (n, item) in plan.items.iter().enumerate() {
        let again = send.again.contains(&item.note.id);
        let id = item.note.id.clone();
        let mut top = row().key("send-item-head").w_full().gap(8.0).center_y().child(text(item.label.clone()).font(CODE).color(p.muted).truncate_head().min_w(0.0).key("label"));
        if matches!(item.place, Place::General) {
            top = top.child(text("not on a line").font(SMALL).color(p.muted).single_line().key("general"));
        }
        if item.cut {
            top = top.child(caveat::mark(nk, "caveat-send-cut", "This note is longer than 60 KB and is cut there."));
        }
        top = top.child(row().key("space").grow(1.0).a11y_hidden());
        if again {
            // Sent before and written to since, and included here: a new comment next to the first. Unchecking leaves it out; the count of the button follows.
            top = top.child(Checkbox::new(true).label("Included: posts as a new comment").on_toggle_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_send_again(&id, false)).build(nk).key(format!("send-leave-{n}")));
        }
        // The comment as the forge draws it: Markdown (a code span is code, not backticks), with no link that could be pressed from here.
        let rendered = Markdown::new(item.body.clone()).style(MarkdownStyle::from_kit(nk).body_font(BODY).code_block_font(SMALL)).autolink(false).selectable(true).build(nk).key("body");
        let one = col().key(format!("send-item-{n}")).w_full().py(12.0).gap(4.0).label(format!("{}: {}", item.label, item.body)).child(top).child(col().key("body-block").w_full().child(rendered));
        if n > 0 {
            list = list.child(opencode_ui::popover::divider(p, &format!("send-rule-{n}")));
        }
        list = list.child(one);
    }
    let mut body = col().key("send-body").w_full().gap(12.0).child(head).child(list);
    if !plan.unsent.is_empty() || plan.already_sent > 0 {
        let mut section = col().key("send-unsent").w_full().gap(8.0).child(text(format!("Not sent ({})", plan.unsent.len())).font(UI_MED).color(p.text).key("send-unsent-head"));
        for (n, u) in plan.unsent.iter().enumerate() {
            let id = u.note.id.clone();
            let mut r = col().key(format!("send-unsent-{n}")).w_full().gap(4.0).label(format!("Not sent, {}: {}", u.label, u.reason)).child(
                col().key("words").w_full().min_w(0.0).child(text(u.label.clone()).font(CODE).color(p.muted).truncate_head().key("label")).child(muted(p, u.reason.clone()).key("reason")),
            );
            if u.why == Why::Edited {
                // The "Include" row: a note that was sent and written to since goes again, as a new comment.
                r = r.child(Checkbox::new(false).label(format!("Include {} as a new comment", u.label)).on_toggle_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_send_again(&id, true)).build(nk).key(format!("send-again-{n}")).self_start());
            }
            section = section.child(r);
        }
        if plan.already_sent > 0 {
            section = section.child(muted(p, format!("{} already sent, left out.", if plan.already_sent == 1 { "1 note was".to_owned() } else { format!("{} notes were", plan.already_sent) })).key("send-already"));
        }
        body = body.child(opencode_ui::popover::divider(p, "send-unsent-rule")).child(section);
    }
    let spec = Spec::new("send-review", format!("Send {} to {}?", notes_as_comments(count), plan.reference()), DialogSize::Large, Rundr::change_send_dismiss)
        .own_keys()
        .body(body.pb(4.0))
        .button(focusable(p, cancel(p, "send-cancel", "Cancel", Rundr::change_send_cancel)).autofocus())
        .button(focusable(p, primary(p, "send-confirm", &format!("Send {}", comments(count)), |s: &mut Rundr, _tx: &mut Tx| s.change_send_confirm())));
    dialog::layer(s, p, window(s), spec)
}

fn working(s: &Rundr, p: &'static Pal, send: &Sending, progress: Progress, cancelling: bool) -> Vec<El> {
    let plan = &send.plan;
    let words = if cancelling { "Stopping, and taking away what was made\u{2026}".to_owned() } else { progress_words(progress) };
    let status = opencode_ui::widgets::status_row(p, "send-progress", &words);
    let note = if progress == Progress::Publishing { "The comments are made; this is the last step, and it cannot be cancelled." } else { "Nothing is visible to anyone until the last step." };
    let mut spec = Spec::new("send-review-progress", format!("Sending {} to {}", notes_as_comments(plan.items.len()), plan.reference()), DialogSize::Normal, Rundr::change_send_dismiss)
        .own_keys()
        .body(col().key("send-body").w_full().gap(8.0).child(status).child(muted(p, note).key("send-note")));
    if progress != Progress::Publishing && !cancelling {
        spec = spec.button(focusable(p, cancel(p, "send-cancel", "Cancel", Rundr::change_send_cancel)));
    }
    dialog::layer(s, p, window(s), spec)
}

fn failed(s: &Rundr, p: &'static Pal, send: &Sending, error: &PostError) -> Vec<El> {
    let plan = &send.plan;
    let url = forge::safe_url(&plan.url, &plan.host).map(str::to_owned);
    let mut spec = Spec::new("send-review-failed", error.title(), DialogSize::Normal, Rundr::change_send_dismiss).own_keys().body(text(error.explain()).font(UI.lh(20.0)).color(p.text).wrap().selectable(true).key("send-failure"));
    if let Some(url) = url.filter(|_| error.drafts_left() > 0) {
        spec = spec.lead(focusable(p, ghost_button(p, "send-open", "Open request").on_press(move |_s: &mut Rundr| crate::hosts::overview::open_url(&url))));
    }
    spec = spec.button(focusable(p, cancel(p, "send-cancel", "Close", Rundr::change_send_cancel)).autofocus());
    dialog::layer(s, p, window(s), spec)
}

pub const BUTTON: &str = "send-review-button";

pub const CAVEAT: &str = "caveat-send";

/// "Sent 2h ago", and " · edited since" after it where the note was written to after it went: what the note's row and the notes list say of a sent note.
pub fn sent_words(note: &Note, now_ms: u64) -> Option<String> {
    let mark = note.posted.as_ref()?;
    let then = forge::parse_time(&mark.at)?;
    Some(format!("Sent {}{}", rundr_change::safe::ago(now_ms, then), if note.edited_since_posted() { " \u{b7} edited since" } else { "" }))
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
            group = group.child(rundr_ui::caveat::mark(k, CAVEAT, why));
        }
        Ready::No(why) => group = group.child(rundr_ui::caveat::mark(k, CAVEAT, why.clone())),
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
