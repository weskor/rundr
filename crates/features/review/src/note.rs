//! Notes in the view: the selection of lines, the composer under the line that is written on, and the saved notes among
//! the rows. The rules (what a note anchors to, which note a `c` edits, what an empty note does) are `notes.rs`'s and
//! `select.rs`'s; this is the view's state around them, and the window's side of the keys.

use crate::prelude::*;
use rundr_settings::seq::Act;
use rundr_change::rows::Row;
use rundr_change::layers::Panel;
use rundr_change::ids;
use rune::{TextEdit, Tx};
// ---- the window's side -------------------------------------------------------------------------------------------------

pub trait NoteActs: ReviewHost {
    /// `c`, `C` and `e`: opens the composer on what the keys name. Says why when there is nothing to write on.
    fn change_compose(&mut self, id: &str, whole_hunk: bool, only_existing: bool, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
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
            Ok(_) => return self.toast("Notes", "No note here. Press c to write one.", false),
            Err(message) => return self.toast("Notes", &message, false),
        };
        v.writing.panel = Panel::None;
        let seed = v.compose_open(target, existing);
        let (f, h) = target.hunk();
        // The note (or the line) it is written under is where the screen goes.
        tx.scroll_into_view(ids::row_key(Row::Compose { f, h }));
        self.review_mut().note_edit = TextEdit::new(seed);
        self.review_mut().note_edit.focused = true;
        tx.focus(ids::COMPOSE_INPUT, false);
    }

    /// Add note (cmd-enter, ctrl-enter, the button): saves the text and closes the composer.
    fn change_compose_add(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let body = self.review_mut().note_edit.text.clone();
        let now = tx.clock();
        if let Some(v) = self.view_mut(&id) {
            v.compose_save(&body, now);
        }
        self.review_mut().note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// Cancel and Escape: nothing is saved.
    fn change_compose_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.view_mut(&id) {
            v.compose_cancel();
        }
        self.review_mut().note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// The note `d d` deletes (the notes list's active one, else the one under the cursor): its number, or why there is none.
    fn note_to_delete(&self, id: &str) -> Result<usize, String> {
        let v = self.view(id).ok_or("No Change view is shown.")?;
        let n = match v.writing.panel {
            Panel::Notes { active } => v.listed_notes().get(active).copied(),
            _ => v.note_at_cursor(),
        };
        let n = n.ok_or("No note under the cursor to delete.")?;
        match v.writing.notes.foreign_of(n) {
            Some((sha, _)) => Err(format!("Written in commit {}: delete it there.", rundr_change::commits::short(&sha))),
            None => Ok(n),
        }
    }

    /// The id of the note Delete would remove now: what the confirm asks about and carries, so that it can refuse when it is another note by then.
    fn note_delete_target(&self, id: &str) -> Result<String, String> {
        let n = self.note_to_delete(id)?;
        self.view(id).and_then(|v| v.writing.notes.get(n)).map(|note| note.id.clone()).ok_or_else(|| "No note under the cursor to delete.".to_owned())
    }

    /// Deletes the note `note_to_delete` names (the question was asked: see `change.note_delete`).
    fn change_note_delete(&mut self, id: &str, tx: &mut Tx) {
        let now = tx.clock();
        let n = match self.note_to_delete(id) {
            Ok(n) => n,
            Err(why) => return self.toast("Notes", &why, false),
        };
        let Some(v) = self.view_mut(id) else { return };
        v.note_delete(n, now);
        if let Panel::Notes { active } = &mut v.writing.panel {
            *active = (*active).min(v.writing.notes.count().saturating_sub(1));
        }
    }

    /// The acts about the selection and the notes. Whether `act` was one.
    fn change_note_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::SelectStart => {
                let said = self.view_mut(id).and_then(|v| v.select_start().err());
                if let Some(message) = said {
                    self.toast("Selection", &message, false);
                }
            }
            Act::SelectClear => {
                if let Some(v) = self.view_mut(id) {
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
impl<H: ReviewHost> NoteActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait NoteExt {
    /// `j` and `k` with a selection: the end that moves goes a line (in the split layout a row: the same half of the next row, or the other
    /// where the next row has none), and the cursor with it.
    fn select_move(&mut self, down: bool, tx: &mut Tx);
}

impl<V: ReviewViews> NoteExt for Change<V> {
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
