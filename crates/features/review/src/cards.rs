//! The three cards that hang under a line in the Changes view diff, OpenCode's way: a flat `layer1` fill with 6 pt corners and 12 pt of padding on every side (the
//! comment card's `padding: 12`), in a slot 12 in from each side, no outline and no rule; 13/440 text on 20, the author in the medium weight, times and counts muted.
//!
//! - the composer: a borderless text area of three lines, then `Ask agent` and `Cancel` as ghost buttons and `Add note` as the one filled 24 pt button
//!   (the key that adds it, and the one that cancels, are in their tooltips, not under the field);
//! - a saved note: its place (`parse.rs:41–43`) muted, its words, and at its top right a `⋯` (Edit, Delete, Copy reference) while the pointer is over it or the cursor is on it;
//! - a thread of the request's discussion: who and how long ago, the first note as Markdown, "N replies" as a quiet text button; a resolved one folds to one 24 pt line.
//!
//! The cursor on a card is shown the way it is on a line: a 2 pt accent bar at its left edge and the `layer2` fill.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_change::discuss::{Entry, fold_words, replies_words};
use rundr_settings::seq::Act;
use rundr_change::note::Target;
use rundr_change::rows::Row;
use rundr_change::ids::{COMPOSE_INPUT, row_key};
use rundr_ui::buttons::leaves_keys;
use rundr_change::layout::CARD_MEASURE;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Color, El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Markdown, MarkdownStyle, TextArea};
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use rundr_ui::menu::cmd;
use rune_theme_opencode::icons as ic;
use rundr_explain::forge::Note;
use rundr_explain::notes::note_anchor;

/// The chord that adds a note: the platform's main modifier and Enter (`widgets::spell` writes it).
const ADD_CHORD: [&str; 2] = ["mod", "Enter"];
/// The small text OpenCode sets under and beside a card's words.
const SMALL: rune::TextStyle = ty::SMALL;
/// The body: 13 on 20.
const BODY: rune::TextStyle = ty::BODY;

/// The card for `row` (a saved note, a thread or the composer) of the view `v`.
pub fn card<H: ReviewHost>(s: &H, v: &CV<H>, p: &Pal, at: Row) -> El {
    let here = v.row(v.nav.cursor) == Some(at);
    match at {
        Row::Compose { .. } => compose(s, v, p, at),
        Row::Saved { n, .. } => saved::<H>(v, p, at, n as usize, here),
        Row::Thread { t, .. } => thread::<H>(v, p, at, t as usize, here),
        _ => col(),
    }
}

/// The card's frame: `layer1`, 6 pt corners, 12 pt of padding, at most 640 wide, the cursor's mark on it.
fn frame(p: &Pal, at: Row, here: bool) -> El {
    let c = col().key(row_key(at)).w_full().max_w(CARD_MEASURE).radius(rundr_ui::tokens::radius::CONTROL).fill(if here { p.layer2 } else { p.layer1 }).padding(12.0).gap(8.0);
    if here { c.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden()) } else { c }
}

fn ghost(p: &Pal, key: &'static str, label: &str, tip: String) -> El {
    let b = row().key(key).h(24.0).px(8.0).radius(rundr_ui::tokens::radius::SMALL).center().hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT).role("button").label(label.to_owned()).help(tip).child(text(label.to_owned()).font(UI_MED).color(p.muted));
    leaves_keys(b)
}

/// The composer under the line, or the selection's last line, that the note is written on.
fn compose<H: ReviewHost>(s: &H, v: &CV<H>, p: &Pal, at: Row) -> El {
    let nk = kit(p);
    let what = match v.writing.compose.map(|c| c.target) {
        Some(Target::Lines { start, end, .. }) if end > start => format!("Note on {} lines", end - start + 1),
        Some(Target::Lines { .. }) => "Note on the line".to_owned(),
        _ => "Note on the hunk".to_owned(),
    };
    let editing = v.writing.compose.is_some_and(|c| c.existing.is_some());
    let input = TextArea::new(&s.review().note_edit)
        .placeholder("Add a note\u{2026}")
        .label(what.clone())
        .width(None)
        .plain()
        .auto_grow(3, 8)
        .on_edit(|s: &mut H| &mut s.review_mut().note_edit)
        // Return is a newline here; the platform's chord (Command or Ctrl with Return) adds, Escape cancels.
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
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
                s.review_mut().note_edit.insert("\n");
                true
            }
            _ => false,
        })
        .build(nk)
        .key(COMPOSE_INPUT);
    let add_label = if editing { "Save note" } else { "Add note" };
    // "Add note" creates the note: it is a Tab stop (Ctrl+Enter as well). Its tooltip is the keys alone, the words being on it.
    let add = rundr_ui::buttons::member(rundr_ui::widgets::tip_keys_only(rundr_ui::buttons::text_button(p, "compose-add", add_label, true), ADD_CHORD, false), p).on_press(|s: &mut H, tx: &mut Tx| s.change_compose_add(tx));
    let cancel = rundr_ui::buttons::member(rundr_ui::widgets::tip_keys_only(ghost(p, "compose-cancel", "Cancel", String::new()), ["Esc"], false), p).on_press(|s: &mut H, tx: &mut Tx| s.change_compose_cancel(tx));
    let mut buttons = row().key("buttons").w_full().gap(8.0).center_y().justify_end();
    if v.ask_composer().is_some() {
        buttons = buttons.child(ghost(p, "compose-ask", "Ask agent", "Ask the agent about these lines instead".to_owned()).on_press(|s: &mut H, tx: &mut Tx| s.change_ask_composer(tx)));
    }
    frame(p, at, false).role("group").label(what).child(input).child(buttons.child(cancel).child(add))
}

/// The key of the `⋯` of note `n`, and so of the anchor its menu opens under (the kit's `{menu}-trigger`).
fn trigger_key(n: usize) -> String {
    format!("note-menu-{n}-trigger")
}

/// The `⋯` of a saved note: 20×20 with 4 pt corners at the card's top right, the 16 pt dots in the muted icon ink, the `hover` and `pressed` overlays. It is
/// always there (a note is the person's own object), and does not take the keyboard.
fn more<H: ReviewHost>(p: &Pal, at: Row, n: usize) -> El {
    // 20 pt drawn, 24 pt to hit (`slot_button`).
    let b = rundr_ui::widgets::slot_button(kit(p), &ic::OUTLINE_DOTS).key(trigger_key(n)).label("More options").help("More options");
    leaves_keys(b).menu_button(trigger_key(n), move |s: &mut H, tx: &mut Tx| s.note_menu_open(at, n, tx))
}

/// A saved note: where it is, and what it says.
fn saved<H: ReviewHost>(v: &CV<H>, p: &Pal, at: Row, n: usize, here: bool) -> El {
    let Some(note) = v.writing.notes.get(n) else { return col() };
    // The place of a note on a line is the line it hangs under; a note on a hunk says so.
    let place = matches!(note.scope, rundr_explain::model::NoteScope::Hunk).then(|| format!("{} \u{b7} hunk", note.path.rsplit('/').next().unwrap_or(&note.path)));
    // A press on a card puts the cursor on it.
    let mut c = leaves_keys(frame(p, at, here).hover_group().role("note").label(format!("Note: {}", note.body))).on_press(move |s: &mut H, tx: &mut Tx| s.card_press(at, tx));
    // The person's own object: "You \u{b7} draft" while nothing was done with it, else what happened to it last ("sent to Claude Code"); its `\u{22ef}` always there.
    let record = v.sends.for_note(&note.id);
    let now = rundr_core::model::now_ms();
    let last = rundr_change::sends::note_head(record, note.told.as_ref().map(|t| t.agent.as_str()), now as i64);
    // The `⋯` at its end is 24 pt to hit in the 20 pt it takes: the head reaches 2 pt into the card's padding and has that much of its own, to hold the box.
    let mut head = row().key("head").mr(-2.0).pr(2.0).gap(8.0).center_y().min_h(24.0).child(text("You").font(UI_MED).color(p.text).single_line().key("author")).child(text(last.unwrap_or_else(|| "draft".to_owned())).font(SMALL).color(p.muted).truncate().min_w(0.0).shrink().key("sent"));
    if let Some(place) = place {
        head = head.child(text(place).font(SMALL).color(p.muted).truncate_fade().min_w(0.0).shrink().key("place"));
    }
    if let Some(origin) = v.note_origin(n) {
        head = head.child(text(origin).font(SMALL).color(p.muted).single_line().key("commit"));
    }
    // What the agent did with it: the answer changed the lines this note was on (the outdated treatment of every caveat), in words.
    if record.is_some_and(|r| r.note_touched(&note.id)) {
        head = head.child(row().key("touched").gap(4.0).center_y().min_w(0.0).shrink().child(rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_OUTDATED, "The code under this note changed")).child(text("Code changed since").font(SMALL).color(p.muted).truncate().min_w(0.0).shrink()));
    }
    head = head.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden()).child(rundr_ui::widgets::slot_cell(more::<H>(p, at, n)));
    c = c.child(head).child(text(note.body.clone()).font(BODY).color(p.text).wrap().key("body"));
    // "Sent to Claude Code 2h ago" says only that it went; with a record the line says what became of it. A note sent before records existed keeps the old words.
    if let Some(r) = record {
        c = c.child(crate::sends::line::<H>(v, p, "send", r));
    } else if let Some(words) = rundr_change::tellnotes::told_words(&note, rundr_core::model::now_ms()) {
        c = c.child(text(words).font(SMALL).color(p.muted).key("told"));
    }
    c
}

/// What "Copy reference" copies for note `n`: `path:line`, or `path:start-end` for a note on several lines.
fn reference<V: ReviewViews>(v: &Change<V>, n: usize) -> Option<String> {
    let note = v.writing.notes.get(n)?;
    let hunk = v.subject.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
    Some(note_anchor(&note, hunk).reference)
}

pub trait CardsActs: ReviewHost {
    /// A press on a card's `⋯`: the cursor goes to the card, and its menu opens under the button (`opencode-ui`'s popup): Edit and Delete (what `e` and `d d`
    /// do), Copy reference and Send to agent (that note alone). A key it does not use closes it and is the view's, and the wheel closes it.
    fn note_menu_open(&mut self, at: Row, n: usize, tx: &mut Tx) {
        self.card_press(at, tx);
        let (tell, shown) = (crate::tell::label(self), self.change_front().map(|space| crate::tell::way(self, space)));
        let menu = Menu::new("Note").align(Align::End).min_width(160.0).item(cmd("edit", "Edit", "e", true)).item(cmd("copy", "Copy reference", "", true)).item(cmd("tell", &tell, "", true)).separator().item(cmd("delete", "Delete\u{2026}", "d d", true).danger(crate::NOTE_DELETE.destroys == Some(true)));
        self.show_menu(menu, &trigger_key(n), tx, move |s: &mut Self, id: Option<&str>, tx: &mut Tx| match id {
            Some("edit") => {
                s.card_press(at, tx);
                s.card_note_act(Act::NoteEdit, tx);
            }
            Some("delete") => {
                s.card_press(at, tx);
                let note = s.change_front().and_then(|id| s.view(id)).and_then(|v| v.writing.notes.get(n)).map(|note| note.id.clone());
                s.run(crate::NOTE_DELETE.name, serde_json::json!({ "note": note }), tx);
            }
            Some("copy") => s.note_copy(n, tx),
            Some("tell") => s.change_tell_notes_as(Some(n), shown.clone(), tx),
            _ => {}
        });
    }

    /// "Copy reference": `path:line` of note `n` is on the clipboard, and a toast says so.
    fn note_copy(&mut self, n: usize, tx: &mut Tx) {
        let Some(text) = self.change_front().and_then(|id| self.view(id)).and_then(|v| reference(v, n)) else { return };
        tx.copy(text.clone());
        self.toast("Reference copied", &text, false);
    }
}
impl<H: ReviewHost> CardsActs for H {}

/// Who wrote a note and how long ago: the person's tile (16 pt, the same colour for the same login), the name in the medium weight, the time muted.
fn byline(p: &Pal, note: &Note, now_ms: u64) -> El {
    let who = if note.author.is_empty() { "someone" } else { note.author.as_str() };
    let (tile, ink) = rundr_ui::theme::person_tile(who, p.dark);
    let letter = who.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let avatar = el().key("avatar").size(16.0, 16.0).radius(rundr_ui::tokens::radius::SMALL).fill(tile).center().a11y_hidden().child(text(letter).font(ty::COUNT).color(ink).single_line());
    let mut line = row().key("byline").center_y().gap(8.0).min_w(0.0).child(avatar).child(text(who.to_owned()).font(UI_MED).color(p.text).single_line().key("author"));
    if let Some(at) = note.created_at {
        line = line.child(text(rundr_ui::when::ago(at * 1000, now_ms as i64)).font(SMALL).color(p.muted).single_line().key("age"));
    }
    line
}

/// A note's words as the kit's Markdown draws them, safe (see `rundr_change::safe::sanitize`): nothing is fetched, a link opens by `rundr_change::safe::open_rule`.
fn markdown<H: ReviewHost>(p: &Pal, source: &str, host: &str) -> El {
    let host = host.to_owned();
    let safe = rundr_change::safe::sanitize(source, &host);
    let safe = rundr_ui::mermaid::cap(&safe).unwrap_or(safe);
    Markdown::new(safe)
        .style(MarkdownStyle::from_kit(kit(p)).body_font(BODY).code_block_font(SMALL))
        .autolink(false)
        .tasks_read_only()
        .selectable(false)
        .scroll_wide(true)
        .on_link_tx(move |s: &mut H, url: &str, tx: &mut Tx| {
            s.change_open_link(url, &host);
            tx.blur();
        })
        .link_help(|url| Some(url.to_owned()))
        .build(kit(p))
        .key("body")
}

/// What a long first note shows before "Show all": at most this many lines of its source (a blank line counts) and this many characters.
const PREVIEW_LINES: usize = 3;
const PREVIEW_CHARS: usize = 280;

/// The opening of a fenced code block (`` ``` `` or `~~~`, three or more): the character and how many.
fn fence_open(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start();
    let c = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = line.chars().take_while(|x| *x == c).count();
    (n >= 3).then_some((c, n))
}

/// Whether `line` closes the fence `(c, n)` opened.
fn fence_closes(line: &str, (c, n): (char, usize)) -> bool {
    let line = line.trim();
    line.chars().count() >= n && line.chars().all(|x| x == c)
}

/// The blocks of Markdown source: runs of lines that a blank line ends, except inside a fenced code block, which is one block with its fences.
fn blocks(source: &str) -> Vec<Vec<&str>> {
    let (mut out, mut block): (Vec<Vec<&str>>, Vec<&str>) = (Vec::new(), Vec::new());
    let mut fence: Option<(char, usize)> = None;
    for line in source.trim().lines() {
        if let Some(open) = fence {
            block.push(line);
            if fence_closes(line, open) {
                fence = None;
                out.push(std::mem::take(&mut block));
            }
        } else if line.trim().is_empty() {
            if !block.is_empty() {
                out.push(std::mem::take(&mut block));
            }
        } else {
            // A fence also ends the paragraph above it.
            if let Some(open) = fence_open(line) {
                if !block.is_empty() {
                    out.push(std::mem::take(&mut block));
                }
                fence = Some(open);
            }
            block.push(line);
        }
    }
    if !block.is_empty() {
        out.push(block);
    }
    out
}

/// `line` cut to `room` characters at its last space, and an ellipsis.
fn clipped(line: &str, room: usize) -> String {
    let head: String = line.chars().take(room).collect();
    let at = head.rfind(char::is_whitespace).filter(|at| *at > 0).unwrap_or(head.len());
    format!("{}\u{2026}", head[..at].trim_end())
}

/// A block that does not fit: its first lines, or for a fenced block its first lines inside the fence, which is closed again. A paragraph ends in an ellipsis.
fn cut(block: &[&str]) -> String {
    let fence = fence_open(block[0]);
    let (opening, rest) = if fence.is_some() { (Some(block[0]), &block[1..]) } else { (None, block) };
    let closed = fence.is_some_and(|f| rest.last().is_some_and(|l| fence_closes(l, f)));
    let content = if closed { &rest[..rest.len() - 1] } else { rest };
    let mut out: Vec<String> = opening.map(str::to_owned).into_iter().collect();
    let (mut room, mut said) = (PREVIEW_CHARS, 0);
    for line in content.iter().take(PREVIEW_LINES) {
        let n = line.chars().count();
        if n > room {
            out.push(if fence.is_some() { line.chars().take(room).collect() } else { clipped(line, room) });
            said += 1;
            break;
        }
        out.push((*line).to_owned());
        room -= n;
        said += 1;
    }
    match fence {
        Some((c, n)) => out.push(c.to_string().repeat(n)),
        None if said < content.len() => {
            if let Some(last) = out.last_mut().filter(|l| !l.ends_with('\u{2026}')) {
                last.push('\u{2026}');
            }
        }
        None => {}
    }
    out.join("\n")
}

/// The part of a long note the card shows before "Show all": whole blocks while they fit in [`PREVIEW_LINES`] lines and [`PREVIEW_CHARS`] characters, and the
/// first block cut to that when it alone does not. What is hidden is not in the card at all, so no box of it is cut through or lies under the button.
pub fn preview(source: &str) -> String {
    let (mut shown, mut lines, mut chars): (Vec<String>, usize, usize) = (Vec::new(), 0, 0);
    for (i, block) in blocks(source).iter().enumerate() {
        let size: usize = block.iter().map(|l| l.chars().count()).sum();
        let used = lines + usize::from(i > 0) + block.len();
        if used > PREVIEW_LINES || chars + size > PREVIEW_CHARS {
            if i == 0 {
                shown.push(cut(block));
            }
            break;
        }
        shown.push(block.join("\n"));
        (lines, chars) = (used, chars + size);
    }
    shown.join("\n\n")
}

/// A quiet text button inside a card: muted words, the hover fill, no keyboard.
fn quiet<H: ReviewHost>(p: &Pal, key: &'static str, words: String, tip: String, chevron: Option<&'static rune::Icon>, on_press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    leaves_keys(row().key(key).h(24.0).px(6.0).radius(rundr_ui::tokens::radius::SMALL).center_y().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label(tip.clone()).help(tip).child(text(words).font(UI).color(p.muted)).gap(2.0).children(chevron.map(|c| icon(c, 14.0).color(p.icon_muted))).on_press(on_press))
}

/// A thread of the request's discussion, read-only: nothing in it writes to the forge.
fn thread<H: ReviewHost>(v: &CV<H>, p: &Pal, at: Row, t: usize, here: bool) -> El {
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
            .px(12.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center_y()
            .fill(if here { p.layer2 } else { Color::TRANSPARENT })
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(unfold.clone())
            .help(unfold)
            .child(text(format!("\u{2713} {words}")).font(SMALL).color(p.muted).truncate().min_w(0.0).shrink().key("folded"));
        return leaves_keys(r).on_press(move |s: &mut H, tx: &mut Tx| {
            s.change_thread_fold(t);
            tx.blur();
        });
    }
    let first = e.thread.notes.first();
    let mut head = row().key("head").w_full().center_y().gap(8.0).min_h(20.0);
    if let Some(note) = first {
        head = head.child(byline(p, note, now_ms));
    }
    // Read-only, from the forge: its name, faint, so a thread is never taken for a note of the person's.
    head = head.child(text(forge_words(v)).font(SMALL).color(p.muted).single_line().key("forge"));
    if e.is_resolved() {
        head = head.child(text("Resolved").font(SMALL).color(p.muted).single_line().key("resolved"));
    }
    head = head.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    if e.is_resolved() {
        head = head.child(quiet(p, "fold", "Collapse".to_owned(), "Collapse the resolved thread".to_owned(), None, move |s: &mut H, _tx: &mut Tx| s.change_thread_fold(t)));
    }
    // A thread opens on a press (the cursor goes to it): it takes the wash under the pointer; a note card, which a press only places the cursor on, takes none.
    let mut c = leaves_keys(frame(p, at, here).hover(rundr_ui::tokens::colors(p.dark).surface(rundr_ui::tokens::Surface::Hover, rundr_ui::tokens::Ground::Layer1)).hover_motion(INSTANT, INSTANT).role("group").label(format!("{} discussion, {}, {who}", forge_words(v), state_word(e)))).on_press(move |s: &mut H, tx: &mut Tx| s.card_press(at, tx));
    c = c.child(head);
    if let Some(note) = first {
        // A long note shows its first words, not all of it: what is not shown is not drawn, so nothing is cut through (and nothing overlaps "Show all").
        let long = note.body.trim_end().lines().count() > PREVIEW_LINES || note.body.chars().count() > PREVIEW_CHARS;
        let whole = v.discuss.whole_open(t);
        let shown = if long && !whole { preview(&note.body) } else { note.body.clone() };
        c = c.child(markdown::<H>(p, &shown, &v.discuss.host));
        if long {
            let (words, chevron) = if whole { ("Show less", None) } else { ("Show more", Some(&ic::CHEVRON_DOWN)) };
            c = c.child(quiet(p, "whole", words.to_owned(), words.to_owned(), chevron, move |s: &mut H, _tx: &mut Tx| s.change_thread_whole(t)));
        }
    }
    let replies = e.replies();
    if replies > 0 {
        if v.discuss.replies_open(t) {
            for (n, note) in e.thread.notes.iter().enumerate().skip(1) {
                c = c.child(col().key(format!("reply-{n}")).w_full().gap(4.0).child(byline(p, note, now_ms)).child(markdown::<H>(p, &note.body, &v.discuss.host)));
            }
            c = c.child(quiet(p, "replies", "Hide replies".to_owned(), format!("Hide {}", replies_words(replies)), None, move |s: &mut H, _tx: &mut Tx| s.change_thread_replies(t)));
        } else {
            c = c.child(quiet(p, "replies", replies_words(replies), format!("Show {}", replies_words(replies)), Some(&ic::CHEVRON_DOWN), move |s: &mut H, _tx: &mut Tx| s.change_thread_replies(t)));
        }
    }
    c
}

fn forge_words<V: ReviewViews>(v: &Change<V>) -> &'static str {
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
