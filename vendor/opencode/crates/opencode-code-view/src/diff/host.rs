//! rundr's patch: what a host that keeps its own cursor, its own record of what was read and its own
//! way of opening unchanged lines needs of the diff's rows. Added by `vendor/opencode/patches`.

use std::collections::HashSet;
use std::ops::Range;

use rune::Tx;
use rune_kit::diff::Side;

use super::state::{DiffDocState, DiffRow};
use crate::fold::Fold;

/// What a row of the diff is, in the terms of the files the diff was built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowLoc {
    /// A file's header.
    File(usize),
    /// A file with no lines to show (binary, renamed or re-moded only).
    Note(usize),
    /// The "N unmodified lines" separator before hunk `gap` (the last one: after the last hunk).
    Gap { file: usize, gap: usize },
    /// An unchanged line opened between hunks, by its numbers.
    Ctx { file: usize, old: u32, new: u32 },
    /// Line `line` of hunk `hunk`.
    Line { file: usize, hunk: usize, line: usize },
    /// A split row: the removed line and the added one that sit side by side.
    Pair { file: usize, hunk: usize, del: usize, add: usize },
}

impl From<DiffRow> for RowLoc {
    fn from(r: DiffRow) -> Self {
        match r {
            DiffRow::File(f) => RowLoc::File(f as usize),
            DiffRow::Note(f) => RowLoc::Note(f as usize),
            DiffRow::Gap { f, gap } => RowLoc::Gap { file: f as usize, gap: gap as usize },
            DiffRow::Ctx { f, old, new } => RowLoc::Ctx { file: f as usize, old, new },
            DiffRow::Line { f, h, i } => RowLoc::Line { file: f as usize, hunk: h as usize, line: i as usize },
            DiffRow::Pair { f, h, del, add } => {
                RowLoc::Pair { file: f as usize, hunk: h as usize, del: del as usize, add: add as usize }
            }
        }
    }
}

impl RowLoc {
    /// Whether this row is the one the host's cursor names: a split row is the cursor's when either of its lines is.
    pub(crate) fn holds(self, row: RowLoc) -> bool {
        match (self, row) {
            (RowLoc::Line { file, hunk, line }, RowLoc::Pair { file: f, hunk: h, del, add }) => {
                file == f && hunk == h && (line == del || line == add)
            }
            (a, b) => a == b,
        }
    }
}

impl DiffDocState {
    /// How many rows the diff has built.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Row `r`.
    pub fn row_loc(&self, r: usize) -> Option<RowLoc> {
        self.rows.get(r).copied().map(RowLoc::from)
    }

    /// The row's element key: what the view scrolls to and a script finds it by.
    pub fn row_key(&self, r: usize) -> Option<&str> {
        self.keys.get(r).map(String::as_str)
    }

    /// The rows the last layout put in view.
    pub fn shown_rows(&self) -> Range<usize> {
        self.visible_rows.clone()
    }

    /// The row line `n` of `side` of file `file` is on.
    pub fn row_of_line(&self, file: usize, side: Side, n: u32) -> Option<usize> {
        self.row_of.get(&(file as u32, side, n)).map(|&r| r as usize)
    }

    /// The row of file `file`'s header.
    pub fn file_row(&self, file: usize) -> Option<usize> {
        let r = *self.file_rows.get(file)? as usize;
        matches!(self.rows.get(r), Some(DiffRow::File(f)) if *f as usize == file).then_some(r)
    }

    /// The row of the separator before hunk `gap` of `file`, while it shows.
    pub fn gap_row_of(&self, file: usize, gap: usize) -> Option<usize> {
        let first = *self.file_rows.get(file)? as usize;
        (first..self.rows.len())
            .take_while(|&r| self.rows[r].file() == file)
            .find(|&r| matches!(self.rows[r], DiffRow::Gap { gap: g, .. } if g as usize == gap))
    }

    /// The row `loc` is on, when it is shown.
    pub fn row_at(&self, loc: RowLoc) -> Option<usize> {
        match loc {
            RowLoc::File(f) => self.file_row(f),
            RowLoc::Gap { file, gap } => self.gap_row_of(file, gap),
            RowLoc::Note(f) => {
                let first = *self.file_rows.get(f)? as usize;
                (first..self.rows.len()).take_while(|&r| self.rows[r].file() == f).find(|&r| matches!(self.rows[r], DiffRow::Note(_)))
            }
            RowLoc::Ctx { file, new, .. } => self.row_of_line(file, Side::New, new),
            RowLoc::Line { file, hunk, line } => {
                let l = self.files.get(file)?.hunks.get(hunk)?.lines.get(line)?;
                let (side, n) = match (l.old, l.new) {
                    (Some(n), None) => (Side::Old, n),
                    (_, Some(n)) => (Side::New, n),
                    _ => return None,
                };
                self.row_of_line(file, side, n)
            }
            RowLoc::Pair { file, hunk, add, .. } => self.row_at(RowLoc::Line { file, hunk, line: add }),
        }
    }

    /// Lines of file `file`'s range `gap` shown under the hunk above and over the hunk below.
    pub fn gap_shown(&self, file: usize, gap: usize) -> Option<(u32, u32)> {
        let g = self.gaps.get(file)?.get(gap)?;
        Some(self.ui.get(file)?.folds.get(gap)?.shown(g.len))
    }

    /// Sets how many lines of file `file`'s range `gap` are shown at its two ends (all of them when they cover the range): the host
    /// opens lines by its own rule and tells the view what it did.
    pub fn set_gap_shown(&mut self, file: usize, gap: usize, top: u32, bottom: u32) -> bool {
        let Some(g) = self.gaps.get(file).and_then(|g| g.get(gap)).copied() else { return false };
        let next = if g.len.is_some_and(|n| top + bottom >= n) { Fold::Expanded } else { Fold::Folded { top, bottom } };
        let Some(fold) = self.ui.get_mut(file).and_then(|u| u.folds.get_mut(gap)) else { return false };
        if *fold == next {
            return false;
        }
        *fold = next;
        self.rebuild();
        true
    }

    /// The lines the host has read; their number's bar is drawn dimmer. True when this changed what is drawn.
    pub fn set_seen(&mut self, seen: HashSet<(usize, Side, u32)>) -> bool {
        let seen: HashSet<(u32, Side, u32)> = seen.into_iter().map(|(f, s, n)| (f as u32, s, n)).collect();
        if seen == self.seen {
            return false;
        }
        self.seen = seen;
        self.rev += 1;
        true
    }

    pub(crate) fn is_seen(&self, file: usize, side: Side, n: u32) -> bool {
        self.seen.contains(&(file as u32, side, n))
    }

    /// The row the host's cursor is on.
    pub fn mark(&self) -> Option<RowLoc> {
        self.mark
    }

    /// Whether the number of line `n` of `side` of file `file` is drawn as one the host has read.
    pub fn seen(&self, file: usize, side: Side, n: u32) -> bool {
        self.is_seen(file, side, n)
    }

    /// The row the host's cursor is on (`None`: it is not drawn). True when it moved.
    pub fn set_mark(&mut self, at: Option<RowLoc>) -> bool {
        if self.mark == at {
            return false;
        }
        self.mark = at;
        self.rev += 1;
        true
    }

    /// Whether row `r` is the one the host's cursor is on.
    pub(crate) fn marked(&self, r: usize) -> bool {
        match (self.mark, self.rows.get(r)) {
            (Some(m), Some(&row)) => m.holds(RowLoc::from(row)),
            _ => false,
        }
    }

    /// Scrolls row `r` into view, below the sticky header.
    pub fn reveal_row(&self, r: usize, tx: &mut Tx) {
        self.reveal_below_header(r as u32, tx);
    }
}
