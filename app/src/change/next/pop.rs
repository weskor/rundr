//! What floats over the `next` view: the notes of the change as a popover under the toolbar's "N notes" (OpenCode's list look: 12 pt corners, 32 pt rows,
//! the place faint in the code's face and the first line after it), the summary and the repository search as dialogs (`next::summary`, `next::grep`). The keys of
//! the notes' list are the view's (`j` `k` `Enter` `e` `d d` `Escape`), as they are for the dialog it replaces.

use super::super::layers::Panel;
use super::super::panels::{keyed, list_row};
use super::super::ChangeView;
use crate::state::Rundr;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_MED};
use rune::{El, Tx, col, row, text};
use opencode_ui::popup::Align;
use rune_kit::Kit;

/// The popover's width and the most height its rows take before they scroll.
const WIDTH: f32 = 440.0;
const LIST_MAX: f32 = 320.0;
const ROW: f32 = 32.0;

/// The panels over Review: the notes as a popover, the summary and the repository search as dialogs.
pub fn panels(s: &Rundr, v: &ChangeView, _k: &Kit, layer: &mut Vec<El>) {
    match v.panel {
        Panel::Notes { active } => notes(s, v, active, layer),
        Panel::Summary { active } => layer.extend(super::summary::dialog(s, v, super::pal(s), active)),
        Panel::Grep => super::grep::dialog(s, v, super::pal(s), layer),
        Panel::None => {}
    }
}

fn notes(s: &Rundr, v: &ChangeView, active: usize, layer: &mut Vec<El>) {
    let p: &'static Pal = super::pal(s);
    let nk = kit(p);
    let listed = v.listed_notes();
    let active = active.min(listed.len().saturating_sub(1));
    let mut rows: Vec<El> = Vec::new();
    for (pos, n) in listed.iter().copied().enumerate() {
        let Some((anchor, body)) = v.note_line(n) else { continue };
        let here = pos == active;
        let first = body.lines().next().unwrap_or("").to_owned();
        let mut r = list_row(nk, format!("notes-row-{pos}"), here)
            .h(ROW)
            .px(8.0)
            .gap(8.0)
            .fill(if here { p.row_active } else { rune::Color::TRANSPARENT })
            .hover(p.row_active)
            .label(format!("{anchor}: {body}"))
            .child(text(anchor).font(rune::TextStyle::new(12.0, 440.0).mono().lh(16.0)).color(p.muted).truncate_head().min_w(0.0).max_w(160.0).shrink().key("anchor"))
            .child(text(first).font(UI).color(p.text).truncate().min_w(0.0).grow(1.0).key("body"))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.change_jump_note(&id, n, tx);
                }
            });
        if v.note_unanchored(n) {
            r = r.child(text("unanchored").font(rune::TextStyle::new(11.0, 440.0).lh(16.0)).color(p.muted).single_line().key("unanchored"));
        }
        // Typed into an agent's terminal (`change::tellnotes`): a quiet mark, the same words as the card's.
        if v.notes.get(n).is_some_and(|note| note.told.is_some()) {
            r = r.child(text("sent to agent").font(rune::TextStyle::new(11.0, 440.0).lh(16.0)).color(p.muted).single_line().key("told"));
        }
        rows.push(r);
    }
    let count = listed.len();
    let title = if count == 1 { "1 note".to_owned() } else { format!("{count} notes") };
    let head = row().key("notes-head").w_full().h(36.0).px(14.0).center_y().child(text(title).font(UI_MED).color(p.text).single_line().key("notes-count"));
    let list = if rows.is_empty() {
        col().key("notes-empty").w_full().px(14.0).pb(14.0).child(text("No notes yet. Press c on a line to write one.").font(UI).color(p.muted))
    } else {
        crate::scrolls::area(p, "notes-list", crate::scrolls::Cue::List, keyed(col().w_full().max_h(LIST_MAX).min_h(0.0)), col().w_full().padding(6.0).gap(2.0).children(rows))
    };
    let mut actions = row().key("notes-actions").w_full().px(14.0).py(8.0).gap(8.0).center_y().justify_end();
    if count > 0 {
        if let Some(send) = s.change_front().and_then(|id| super::super::sendview::button(s, nk, id)) {
            actions = actions.child(send);
        }
        actions = actions.child(super::tell::button(p));
        actions = actions.child(super::frame::text_button(p, "export", "Export notes", true).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_export(tx)));
    }
    let content = col()
        .key("change-notes")
        .role("dialog")
        .label("Notes")
        .w(WIDTH)
        .child(head)
        .child(list)
        .children((count > 0).then_some(actions));
    super::list::under(s, p, "change-notes", "change-notes-trigger", Align::Start, "Notes", content, Rundr::change_panel_close, false, layer);
}
