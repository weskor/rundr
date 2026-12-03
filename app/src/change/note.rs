//! Notes in the view: the selection of lines, the composer under the line that is written on, and the saved notes among
//! the rows. The rules (what a note anchors to, which note a `c` edits, what an empty note does) are `notes.rs`'s and
//! `select.rs`'s; this is the view's state around them, and the window's side of the keys.
use super::ext::*;

use rundr_settings::seq::Act;
use rundr_change::rows::Row;
use super::{ChangeView, Panel};
use rundr_change::ids;
use crate::state::Rundr;
use rune::{TextEdit, Tx};
// ---- the window's side -------------------------------------------------------------------------------------------------

impl Rundr {
    /// `c`, `C` and `e`: opens the composer on what the keys name. Says why when there is nothing to write on.
    pub(super) fn change_compose(&mut self, id: &str, whole_hunk: bool, only_existing: bool, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let picked = match v.writing.panel {
            Panel::Notes { active } => match v.listed_notes().get(active).copied() {
                Some(n) => match v.writing.notes.foreign_of(n) {
                    Some((sha, _)) => Err(format!("Written in commit {}: edit it there.", rundr_change::commits::short(&sha))),
                    None => v.note_target_of(n).map(|t| (t, Some(n))).ok_or_else(|| "No note to edit.".to_owned()),
                },
                None => Err("No note to edit.".to_owned()),
            },
            _ => v.note_target(whole_hunk),
        };
        let (target, existing) = match picked {
            Ok((target, existing)) if !only_existing || existing.is_some() => (target, existing),
            Ok(_) => return self.toast("Notes", "No note here. Press c to write one.", false, None),
            Err(message) => return self.toast("Notes", message, false, None),
        };
        v.writing.panel = Panel::None;
        let seed = v.compose_open(target, existing);
        let (f, h) = target.hunk();
        // The note (or the line) it is written under is where the screen goes.
        tx.scroll_into_view(ids::row_key(Row::Compose { f, h }));
        self.changes.note_edit = TextEdit::new(seed);
        self.changes.note_edit.focused = true;
        tx.focus(ids::COMPOSE_INPUT, false);
    }

    /// Add note (cmd-enter, ctrl-enter, the button): saves the text and closes the composer.
    pub fn change_compose_add(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let body = self.changes.note_edit.text.clone();
        let now = tx.clock();
        if let Some(v) = self.changes.get_mut(&id) {
            v.compose_save(&body, now);
        }
        self.changes.note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// Cancel and Escape: nothing is saved.
    pub fn change_compose_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id) {
            v.compose_cancel();
        }
        self.changes.note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// `d d`: deletes the note under the cursor, or the list's.
    pub(super) fn change_note_delete(&mut self, id: &str, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(id) else { return };
        let n = match v.writing.panel {
            Panel::Notes { active } => v.listed_notes().get(active).copied(),
            _ => v.note_at_cursor(),
        };
        let Some(n) = n else { return self.toast("Notes", "No note under the cursor to delete.", false, None) };
        if let Some((sha, _)) = self.changes.get(id).and_then(|v| v.writing.notes.foreign_of(n)) {
            return self.toast("Notes", format!("Written in commit {}: delete it there.", rundr_change::commits::short(&sha)), false, None);
        }
        let Some(v) = self.changes.get_mut(id) else { return };
        v.note_delete(n, now);
        if let Panel::Notes { active } = &mut v.writing.panel {
            *active = (*active).min(v.writing.notes.count().saturating_sub(1));
        }
    }

    /// The acts about the selection and the notes. Whether `act` was one.
    pub(super) fn change_note_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::SelectStart => {
                let said = self.changes.get_mut(id).and_then(|v| v.select_start().err());
                if let Some(message) = said {
                    self.toast("Selection", message, false, None);
                }
            }
            Act::SelectClear => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.writing.selection = None;
                }
            }
            Act::NoteLine => self.change_compose(id, false, false, tx),
            Act::NoteHunk => self.change_compose(id, true, false, tx),
            Act::NoteEdit => self.change_compose(id, false, true, tx),
            Act::NoteDelete => self.change_note_delete(id, tx),
            _ => return false,
        }
        true
    }

}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait NoteExt {
    /// `j` and `k` with a selection: the end that moves goes a line (in the split layout a row: the same half of the next row, or the other
    /// where the next row has none), and the cursor with it.
    fn select_move(&mut self, down: bool, tx: &mut Tx);
}

impl NoteExt for ChangeView {
    /// `j` and `k` with a selection: the end that moves goes a line (in the split layout a row: the same half of the next row, or the other
    /// where the next row has none), and the cursor with it.
    fn select_move(&mut self, down: bool, tx: &mut Tx) {
        let Some(sel) = self.writing.selection else { return };
        let moved = if self.split_file(sel.f as usize) {
            self.select_move_split(sel, down)
        } else {
            let lines = self.body.diff.files().get(sel.f as usize).and_then(|file| file.hunks.get(sel.h as usize)).map_or(0, |h| h.lines.len() as u32);
            let mut moved = sel.moved(down, lines);
            // A removed line that is drawn with its partner has no row: the end goes on to the next line that has.
            while self.line_hidden(moved.f as usize, moved.h as usize, moved.head as usize) {
                let next = moved.moved(down, lines);
                if next.head == moved.head {
                    break;
                }
                moved = next;
            }
            moved
        };
        self.writing.selection = Some(moved);
        if let Some(at) = self.line_row(moved.f, moved.h, moved.head) {
            self.move_to(at, tx);
        }
    }
}
