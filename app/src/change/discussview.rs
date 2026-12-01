//! Drawing the request's discussion (`discuss` is what it does): a thread as a row among the diff's rows, the mark in column A, the header's
//! "N unresolved" and the Overview's list of threads. Kit tokens and components only. A thread is the forge's text and is not trusted: its bodies go
//! through `overview::sanitize` before the kit's Markdown draws them, so no image is fetched and no link that is not `https://` is a link.

use super::discuss::{Entry, fold_words, replies_words, unresolved_words};
use super::layout::{self, BAR, GAP, ICON, SLOT, TEXT_PAD, TRAIL, space};
use super::overview::{self, Item};
use super::view::{self, Look, cursor_mark, leaves_keys, pinned};
use super::ChangeView;
use crate::icons;
use crate::state::Rundr;
use crate::views;
use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Markdown, MarkdownStyle};
use rune_theme_opencode::icons as ic;
use rundr_explain::forge::Note;
use rundr_explain::model::Forge;

/// The key of a note's text and of a reply's inside a thread's card.
const BODY: &str = "body";
/// The folded line of a resolved thread is as tall as the diff's bars.
const FOLDED_H: f32 = view::BAR_H;

fn forge_words(forge: Option<Forge>) -> &'static str {
    match forge {
        Some(Forge::Gitlab) => "GitLab",
        Some(Forge::Github) => "GitHub",
        None => "The request",
    }
}

/// The glyph's colour: a thread that waits for an answer is the icon ink (neutral: warning yellow is for caveat marks and "Updated" only), a resolved one is quiet.
pub(super) fn glyph_color(l: &Look, e: &Entry) -> rune::Color {
    if e.is_resolved() { l.faint } else { l.icon }
}

/// The colour of a thread card's edge: the strong border while it waits for an answer, the weak one once resolved.
pub(super) fn edge_color(l: &Look, e: &Entry) -> rune::Color {
    if e.is_resolved() { l.border } else { l.edge }
}

/// A note's words as the kit's Markdown draws them, safe: nothing in it is fetched, and a link opens only by the rule `overview::open_rule` makes.
fn markdown(l: &Look, k: &Kit, source: &str, host: &str) -> El {
    let host = host.to_owned();
    let safe = overview::sanitize(source, &host);
    let safe = super::mermaid::cap(&safe).unwrap_or(safe);
    Markdown::new(safe)
        // The diff's own sizes: the text is the interface's 13 pt and a fence the code's smaller mono, so a thread does not outweigh the code it is about.
        .style(MarkdownStyle::from_kit(k).body_font(l.dir).code_block_font(l.small))
        .autolink(false)
        .tasks_read_only()
        .selectable(false)
        .scroll_wide(true)
        .on_link_tx(move |s: &mut Rundr, url: &str, tx: &mut Tx| {
            s.change_open_link(url, &host);
            tx.blur();
        })
        .link_help(|url| Some(url.to_owned()))
        .build(k)
        .key(BODY)
}

/// `bo · 3d ago`: who wrote a note and how long ago, in muted text.
fn byline(l: &Look, note: &Note, now_ms: u64) -> El {
    let who = if note.author.is_empty() { "someone" } else { note.author.as_str() };
    let mut line = row().key("byline").items_center().gap(space::SM).min_w(0.0).child(text(who.to_owned()).font(l.label).color(l.muted).single_line().key("author"));
    if let Some(at) = note.created_at {
        line = line.child(text("\u{b7}").font(l.small).color(l.faint).single_line().a11y_hidden()).child(text(overview::ago(now_ms, at)).font(l.small).color(l.muted).single_line().key("age"));
    }
    line
}

/// Columns bar, A and B of a thread's row: the bar's room, the glyph in A (the same place every other row's leading icon is, at the top of the
/// row) and B's room, so the card starts in column C.
fn lead(v: &ChangeView, l: &Look, glyph: El, h: Option<f32>) -> El {
    let slot = row().key("slot").size(SLOT, h.unwrap_or(SLOT)).justify_center().items_center().a11y_hidden().child(glyph);
    row()
        .key("lead")
        .w(layout::grid_w(l.adv, v.gutter_digits(), l.bar, l.cells()))
        .self_stretch()
        .items_start()
        .a11y_hidden()
        .child(row().key("edge").w(l.bar).self_stretch().a11y_hidden())
        .child(slot)
        .child(row().key("kind").w(layout::gutter_w(l.adv, v.gutter_digits(), l.cells())).self_stretch().a11y_hidden())
}

/// The quiet buttons inside a card: a line of `small` words in muted text with a chevron, the kit's hover fill, no focus.
fn link_button(l: &Look, key: &'static str, words: String, glyph: &'static rune::Icon, label: String, on_press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    let b = row()
        .key(key)
        .h(layout::control::REGULAR)
        .px(space::SM)
        .gap(space::XS)
        .items_center()
        .radius(l.radius.sm)
        .hover(l.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.clone())
        .child(text(words).font(l.small).color(l.muted).single_line().a11y_hidden())
        .child(icon(glyph, layout::icon::SMALL).color(l.muted).a11y_hidden())
        .on_press_tx(on_press);
    leaves_keys(views::tip(b, &label))
}

/// The most of a thread's first note a card shows before "Show all": three lines of the diff's 13 pt text.
const CLAMP_H: f32 = 66.0;

/// Thread `t` as a row under the line it is on. Resolved and not unfolded: one muted line, "Resolved · bo · 2 replies", that a press unfolds. Else a
/// card in column C: who and how long ago, the first note as Markdown, and its replies as "3 replies" (a press shows them, one after the other,
/// then "Hide replies"). The row is read-only: nothing in it writes to the forge. The cursor on it shows `Enter` and the keys that move on.
pub(super) fn thread_row(v: &ChangeView, l: &Look, k: &Kit, t: usize, here: bool, view_w: f32) -> El {
    let Some(e) = v.discuss.list.get(t) else { return col() };
    let now_ms = rundr_core::model::now_ms();
    let host = v.discuss.host.clone();
    let kind = format!("{} discussion", forge_words(v.discuss.forge));
    let state = if e.is_resolved() { "resolved" } else if e.is_unresolved() { "unresolved" } else { "comment" };
    let glyph = || icon(&ic::SPEECH_BUBBLE, ICON).color(glyph_color(l, e)).key("lead-icon").help(format!("{kind}, {state}"));
    let fill = if here { l.cursor } else { l.bg };
    if v.discuss.folded(t) {
        let words = fold_words(e.author(), e.replies());
        let unfold = format!("{words}: show the thread");
        let cell = row()
            .key("cell")
            .grow(1.0)
            .min_w(0.0)
            .h(FOLDED_H)
            .items_center()
            .gap(GAP)
            .pl(TEXT_PAD)
            .pr(TRAIL)
            .child(text(words).font(l.small).color(l.muted).truncate().min_w(0.0).shrink().key("folded"))
            .child(icon(&ic::CHEVRON_DOWN, layout::icon::SMALL).color(l.muted).key("unfold-icon").a11y_hidden());
        let inner = row().key("inner").w_full().h(FOLDED_H).items_center().child(lead(v, l, glyph(), Some(FOLDED_H))).child(cell);
        let r = row().w_full().h(FOLDED_H).items_center().fill(fill).hover(l.hover).cursor(Cursor::Pointer).role("button").label(unfold.clone()).help(unfold).child(pinned(inner, view_w));
        return if here { r.child(cursor_mark(l)) } else { r };
    }
    let first = e.thread.notes.first();
    let mut head = row().key("head").w_full().items_center().gap(GAP).min_h(layout::control::SMALL);
    if let Some(note) = first {
        head = head.child(byline(l, note, now_ms));
    }
    if e.is_resolved() {
        head = head.child(text("Resolved").font(l.small).color(l.faint).single_line().key("resolved"));
    }
    head = head.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    if e.is_resolved() {
        head = head.child(link_button(l, "fold", "Collapse".to_owned(), &icons::CHEVRON_UP, "Collapse the resolved thread".to_owned(), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_fold(t)));
    }
    let mut card = col().key("thread").grow(1.0).min_w(0.0).max_w(layout::CARD_MEASURE).gap(space::XS).px(space::MD).py(space::SM).radius(l.radius.md).fill(l.header_bg).child(head);
    if let Some(note) = first {
        // A long first note is cut to three lines, with "Show all": two threads do not push the hunk they are on off the screen.
        let long = note.body.lines().count() > 3 || note.body.chars().count() > 280;
        let whole = v.discuss.whole_open(t);
        let body = markdown(l, k, &note.body, &host);
        card = if long && !whole { card.child(col().key("clamp").w_full().max_h(CLAMP_H).clip_rounded(0.0).child(body)) } else { card.child(body) };
        if long {
            let (words, glyph) = if whole { ("Show less", &icons::CHEVRON_UP) } else { ("Show all", &ic::CHEVRON_DOWN) };
            card = card.child(link_button(l, "whole", words.to_owned(), glyph, words.to_owned(), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_whole(t)));
        }
    }
    let replies = e.replies();
    if replies > 0 {
        if v.discuss.replies_open(t) {
            for (n, note) in e.thread.notes.iter().enumerate().skip(1) {
                card = card.child(el().key(format!("rule-{n}")).w_full().h(space::HAIR).fill(l.border).a11y_hidden());
                card = card.child(col().key(format!("reply-{n}")).w_full().gap(space::XS).child(byline(l, note, now_ms)).child(markdown(l, k, &note.body, &host)));
            }
            card = card.child(link_button(l, "replies", "Hide replies".to_owned(), &icons::CHEVRON_UP, format!("Hide {}", replies_words(replies)), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_replies(t)));
        } else {
            card = card.child(link_button(l, "replies", replies_words(replies), &ic::CHEVRON_DOWN, format!("Show {}", replies_words(replies)), move |s: &mut Rundr, _tx: &mut Tx| s.change_thread_replies(t)));
        }
    }
    // The edge says what kind it is without a hue: a thread that waits for an answer has the strong border, a resolved one the weak.
    card = card.child(el().key("edge").absolute(0.0, 0.0).w(BAR).h_full().fill(edge_color(l, e)).a11y_hidden());
    let who = first.map_or("someone", |n| if n.author.is_empty() { "someone" } else { n.author.as_str() });
    let said = first.map(|n| n.body.chars().take(200).collect::<String>()).unwrap_or_default();
    let cell = row().key("cell").grow(1.0).min_w(0.0).pl(TEXT_PAD).pr(TRAIL).py(space::XS).child(card);
    // The card row has no bubble of its own: the line it is under carries the one (`thread-mark`), so a thread is one mark, not two.
    let inner = row().key("inner").w_full().items_stretch().child(lead(v, l, el(), None)).child(cell);
    let r = row().w_full().fill(fill).role("group").label(format!("{kind}, {state}, {who}: {said}")).child(pinned(inner, view_w));
    if here { r.child(cursor_mark(l)) } else { r }
}

/// The header's "4 unresolved": a quiet 20 pt control beside the figures, which takes Review to the first thread that waits for an answer on a line
/// of the diff, or the Overview's list when none is on one. None where nothing waits.
pub(super) fn unresolved_chip(v: &ChangeView, k: &Kit) -> Option<El> {
    let n = v.all_ref().discuss.unresolved();
    if n == 0 {
        return None;
    }
    let c = &k.c;
    let words = unresolved_words(n);
    let chip = row()
        .key("change-discussion-unresolved")
        .h(layout::control::SMALL)
        .px(space::XS)
        .center()
        .radius(k.radius.sm)
        .hover(c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{words}: show the first"))
        .child(text(words).font(k.ty.text_xsmall).color(c.text_muted).single_line().a11y_hidden())
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.discussion", serde_json::json!({ "to": "unresolved" }), tx));
    Some(leaves_keys(views::tip(chip, "Go to the first thread that waits for an answer")))
}

// ---- the Overview ----------------------------------------------------------------------------------------------------------------------

/// The key of a thread's row in the Overview's list (by its place in the order the page lists them).
pub fn thread_key(n: usize) -> String {
    format!("overview-thread-{n}")
}

fn overview_row(k: &Kit, v: &ChangeView, space: &str, n: usize, t: usize, cursor: bool) -> El {
    let c = &k.c;
    let e = &v.discuss.list[t];
    let mark = {
        let slot = el().key("mark").size(layout::icon::REGULAR, layout::icon::REGULAR).center();
        let state = if e.is_resolved() { "resolved" } else if e.is_unresolved() { "unresolved" } else { "comment" };
        let color = if e.is_resolved() { c.icon_muted } else { c.icon_base };
        slot.label(state).help(state).child(icon(&ic::SPEECH_BUBBLE, layout::icon::REGULAR).color(color))
    };
    let who = if e.author().is_empty() { "someone" } else { e.author() };
    let place = e.place_words();
    let body: String = e.thread.notes.first().map(|n| super::discuss::plain_text(&n.body)).unwrap_or_default();
    let mut r = row().key(thread_key(n)).w_full().h(layout::row::LIST).px(space::SM).gap(space::SM).center_y().radius(k.radius.md);
    r = r.child(mark);
    if let Some(place) = &place {
        r = r.child(text(place.clone()).font(layout::ty::list_code(k)).color(c.text_faint).truncate_head().min_w(0.0).max_w(240.0).shrink().key("place"));
    }
    if let Some(why) = e.outdated() {
        r = r.child(super::caveat::mark(k, super::caveat::KEY_OUTDATED, super::caveat::outdated(why)));
    }
    r = r.child(text(format!("{who}: {body}")).font(k.ty.ui).color(if e.is_resolved() { c.text_muted } else { c.text_base }).truncate().key("words").grow(1.0).min_w(0.0));
    if e.replies() > 0 {
        r = r.child(text(replies_words(e.replies())).font(k.ty.small).color(c.text_faint).single_line().key("replies"));
    }
    if let Some(at) = e.thread.notes.first().and_then(|n| n.created_at) {
        r = r.child(text(overview::ago(rundr_core::model::now_ms(), at)).font(k.ty.small).color(c.text_faint).single_line().key("age"));
    }
    let placed = e.at.is_some();
    let label = format!("{who}, {}{}", if e.is_resolved() { "resolved" } else if e.is_unresolved() { "unresolved" } else { "comment" }, place.as_ref().map(|p| format!(", {p}")).unwrap_or_default());
    let help = if placed { "Show this thread in Review" } else { e.outdated().map_or("This thread is not on a line of this change", super::discuss::outdated_words) };
    let space = space.to_owned();
    r = leaves_keys(r.role("button").label(label).cursor(Cursor::Pointer).hover(c.hover).help(help).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.overview_press(&space, Item::Thread(n), tx)));
    if cursor {
        r = r.fill(c.pressed).child(el().key("cursor").pin(Some(0.0), Some(space::XS), None, Some(space::XS)).w(BAR).radius(layout::radius::MARK).fill(c.border_focus).inert());
    }
    r
}

/// The Overview's "Discussion" section: every thread of the request, the ones that wait for an answer first; one that is not on a line of the change
/// carries the caveat mark and the place it was written on. `None` where the request has no thread (and nothing was cut).
pub(super) fn overview_section(v: &ChangeView, k: &Kit, space: &str, cursor: Option<Item>) -> Option<El> {
    let d = &v.all_ref().discuss;
    if d.list.is_empty() {
        return None;
    }
    let c = &k.c;
    let unresolved = d.unresolved();
    let total = d.list.len();
    let note = if unresolved > 0 { format!("{} \u{b7} {total} {}", unresolved_words(unresolved), if total == 1 { "thread" } else { "threads" }) } else { format!("{total} {}", if total == 1 { "thread" } else { "threads" }) };
    let more = d.truncated.then(|| super::caveat::mark(k, super::caveat::KEY_THREADS, super::caveat::threads(total)));
    let mut head = row().key("overview-discussion-head").w_full().h(layout::row::LIST).gap(space::SM).center_y().child(text("Discussion").font(k.ty.ui_medium).color(c.text_base).single_line());
    head = head.child(text(note).font(k.ty.small).color(c.text_muted).single_line().key("note").shrink().min_w(0.0));
    if let Some(mark) = more {
        head = head.child(mark);
    }
    head = head.child(el().key("grow").grow(1.0).min_w(0.0));
    let mut section = col().key("overview-discussion").w_full().child(head.help("The request's existing review threads: read-only"));
    for (n, t) in d.listed().into_iter().enumerate() {
        section = section.child(overview_row(k, v.all_ref(), space, n, t, cursor == Some(Item::Thread(n))));
    }
    Some(section)
}
