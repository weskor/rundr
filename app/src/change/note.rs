//! Notes in the view: the selection of lines, the composer under the line that is written on, and the saved notes among
//! the rows. The rules (what a note anchors to, which note a `c` edits, what an empty note does) are `notes.rs`'s and
//! `select.rs`'s; this is the view's state around them, and the window's side of the keys.

use super::keys::Act;
use super::notes::{Outcome, Scope};
use super::rows::{ComposeAt, Inserts, Placed, Row};
use super::select::Selection;
use super::{ChangeView, Panel, index_hunk, view};
use crate::state::Rundr;
use rune::{TextEdit, Tx};
use rundr_explain::model::{Note, NoteScope};
use rune_kit::diff::Side;

/// What a note is written on, in the kit's numbers for files and hunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Lines `start` to `end` of hunk `h` of file `f`.
    Lines { f: u32, h: u32, start: u32, end: u32 },
    /// The whole hunk.
    Hunk { f: u32, h: u32 },
}

impl Target {
    pub fn hunk(self) -> (u32, u32) {
        match self {
            Target::Lines { f, h, .. } | Target::Hunk { f, h } => (f, h),
        }
    }

    /// The line the note's row goes under: the last of its lines, or the hunk's header.
    pub fn after(self) -> Option<u32> {
        match self {
            Target::Lines { end, .. } => Some(end),
            Target::Hunk { .. } => None,
        }
    }

    pub fn scope(self) -> Scope {
        match self {
            Target::Lines { start, end, .. } => Scope::Lines { start, end },
            Target::Hunk { .. } => Scope::Hunk,
        }
    }
}

/// The open composer: what it writes on, and the note it edits (an index into the view's notes) when there is one there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compose {
    pub target: Target,
    pub existing: Option<usize>,
}

/// Where the open composer is, by what the diff holds rather than by row numbers, so it can be put back after the diff is read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposePlace {
    pub path: String,
    pub hunk_id: String,
    /// The id of the note it edits, when it edits one.
    pub existing: Option<String>,
}

impl ChangeView {
    /// Where note `note` sits in the rows: the kit's file and hunk, and how many lines the hunk has. `None` when its hunk is no
    /// longer in this diff.
    fn note_place(&self, note: &Note) -> Option<(u32, u32, u32)> {
        let f = self.diff.file_index(&note.path)?;
        let hunks = &self.diff.files().get(f)?.hunks;
        let index_file = super::index_file(&self.index, &self.file_map, f)?;
        let h = index_file.hunks.iter().position(|x| x.id == note.hunk_id)?;
        Some((f as u32, h as u32, hunks.get(h)?.lines.len() as u32))
    }

    /// Where the open composer `c` is, by the diff's own names. `None` when its hunk is not one the view can name.
    pub(super) fn compose_place(&self, c: Compose) -> Option<ComposePlace> {
        let (f, h) = c.target.hunk();
        let path = self.diff.files().get(f as usize)?.path().to_owned();
        let (_, hunk) = index_hunk(&self.index, &self.file_map, f as usize, h as usize)?;
        let existing = c.existing.and_then(|n| self.notes.get(n).map(|note| note.id.clone()));
        Some(ComposePlace { path, hunk_id: hunk.id.clone(), existing })
    }

    /// The composer `c` as it is in this view's diff at `place`: on the same lines of the same hunk, editing the same note. `None` when
    /// the hunk is not in this diff.
    pub(super) fn compose_placed(&self, c: Compose, place: &ComposePlace) -> Option<Compose> {
        let f = self.diff.file_index(&place.path)?;
        let h = super::index_file(&self.index, &self.file_map, f)?.hunks.iter().position(|x| x.id == place.hunk_id)?;
        let (f, h) = (f as u32, h as u32);
        let target = match c.target {
            Target::Lines { start, end, .. } => Target::Lines { f, h, start, end },
            Target::Hunk { .. } => Target::Hunk { f, h },
        };
        let existing = place.existing.as_ref().and_then(|id| self.notes.all().iter().position(|n| n.id == *id));
        Some(Compose { target, existing })
    }

    /// What goes among the diff's rows besides its lines: the request's threads, the saved notes, and the composer.
    pub(super) fn inserts(&self) -> Inserts {
        let notes = self
            .notes
            .all()
            .iter()
            .enumerate()
            .filter_map(|(n, note)| {
                let (f, h, lines) = self.note_place(note)?;
                let after = match (note.scope, note.line_idx) {
                    (NoteScope::Line, Some(first)) => Some(note.line_end.unwrap_or(first).max(first).min(lines.saturating_sub(1))),
                    _ => None,
                };
                Some(Placed { f, h, after, n: n as u32 })
            })
            .collect();
        let compose = self.compose.map(|c| {
            let (f, h) = c.target.hunk();
            ComposeAt { f, h, after: c.target.after(), editing: c.existing.map(|n| n as u32) }
        });
        Inserts { threads: self.discuss.inserts(), notes, compose }
    }

    /// Whether line `i` of hunk `h` of file `f` is in the selection.
    pub fn selected(&self, f: u32, h: u32, i: u32) -> bool {
        self.selection.is_some_and(|s| s.contains(f, h, i))
    }

    /// Whether a note covers line `i` of hunk `h` of file `f`: the line carries a note mark in the gutter.
    pub fn has_note(&self, f: usize, h: usize, i: u32) -> bool {
        index_hunk(&self.index, &self.file_map, f, h).is_some_and(|(_, hunk)| self.notes.find(hunk, Scope::Lines { start: i, end: i }).is_some() || self.notes.foreign_covers(&hunk.id, i))
    }

    /// Notes on a file of the diff, by the kit's number for it.
    pub fn notes_in_file(&self, f: usize) -> usize {
        self.diff.files().get(f).map_or(0, |file| self.notes.count_in_file(file.path()))
    }

    // ---- the selection ---------------------------------------------------------------------------

    /// `V`: a selection of the cursor's line (the same key again lets it go). The cursor has to be on a line of a hunk.
    pub fn select_start(&mut self) -> Result<(), String> {
        if self.selection.take().is_some() {
            return Ok(());
        }
        match self.row(self.cursor) {
            Some(Row::Line { f, h, i }) => {
                self.selection = Some(Selection::at(f, h, i));
                Ok(())
            }
            _ => Err("Put the cursor on a line of a hunk to select lines.".to_owned()),
        }
    }

    /// A press on a number of the line in row `row` (the old half's number is on `Side::Old`, every number of a unified row is the new
    /// side's): a selection of that line, or with Shift one that stretches to it.
    pub fn select_press(&mut self, row: usize, side: Side, shift: bool, tx: &mut Tx) {
        let Some(Row::Line { f, h, i }) = self.row(row) else { return };
        let line = if self.split_file(f as usize) { self.pair_at(f as usize, h as usize, i).on(side).unwrap_or(i) } else { i };
        self.selection = Some(Selection::press(self.selection, f, h, line, shift));
        self.rail.focus = false;
        self.move_to(row, tx);
    }

    /// `j` and `k` with a selection: the end that moves goes a line (in the split layout a row: the same half of the next row, or the other
    /// where the next row has none), and the cursor with it.
    pub fn select_move(&mut self, down: bool, tx: &mut Tx) {
        let Some(sel) = self.selection else { return };
        let moved = if self.split_file(sel.f as usize) {
            self.select_move_split(sel, down)
        } else {
            let lines = self.diff.files().get(sel.f as usize).and_then(|file| file.hunks.get(sel.h as usize)).map_or(0, |h| h.lines.len() as u32);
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
        self.selection = Some(moved);
        if let Some(at) = self.line_row(moved.f, moved.h, moved.head) {
            self.move_to(at, tx);
        }
    }

    /// The selection `sel` with its end one row down or up in the split layout, inside its hunk: it stops at the hunk's first and last row.
    fn select_move_split(&self, sel: Selection, down: bool) -> Selection {
        let (f, h) = (sel.f, sel.h);
        let Some(at) = self.line_row(f, h, sel.head) else { return sel };
        let pair = self.pair_at(f as usize, h as usize, sel.head);
        let side = if pair.old == Some(sel.head) && pair.new != Some(sel.head) { Side::Old } else { Side::New };
        let in_hunk = |r: &usize| matches!(self.rows[*r], Row::Line { f: rf, h: rh, .. } if (rf, rh) == (f, h));
        let next = if down { (at + 1..self.rows.len()).find(in_hunk) } else { (0..at).rev().find(in_hunk) };
        let Some(Row::Line { i, .. }) = next.map(|r| self.rows[r]) else { return sel };
        let there = self.pair_at(f as usize, h as usize, i);
        let other = if side == Side::Old { Side::New } else { Side::Old };
        Selection { head: there.on(side).or(there.on(other)).unwrap_or(i), ..sel }
    }

    // ---- notes ----------------------------------------------------------------------------------

    /// What `c` (or `C` with `whole_hunk`) writes on, and the note that is already there, which it edits: the selection, else the
    /// cursor's line, else (on a hunk's header or `C`) the hunk. On a saved note, that note.
    pub fn note_target(&self, whole_hunk: bool) -> Result<(Target, Option<usize>), String> {
        let hunk_note = |f: u32, h: u32| -> Result<(Target, Option<usize>), String> {
            let existing = index_hunk(&self.index, &self.file_map, f as usize, h as usize).and_then(|(_, hunk)| self.notes.find(hunk, Scope::Hunk));
            Ok((Target::Hunk { f, h }, existing))
        };
        let row = self.row(self.cursor).ok_or("Nothing to write a note on.")?;
        if let (Row::Saved { n, .. }, false) = (row, whole_hunk) {
            if let Some((sha, _)) = self.notes.foreign_of(n as usize) {
                return Err(format!("Written in commit {}: edit it there.", super::commits::short(&sha)));
            }
            return self.note_target_of(n as usize).map(|t| (t, Some(n as usize))).ok_or_else(|| "That note's hunk is not in this diff.".to_owned());
        }
        match (whole_hunk, self.selection, row) {
            (true, _, Row::Hunk { f, h } | Row::Line { f, h, .. } | Row::Saved { f, h, .. } | Row::Thread { f, h, .. }) => hunk_note(f, h),
            (true, ..) => Err("Put the cursor in a hunk to write a note on it.".to_owned()),
            (false, Some(sel), _) => {
                let (start, end) = sel.range();
                let target = Target::Lines { f: sel.f, h: sel.h, start, end };
                let existing = index_hunk(&self.index, &self.file_map, sel.f as usize, sel.h as usize).and_then(|(_, hunk)| self.notes.find(hunk, target.scope()));
                Ok((target, existing))
            }
            (false, None, Row::Line { f, h, i }) => {
                let target = Target::Lines { f, h, start: i, end: i };
                let existing = index_hunk(&self.index, &self.file_map, f as usize, h as usize).and_then(|(_, hunk)| self.notes.find(hunk, target.scope()));
                Ok((target, existing))
            }
            (false, None, Row::Hunk { f, h }) => hunk_note(f, h),
            _ => Err("Notes go on the lines of a hunk: put the cursor on one.".to_owned()),
        }
    }

    /// What note `n` is written on.
    pub fn note_target_of(&self, n: usize) -> Option<Target> {
        let note = self.notes.get(n)?;
        let (f, h, lines) = self.note_place(&note)?;
        Some(match (note.scope, note.line_idx) {
            (NoteScope::Line, Some(start)) => Target::Lines { f, h, start, end: note.line_end.unwrap_or(start).max(start).min(lines.saturating_sub(1)) },
            _ => Target::Hunk { f, h },
        })
    }

    /// The saved note under the cursor, if the cursor is on one.
    pub fn note_at_cursor(&self) -> Option<usize> {
        match self.row(self.cursor) {
            Some(Row::Saved { n, .. }) => Some(n as usize),
            _ => None,
        }
    }

    /// Opens the composer on `target`; the text it starts with is the body of the note it edits, or nothing. The cursor goes
    /// to the line that is written on when it is on the note being edited, whose row the composer takes.
    pub fn compose_open(&mut self, target: Target, existing: Option<usize>) -> String {
        let seed = existing.and_then(|n| self.notes.get(n)).map(|n| n.body.clone()).unwrap_or_default();
        self.compose = Some(Compose { target, existing });
        self.rebuild_rows();
        let (f, h) = target.hunk();
        // The row the cursor was on may have been the note's own, which is gone now.
        let on_compose = self.row(self.cursor).is_some_and(|r| matches!(r, Row::Compose { .. }));
        if on_compose && let Some(at) = self.line_row(f, h, target.after().unwrap_or(0)) {
            self.cursor = at;
        }
        seed
    }

    /// Escape or Cancel: nothing is saved.
    pub fn compose_cancel(&mut self) {
        if self.compose.take().is_some() {
            self.rebuild_rows();
        }
    }

    /// Add note: saves `body` where the composer is (an empty one deletes the note it edited). The selection goes.
    pub fn compose_save(&mut self, body: &str, now: f64) -> Option<Outcome> {
        let compose = self.compose.take()?;
        let (f, h) = compose.target.hunk();
        let outcome = match index_hunk(&self.index, &self.file_map, f as usize, h as usize) {
            Some((file, hunk)) => self.notes.commit(file, hunk, compose.target.scope(), compose.existing, body, now),
            None => Outcome::Nothing,
        };
        self.selection = None;
        self.rebuild_rows();
        Some(outcome)
    }

    /// `d d`: deletes note `n`. A cursor on it goes to the row above; one on a later note stays on that note, whose number
    /// moved down by one.
    pub fn note_delete(&mut self, n: usize, now: f64) -> bool {
        let on = self.row(self.cursor);
        if self.notes.delete(n, now).is_none() {
            return false;
        }
        let keep = match on {
            Some(Row::Saved { n: m, .. }) if m as usize == n => {
                self.cursor = self.cursor.saturating_sub(1);
                None
            }
            Some(Row::Saved { f, h, n: m }) if m as usize > n => Some(Row::Saved { f, h, n: m - 1 }),
            other => other,
        };
        self.rebuild_rows_keeping(keep);
        true
    }
}

// ---- the window's side -------------------------------------------------------------------------------------------------

impl Rundr {
    /// `c`, `C` and `e`: opens the composer on what the keys name. Says why when there is nothing to write on.
    pub(super) fn change_compose(&mut self, id: &str, whole_hunk: bool, only_existing: bool, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let picked = match v.panel {
            Panel::Notes { active } => match v.listed_notes().get(active).copied() {
                Some(n) => match v.notes.foreign_of(n) {
                    Some((sha, _)) => Err(format!("Written in commit {}: edit it there.", super::commits::short(&sha))),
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
        v.panel = Panel::None;
        let seed = v.compose_open(target, existing);
        let (f, h) = target.hunk();
        // The note (or the line) it is written under is where the screen goes.
        tx.scroll_into_view(view::row_key(Row::Compose { f, h }));
        self.change_note_edit = TextEdit::new(seed);
        self.change_note_edit.focused = true;
        tx.focus(view::COMPOSE_INPUT, false);
    }

    /// Add note (cmd-enter, ctrl-enter, the button): saves the text and closes the composer.
    pub fn change_compose_add(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let body = self.change_note_edit.text.clone();
        let now = tx.clock();
        if let Some(v) = self.changes.get_mut(&id) {
            v.compose_save(&body, now);
        }
        self.change_note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// Cancel and Escape: nothing is saved.
    pub fn change_compose_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id) {
            v.compose_cancel();
        }
        self.change_note_edit = TextEdit::new("");
        tx.blur();
        self.change_remember(tx);
    }

    /// `d d`: deletes the note under the cursor, or the list's.
    pub(super) fn change_note_delete(&mut self, id: &str, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(id) else { return };
        let n = match v.panel {
            Panel::Notes { active } => v.listed_notes().get(active).copied(),
            _ => v.note_at_cursor(),
        };
        let Some(n) = n else { return self.toast("Notes", "No note under the cursor to delete.", false, None) };
        if let Some((sha, _)) = self.changes.get(id).and_then(|v| v.notes.foreign_of(n)) {
            return self.toast("Notes", format!("Written in commit {}: delete it there.", super::commits::short(&sha)), false, None);
        }
        let Some(v) = self.changes.get_mut(id) else { return };
        v.note_delete(n, now);
        if let Panel::Notes { active } = &mut v.panel {
            *active = (*active).min(v.notes.count().saturating_sub(1));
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
                    v.selection = None;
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

    /// A press on a line's number (Shift extends): the line is selected. `side` is the half whose number it is.
    pub fn change_select_press(&mut self, row: usize, side: rune_kit::diff::Side, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let shift = tx.mods().shift;
        if let Some(v) = self.changes.get_mut(&id) {
            v.select_press(row, side, shift, tx);
        }
        self.change_remember(tx);
    }
}
