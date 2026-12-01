//! The three cards that hang under a line in the `next` diff, OpenCode's way: a flat `layer1` fill with 6 pt corners, 12 in from each side and 8 from the
//! top and bottom of its slot, no outline and no rule; 13/440 text on 20, the author in the medium weight, times and counts faint.
//!
//! - the composer: a borderless text area of three lines, then `Ask agent` and `Cancel` as ghost buttons and `Add note` as the one filled 24 pt button
//!   (the key that adds it, and the one that cancels, are in their tooltips, not under the field);
//! - a saved note: its place (`parse.rs:41–43`) faint, its words;
//! - a thread of the request's discussion: who and how long ago, the first note as Markdown, "N replies" as a quiet text button; a resolved one folds to one 24 pt line.
//!
//! The cursor on a card is shown the way it is on a line: a 2 pt accent bar at its left edge and the `layer2` fill.

use super::super::discuss::{Entry, fold_words, replies_words};
use super::super::keys::Act;
use super::super::note::Target;
use super::super::overview;
use super::super::rows::Row;
use super::super::view::{COMPOSE_INPUT, leaves_keys, row_key};
use super::super::{ChangeView, layout::CARD_MEASURE};
use crate::state::Rundr;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Color, El, Key, KeyEvent, Tx, col, el, row, text};
use rune_kit::{Markdown, MarkdownStyle, TextArea};
use rundr_explain::forge::Note;

/// The platform's chord that adds a note, as its tooltip says it.
const ADD_CHORD: &str = if cfg!(target_os = "macos") { "\u{2318}\u{21a9}" } else { "Ctrl+Enter" };
/// The small text OpenCode sets under and beside a card's words.
const SMALL: rune::TextStyle = rune::TextStyle::new(11.0, 440.0).lh(16.0);
/// The body: 13 on 20.
const BODY: rune::TextStyle = rune::TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04);

/// The card for `row` (a saved note, a thread or the composer) of the view `v`.
pub fn card(s: &Rundr, v: &ChangeView, p: &Pal, at: Row) -> El {
    let here = v.row(v.cursor) == Some(at);
    match at {
        Row::Compose { .. } => compose(s, v, p, at),
        Row::Saved { n, .. } => saved(v, p, at, n as usize, here),
        Row::Thread { t, .. } => thread(v, p, at, t as usize, here),
        _ => col(),
    }
}

/// The card's frame: `layer1`, 6 pt corners, at most 640 wide, the cursor's mark on it.
fn frame(p: &Pal, at: Row, here: bool) -> El {
    let c = col().key(row_key(at)).w_full().max_w(CARD_MEASURE).radius(6.0).fill(if here { p.layer2 } else { p.layer1 }).px(12.0).py(8.0).gap(8.0);
    if here { c.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden()) } else { c }
}

fn ghost(p: &Pal, key: &'static str, label: &str, tip: String) -> El {
    let b = row().key(key).h(24.0).px(8.0).radius(4.0).center().hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT).role("button").label(label.to_owned()).help(tip).child(text(label.to_owned()).font(UI_MED).color(p.muted));
    leaves_keys(b)
}

/// The composer under the line, or the selection's last line, that the note is written on.
fn compose(s: &Rundr, v: &ChangeView, p: &Pal, at: Row) -> El {
    let nk = kit(p);
    let what = match v.compose.map(|c| c.target) {
        Some(Target::Lines { start, end, .. }) if end > start => format!("Note on {} lines", end - start + 1),
        Some(Target::Lines { .. }) => "Note on the line".to_owned(),
        _ => "Note on the hunk".to_owned(),
    };
    let editing = v.compose.is_some_and(|c| c.existing.is_some());
    let input = TextArea::new(&s.change_note_edit)
        .placeholder("Add a note\u{2026}")
        .label(what.clone())
        .width(None)
        .plain()
        .auto_grow(3, 8)
        .on_edit(|s: &mut Rundr| &mut s.change_note_edit)
        // Return is a newline here; the platform's chord (Command or Ctrl with Return) adds, Escape cancels.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape if !tx.key_repeat() => {
                s.change_compose_cancel(tx);
                true
            }
            Key::Enter if ev.mods.cmd || ev.mods.ctrl || ev.mods.logo => {
                if !tx.key_repeat() {
                    s.change_compose_add(tx);
                }
                true
            }
            Key::Enter if !ev.mods.shift && !ev.mods.alt => {
                s.change_note_edit.insert("\n");
                true
            }
            _ => false,
        })
        .build(nk)
        .key(COMPOSE_INPUT);
    let add_label = if editing { "Save note" } else { "Add note" };
    let add = leaves_keys(
        row()
            .key("compose-add")
            .h(24.0)
            .px(10.0)
            .radius(4.0)
            .center()
            .fill(p.interactive)
            .hover(p.interactive)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(add_label.to_owned())
            .help(format!("{add_label} ({ADD_CHORD})"))
            .child(text(add_label.to_owned()).font(UI_MED).color(p.on_fill)),
    )
    .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_compose_add(tx));
    let cancel = ghost(p, "compose-cancel", "Cancel", "Cancel (Escape)".to_owned()).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_compose_cancel(tx));
    let mut buttons = row().key("buttons").w_full().gap(4.0).center_y().justify_end();
    if v.ask_composer().is_some() {
        buttons = buttons.child(ghost(p, "compose-ask", "Ask agent", "Ask the agent about these lines instead".to_owned()).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_ask_composer(tx)));
    }
    frame(p, at, false).role("group").label(what).child(input).child(buttons.child(cancel).child(add))
}

/// A saved note: where it is, and what it says.
fn saved(v: &ChangeView, p: &Pal, at: Row, n: usize, here: bool) -> El {
    let Some(note) = v.notes.get(n) else { return col() };
    let base = note.path.rsplit('/').next().unwrap_or(&note.path).to_owned();
    let place = match note.scope {
        rundr_explain::model::NoteScope::Hunk => format!("{base} \u{b7} hunk"),
        rundr_explain::model::NoteScope::Line => v.note_line(n).map_or(base, |(anchor, _)| anchor.rsplit_once('/').map_or(anchor.clone(), |(_, rest)| rest.to_owned())),
    };
    let mut c = leaves_keys(frame(p, at, here).role("note").label(format!("Note: {}", note.body))).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.next_card_press(at, tx));
    let mut head = row().key("head").w_full().gap(8.0).center_y().child(text(place).font(SMALL).color(p.faint).truncate().min_w(0.0).shrink().key("place"));
    if let Some(origin) = v.note_origin(n) {
        head = head.child(text(origin).font(SMALL).color(p.faint).single_line().key("commit"));
    }
    // A press on a card puts the cursor on it, and with the cursor on it the card offers what `e` and `d d` do.
    if here {
        head = head
            .child(ghost(p, "note-edit", "Edit", "Edit this note (e)".to_owned()).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.next_note_act(Act::NoteEdit, tx)))
            .child(ghost(p, "note-delete", "Delete", "Delete this note (d d)".to_owned()).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.next_note_act(Act::NoteDelete, tx)));
    }
    c = c.child(head).child(text(note.body.clone()).font(BODY).color(p.text).wrap().key("body"));
    if let Some(words) = super::super::sendview::sent_words(&note, rundr_core::model::now_ms()) {
        c = c.child(text(words).font(SMALL).color(p.faint).key("sent"));
    }
    c
}

/// Who wrote a note and how long ago: the name in the medium weight, the time faint.
fn byline(p: &Pal, note: &Note, now_ms: u64) -> El {
    let who = if note.author.is_empty() { "someone" } else { note.author.as_str() };
    let mut line = row().key("byline").center_y().gap(8.0).min_w(0.0).child(text(who.to_owned()).font(UI_MED).color(p.text).single_line().key("author"));
    if let Some(at) = note.created_at {
        line = line.child(text(overview::ago(now_ms, at)).font(SMALL).color(p.faint).single_line().key("age"));
    }
    line
}

/// A note's words as the kit's Markdown draws them, safe (see `overview::sanitize`): nothing is fetched, a link opens by `overview::open_rule`.
fn markdown(p: &Pal, source: &str, host: &str) -> El {
    let host = host.to_owned();
    let safe = overview::sanitize(source, &host);
    Markdown::new(safe)
        .style(MarkdownStyle::from_kit(kit(p)).body_font(BODY).code_block_font(SMALL))
        .autolink(false)
        .tasks_read_only()
        .selectable(false)
        .scroll_wide(true)
        .on_link_tx(move |s: &mut Rundr, url: &str, tx: &mut Tx| {
            s.change_open_link(url, &host);
            tx.blur();
        })
        .link_help(|url| Some(url.to_owned()))
        .build(kit(p))
        .key("body")
}

/// A quiet text button inside a card: muted words, the hover fill, no keyboard.
fn quiet(p: &Pal, key: &'static str, words: String, tip: String, on_press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    leaves_keys(row().key(key).h(24.0).px(6.0).radius(4.0).center_y().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label(tip.clone()).help(tip).child(text(words).font(UI).color(p.muted)).on_press_tx(on_press))
}

/// A thread of the request's discussion, read-only: nothing in it writes to the forge.
fn thread(v: &ChangeView, p: &Pal, at: Row, t: usize, here: bool) -> El {
    let Some(e) = v.discuss.list.get(t) else { return col() };
    let now_ms = rundr_core::model::now_ms();
    let who = if e.author().is_empty() { "someone" } else { e.author() };
    if v.discuss.folded(t) {
        let words = fold_words(e.author(), e.replies());
        let unfold = format!("{words}: show the thread");
        let r = row()
            .key(row_key(at))
            .w_full()
            .max_w(CARD_MEASURE)
            .h(24.0)
            .px(12.0)
            .radius(6.0)
            .center_y()
            .fill(if here { p.layer2 } else { Color::TRANSPARENT })
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(unfold.clone())
            .help(unfold)
            .child(text(format!("\u{2713} {words}")).font(SMALL).color(p.faint).truncate().min_w(0.0).shrink().key("folded"));
        return leaves_keys(r).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.change_thread_fold(t);
            tx.blur();
        });
    }
    let first = e.thread.notes.first();
    let mut head = row().key("head").w_full().center_y().gap(8.0).min_h(20.0);
    if let Some(note) = first {
        head = head.child(byline(p, note, now_ms));
    }
    if e.is_resolved() {
        head = head.child(text("Resolved").font(SMALL).color(p.faint).single_line().key("resolved"));
    }
    head = head.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    if e.is_resolved() {
        head = head.child(quiet(p, "fold", "Collapse".to_owned(), "Collapse the resolved thread".to_owned(), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_fold(t)));
    }
    let mut c = leaves_keys(frame(p, at, here).role("group").label(format!("{} discussion, {}, {who}", forge_words(v), state_word(e)))).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.next_card_press(at, tx));
    c = c.child(head);
    if let Some(note) = first {
        let long = note.body.lines().count() > 3 || note.body.chars().count() > 280;
        let whole = v.discuss.whole_open(t);
        let body = markdown(p, &note.body, &v.discuss.host);
        c = if long && !whole { c.child(col().key("clamp").w_full().max_h(60.0).clip_rounded(0.0).child(body)) } else { c.child(body) };
        if long {
            let words = if whole { "Show less" } else { "Show all" };
            c = c.child(quiet(p, "whole", words.to_owned(), words.to_owned(), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_whole(t)));
        }
    }
    let replies = e.replies();
    if replies > 0 {
        if v.discuss.replies_open(t) {
            for (n, note) in e.thread.notes.iter().enumerate().skip(1) {
                c = c.child(col().key(format!("reply-{n}")).w_full().gap(4.0).child(byline(p, note, now_ms)).child(markdown(p, &note.body, &v.discuss.host)));
            }
            c = c.child(quiet(p, "replies", "Hide replies".to_owned(), format!("Hide {}", replies_words(replies)), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_replies(t)));
        } else {
            c = c.child(quiet(p, "replies", replies_words(replies), format!("Show {}", replies_words(replies)), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_replies(t)));
        }
    }
    c
}

fn forge_words(v: &ChangeView) -> &'static str {
    match v.discuss.forge {
        Some(rundr_explain::model::Forge::Gitlab) => "GitLab",
        Some(rundr_explain::model::Forge::Github) => "GitHub",
        None => "The request",
    }
}

fn state_word(e: &Entry) -> &'static str {
    if e.is_resolved() {
        "resolved"
    } else if e.is_unresolved() {
        "unresolved"
    } else {
        "comment"
    }
}
