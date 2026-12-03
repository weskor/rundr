use crate::notes::{Outcome, Scope};
use crate::rows::{ComposeAt, Inserts, Placed, Row};
use crate::select::Selection;
use crate::index_hunk;
use rundr_explain::model::{Note, NoteScope};
use rune_kit::diff::Side;
use crate::{Change, Views};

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

impl<V: Views> Change<V> {
    /// Where note `note` sits in the rows: the kit's file and hunk, and how many lines the hunk has. `None` when its hunk is no
    /// longer in this diff.
    pub fn note_place(&self, note: &Note) -> Option<(u32, u32, u32)> {
        let f = self.body.diff.file_index(&note.path)?;
        let hunks = &self.body.diff.files().get(f)?.hunks;
        let index_file = crate::index_file(&self.subject.index, &self.body.file_map, f)?;
        let h = index_file.hunks.iter().position(|x| x.id == note.hunk_id)?;
        Some((f as u32, h as u32, hunks.get(h)?.lines.len() as u32))
    }
    /// Where the open composer `c` is, by the diff's own names. `None` when its hunk is not one the view can name.
    pub fn compose_place(&self, c: Compose) -> Option<ComposePlace> {
        let (f, h) = c.target.hunk();
        let path = self.body.diff.files().get(f as usize)?.path().to_owned();
        let (_, hunk) = index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize)?;
        let existing = c.existing.and_then(|n| self.writing.notes.get(n).map(|note| note.id.clone()));
        Some(ComposePlace { path, hunk_id: hunk.id.clone(), existing })
    }
    /// The composer `c` as it is in this view's diff at `place`: on the same lines of the same hunk, editing the same note. `None` when
    /// the hunk is not in this diff.
    pub fn compose_placed(&self, c: Compose, place: &ComposePlace) -> Option<Compose> {
        let f = self.body.diff.file_index(&place.path)?;
        let h = crate::index_file(&self.subject.index, &self.body.file_map, f)?.hunks.iter().position(|x| x.id == place.hunk_id)?;
        let (f, h) = (f as u32, h as u32);
        let target = match c.target {
            Target::Lines { start, end, .. } => Target::Lines { f, h, start, end },
            Target::Hunk { .. } => Target::Hunk { f, h },
        };
        let existing = place.existing.as_ref().and_then(|id| self.writing.notes.all().iter().position(|n| n.id == *id));
        Some(Compose { target, existing })
    }
    /// What goes among the diff's rows besides its lines: the request's threads, the saved notes, and the composer.
    pub fn inserts(&self) -> Inserts {
        let notes = self
            .writing.notes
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
        let compose = self.writing.compose.map(|c| {
            let (f, h) = c.target.hunk();
            ComposeAt { f, h, after: c.target.after(), editing: c.existing.map(|n| n as u32) }
        });
        Inserts { threads: self.discuss.inserts(), notes, compose }
    }
    /// Whether a note covers line `i` of hunk `h` of file `f`: the line carries a note mark in the gutter.
    pub fn has_note(&self, f: usize, h: usize, i: u32) -> bool {
        index_hunk(&self.subject.index, &self.body.file_map, f, h).is_some_and(|(_, hunk)| self.writing.notes.find(hunk, Scope::Lines { start: i, end: i }).is_some() || self.writing.notes.foreign_covers(&hunk.id, i))
    }
    // ---- the selection ---------------------------------------------------------------------------
    /// `V`: a selection of the cursor's line (the same key again lets it go). The cursor has to be on a line of a hunk.
    pub fn select_start(&mut self) -> Result<(), String> {
        if self.writing.selection.take().is_some() {
            return Ok(());
        }
        match self.row(self.nav.cursor) {
            Some(Row::Line { f, h, i }) => {
                self.writing.selection = Some(Selection::at(f, h, i));
                Ok(())
            }
            _ => Err("Put the cursor on a line of a hunk to select lines.".to_owned()),
        }
    }
    /// The selection `sel` with its end one row down or up in the split layout, inside its hunk: it stops at the hunk's first and last row.
    pub fn select_move_split(&self, sel: Selection, down: bool) -> Selection {
        let (f, h) = (sel.f, sel.h);
        let Some(at) = self.line_row(f, h, sel.head) else { return sel };
        let pair = self.pair_at(f as usize, h as usize, sel.head);
        let side = if pair.old == Some(sel.head) && pair.new != Some(sel.head) { Side::Old } else { Side::New };
        let in_hunk = |r: &usize| matches!(self.body.rows[*r], Row::Line { f: rf, h: rh, .. } if (rf, rh) == (f, h));
        let next = if down { (at + 1..self.body.rows.len()).find(in_hunk) } else { (0..at).rev().find(in_hunk) };
        let Some(Row::Line { i, .. }) = next.map(|r| self.body.rows[r]) else { return sel };
        let there = self.pair_at(f as usize, h as usize, i);
        let other = if side == Side::Old { Side::New } else { Side::Old };
        Selection { head: there.on(side).or(there.on(other)).unwrap_or(i), ..sel }
    }
    // ---- notes ----------------------------------------------------------------------------------
    /// What `c` (or `C` with `whole_hunk`) writes on, and the note that is already there, which it edits: the selection, else the
    /// cursor's line, else (on a hunk's header or `C`) the hunk. On a saved note, that note.
    pub fn note_target(&self, whole_hunk: bool) -> Result<(Target, Option<usize>), String> {
        let hunk_note = |f: u32, h: u32| -> Result<(Target, Option<usize>), String> {
            let existing = index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize).and_then(|(_, hunk)| self.writing.notes.find(hunk, Scope::Hunk));
            Ok((Target::Hunk { f, h }, existing))
        };
        let row = self.row(self.nav.cursor).ok_or("Nothing to write a note on.")?;
        if let (Row::Saved { n, .. }, false) = (row, whole_hunk) {
            if let Some((sha, _)) = self.writing.notes.foreign_of(n as usize) {
                return Err(format!("Written in commit {}: edit it there.", crate::commits::short(&sha)));
            }
            return self.note_target_of(n as usize).map(|t| (t, Some(n as usize))).ok_or_else(|| "That note's hunk is not in this diff.".to_owned());
        }
        match (whole_hunk, self.writing.selection, row) {
            (true, _, Row::Line { f, h, .. } | Row::Saved { f, h, .. } | Row::Thread { f, h, .. }) => hunk_note(f, h),
            (true, ..) => Err("Put the cursor in a hunk to write a note on it.".to_owned()),
            (false, Some(sel), _) => {
                let (start, end) = sel.range();
                let target = Target::Lines { f: sel.f, h: sel.h, start, end };
                let existing = index_hunk(&self.subject.index, &self.body.file_map, sel.f as usize, sel.h as usize).and_then(|(_, hunk)| self.writing.notes.find(hunk, target.scope()));
                Ok((target, existing))
            }
            (false, None, Row::Line { f, h, i }) => {
                let target = Target::Lines { f, h, start: i, end: i };
                let existing = index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize).and_then(|(_, hunk)| self.writing.notes.find(hunk, target.scope()));
                Ok((target, existing))
            }
            _ => Err("Notes go on the lines of a hunk: put the cursor on one.".to_owned()),
        }
    }
    /// What note `n` is written on.
    pub fn note_target_of(&self, n: usize) -> Option<Target> {
        let note = self.writing.notes.get(n)?;
        let (f, h, lines) = self.note_place(&note)?;
        Some(match (note.scope, note.line_idx) {
            (NoteScope::Line, Some(start)) => Target::Lines { f, h, start, end: note.line_end.unwrap_or(start).max(start).min(lines.saturating_sub(1)) },
            _ => Target::Hunk { f, h },
        })
    }
    /// The saved note under the cursor, if the cursor is on one.
    pub fn note_at_cursor(&self) -> Option<usize> {
        match self.row(self.nav.cursor) {
            Some(Row::Saved { n, .. }) => Some(n as usize),
            _ => None,
        }
    }
    /// Opens the composer on `target`; the text it starts with is the body of the note it edits, or nothing. The cursor goes
    /// to the line that is written on when it is on the note being edited, whose row the composer takes.
    pub fn compose_open(&mut self, target: Target, existing: Option<usize>) -> String {
        let seed = existing.and_then(|n| self.writing.notes.get(n)).map(|n| n.body.clone()).unwrap_or_default();
        self.writing.compose = Some(Compose { target, existing });
        self.rebuild_rows();
        let (f, h) = target.hunk();
        // The row the cursor was on may have been the note's own, which is gone now.
        let on_compose = self.row(self.nav.cursor).is_some_and(|r| matches!(r, Row::Compose { .. }));
        if on_compose && let Some(at) = self.line_row(f, h, target.after().unwrap_or(0)) {
            self.nav.cursor = at;
        }
        seed
    }
    /// Escape or Cancel: nothing is saved.
    pub fn compose_cancel(&mut self) {
        if self.writing.compose.take().is_some() {
            self.rebuild_rows();
        }
    }
    /// Add note: saves `body` where the composer is (an empty one deletes the note it edited). The selection goes.
    pub fn compose_save(&mut self, body: &str, now: f64) -> Option<Outcome> {
        let compose = self.writing.compose.take()?;
        let (f, h) = compose.target.hunk();
        let outcome = match index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize) {
            Some((file, hunk)) => self.writing.notes.commit(file, hunk, compose.target.scope(), compose.existing, body, now),
            None => Outcome::Nothing,
        };
        self.writing.selection = None;
        self.rebuild_rows();
        Some(outcome)
    }
    /// `d d`: deletes note `n`. A cursor on it goes to the row above; one on a later note stays on that note, whose number
    /// moved down by one.
    pub fn note_delete(&mut self, n: usize, now: f64) -> bool {
        let on = self.row(self.nav.cursor);
        if self.writing.notes.delete(n, now).is_none() {
            return false;
        }
        let keep = match on {
            Some(Row::Saved { n: m, .. }) if m as usize == n => {
                self.nav.cursor = self.nav.cursor.saturating_sub(1);
                None
            }
            Some(Row::Saved { f, h, n: m }) if m as usize > n => Some(Row::Saved { f, h, n: m - 1 }),
            other => other,
        };
        self.rebuild_rows_keeping(keep);
        true
    }
}
