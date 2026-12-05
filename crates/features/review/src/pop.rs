//! What floats over the Changes view: the notes of the change as a popover under the toolbar's "N notes" (OpenCode's list look: 12 pt corners, 32 pt rows,
//! the place faint in the code's face and the first line after it), the summary and the repository search as dialogs (`summary`, `grep`). The keys of
//! the notes' list are the view's (`j` `k` `Enter` `e` `d d` `Escape`), as they are for the dialog it replaces.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_change::layers::Panel;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_MED};
use rune::{El, Tx, col, row, text};
use opencode_ui::popup::Align;
use rune_kit::Kit;
use rundr_ui::layout::{self, space};
use rune::{Color, Cursor, KeyEvent};

/// The popover's width and the most height its rows take before they scroll.
const WIDTH: f32 = 440.0;
const LIST_MAX: f32 = 320.0;
const ROW: f32 = 32.0;

/// The panels over Review: the notes as a popover, the summary and the repository search as dialogs.
pub fn panels<H: ReviewHost>(s: &H, v: &CV<H>, _k: &Kit, layer: &mut Vec<El>) {
    match v.writing.panel {
        Panel::Notes { active } => notes(s, v, active, layer),
        Panel::Summary { active } => layer.extend(crate::summary::dialog(s, v, crate::pal(s), active)),
        Panel::Grep => crate::grep::dialog(s, v, crate::pal(s), layer),
        Panel::None => {}
    }
}

fn notes<H: ReviewHost>(s: &H, v: &CV<H>, active: usize, layer: &mut Vec<El>) {
    let p: &'static Pal = crate::pal(s);
    let nk = kit(p);
    let listed = v.listed_notes();
    let active = active.min(listed.len().saturating_sub(1));
    let mut rows: Vec<El> = Vec::new();
    for (pos, n) in listed.iter().copied().enumerate() {
        let Some((anchor, body)) = v.note_line(n) else { continue };
        let here = pos == active;
        let first = body.lines().next().unwrap_or("").to_owned();
        // Two lines: the note's first words, then where it is and what became of it, in the sans (no mono in chrome): `parse.rs:10 \u{b7} Answered 3m ago`.
        let mut second = row().key("second").w_full().gap(6.0).center_y().min_w(0.0).child(text(anchor.clone()).font(ty::SMALL).color(p.muted).truncate_head().min_w(0.0).max_w(160.0).shrink().key("anchor"));
        if v.note_unanchored(n) {
            second = second.child(text("\u{b7} unanchored").font(ty::SMALL).color(p.muted).single_line().key("unanchored"));
        }
        // Sent to an agent (`change::tellnotes`): the same quiet line as the card's, in short: what became of it.
        let note = v.writing.notes.get(n);
        let id = note.as_ref().map(|note| note.id.clone());
        if let Some(record) = id.as_deref().and_then(|id| v.sends.for_note(id)) {
            if id.as_deref().is_some_and(|id| record.note_touched(id)) {
                second = second.child(row().key("touched").gap(4.0).center_y().child(rundr_ui::caveat::mark(nk, rundr_change::caveat::KEY_OUTDATED, "The code under this note changed")).child(text("Code changed").font(ty::SMALL).color(p.muted).single_line()));
            }
            second = second.child(row().key("send").shrink().min_w(0.0).child(crate::sends::line_short::<H>(v, p, "send-line", record)));
        } else if note.as_ref().is_some_and(|note| note.told.is_some()) {
            second = second.child(text("\u{b7} sent to agent").font(ty::SMALL).color(p.muted).single_line().key("told"));
        }
        let r = list_row(nk, format!("notes-row-{pos}"), here)
            .min_h(ROW + 12.0)
            .px(8.0)
            .py(6.0)
            .fill(if here { p.row_active } else { rune::Color::TRANSPARENT })
            .hover(p.row_active)
            .label(format!("{anchor}: {body}"))
            .child(col().key("lines").grow(1.0).min_w(0.0).gap(2.0).child(text(first).font(UI).color(p.text).truncate().min_w(0.0).key("body")).child(second))
            .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.change_jump_note(&id, n, tx);
                }
            });
        rows.push(r);
    }
    let count = listed.len();
    let title = if count == 1 { "1 note".to_owned() } else { format!("{count} notes") };
    let head = row().key("notes-head").w_full().h(36.0).px(14.0).center_y().child(text(title).font(UI_MED).color(p.text).single_line().key("notes-count"));
    let list = if rows.is_empty() {
        col().key("notes-empty").w_full().px(14.0).pb(14.0).child(text("No notes yet. Press c on a line to write one.").font(UI).color(p.muted))
    } else {
        rundr_ui::scrolls::area(p, "notes-list", rundr_ui::scrolls::Cue::List, keyed::<H>(col().w_full().max_h(LIST_MAX).min_h(0.0)), col().w_full().padding(6.0).gap(2.0).children(rows))
    };
    let mut actions = row().key("notes-actions").w_full().px(14.0).py(8.0).gap(8.0).center_y().justify_end();
    if count > 0 {
        if let Some(send) = s.change_front().and_then(|id| crate::sendview::button(s, nk, id)) {
            actions = actions.child(send);
        }
        actions = actions.child(crate::tell::button::<H>(p));
        actions = actions.child(rundr_ui::buttons::text_button(p, "export", "Export notes", true).on_press_tx(|s: &mut H, tx: &mut Tx| s.change_export(tx)));
    }
    let content = col()
        .key("change-notes")
        .role("dialog")
        .label("Notes")
        .w(WIDTH)
        .child(head)
        .children(v.sends.queues.iter().enumerate().map(|(n, q)| row().key(format!("notes-queue-row-{n}")).w_full().px(14.0).pb(8.0).child(crate::sends::queue_strip::<H>(s, p, q, n))))
        .child(list)
        .children((count > 0).then_some(actions));
    rundr_ui::list::under(s, p, "change-notes", "change-notes-trigger", Align::Start, "Notes", content, H::change_panel_close, false, layer);
}

/// A list the panel's keys act on. It takes the keyboard when the panel opens (`layers` puts it there) and hands every key to the view, whose keys `j`, `k`,
/// `Enter`, `e` and `d d` they are; Tab it leaves to the focus order.
pub(super) fn keyed<H: ReviewHost>(list: El) -> El {
    list.role("list").focusable(true).on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| s.change_key(ev, tx))
}

/// One row of a panel's list: `active` is the one the keys are on.
pub(super) fn list_row(k: &Kit, key: String, active: bool) -> El {
    row().key(key).w_full().min_h(layout::row::LIST).px(space::MD).gap(space::SM).items_center().radius(k.radius.md).fill(if active { k.c.layer_02 } else { Color::TRANSPARENT }).hover(k.c.hover).cursor(Cursor::Pointer).role("button")
}

/// What a `j`/`k` in a panel's list scrolls to.
pub fn notes_row_key(pos: usize) -> String {
    format!("notes-row-{pos}")
}
