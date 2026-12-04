//! rundr's patch: what a host that keeps its own cursor, its own record of what was read and its own
//! way of opening unchanged lines needs of the diff's rows. Added by `vendor/opencode/patches`.

use std::collections::{HashMap, HashSet};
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
    /// The one row of a hunk the host hides (see [`Quiet::folded`]).
    Fold { file: usize, hunk: usize },
    /// The signature of the hunk `gap` where it has no separator above it (see [`DiffDocState::set_signed`]).
    Label { file: usize, gap: usize },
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
            DiffRow::Fold { f, h } => RowLoc::Fold { file: f as usize, hunk: h as usize },
            DiffRow::Label { f, gap } => RowLoc::Label { file: f as usize, gap: gap as usize },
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
            RowLoc::Fold { file, hunk } => {
                let first = *self.file_rows.get(file)? as usize;
                (first..self.rows.len()).take_while(|&r| self.rows[r].file() == file).find(|&r| matches!(self.rows[r], DiffRow::Fold { h, .. } if h as usize == hunk))
            }
            RowLoc::Label { file, gap } => {
                let first = *self.file_rows.get(file)? as usize;
                (first..self.rows.len()).take_while(|&r| self.rows[r].file() == file).find(|&r| matches!(self.rows[r], DiffRow::Label { gap: g, .. } if g as usize == gap))
            }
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

/// What the host draws other than the diff's lines as they are (whitespace-only changes hidden, test files not listed): by (file, hunk, line)
/// and (file, hunk), as the host numbers them, which are the files' own indexes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quiet {
    /// Lines with no row of their own: the removed half of a pair of changes that are whitespace only.
    pub gone: HashSet<(usize, usize, usize)>,
    /// Lines drawn as unchanged lines, with the old number they are drawn with (`None`: their own).
    pub plain: HashMap<(usize, usize, usize), Option<u32>>,
    /// Hunks drawn as one row, with how many changed lines each holds.
    pub folded: HashMap<(usize, usize), usize>,
}

/// What the host asked of the rows, kept in the state (see [`DiffDocState::set_hidden_files`], [`DiffDocState::set_quiet`] and
/// [`DiffDocState::set_signed`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct HostRows {
    pub(crate) hidden_files: HashSet<usize>,
    pub(crate) quiet: Quiet,
    pub(crate) signed: HashSet<(usize, usize)>,
    /// A doc of hunk lines alone (an excerpt): no separators, no unchanged lines opened between hunks.
    pub(crate) bare: bool,
    /// Added to the file number in the rows' keys (`df<file + key_base>…`).
    pub(crate) key_base: usize,
    /// Inside [`DiffDocState::batch`]: whether a setter asked for the rows to be built.
    pub(crate) defer: Option<bool>,
    /// How many times the rows were built.
    pub(crate) rebuilds: u64,
}

impl DiffDocState {
    /// Runs `f`, which may call any of the setters that change the rows (`set_gap_shown`, `set_collapsed`, `set_hidden_files`, `set_quiet`,
    /// `set_signed`, `set_mode`, `reveal`, ...), and builds the rows once when it ends, if any of them asked. Each setter builds the whole doc on
    /// its own, so a host that sets the folds of every range of a large change one by one builds it once per range. The rows are those of
    /// before `f` until it ends: do not read them inside it. A `batch` inside a `batch` is part of the outer one.
    pub fn batch<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.host.defer.is_some() {
            return f(self);
        }
        self.host.defer = Some(false);
        let out = f(self);
        if self.host.defer.take() == Some(true) {
            self.rebuild();
        }
        out
    }

    /// How many times the rows were built, by any setter that changes them.
    pub fn rebuilds(&self) -> u64 {
        self.host.rebuilds
    }

    /// A doc of the hunks' lines alone, with no separators (an excerpt of a walkthrough), whose rows' keys count files from `key_base`. Set before the
    /// first rows are used; True when this changed the rows.
    pub fn set_bare(&mut self, key_base: usize) -> bool {
        if self.host.bare && self.host.key_base == key_base {
            return false;
        }
        self.host.bare = true;
        self.host.key_base = key_base;
        self.rebuild();
        true
    }

    /// The files that have no rows at all (not their header, not their lines). True when this changed the rows.
    pub fn set_hidden_files(&mut self, files: HashSet<usize>) -> bool {
        if self.host.hidden_files == files {
            return false;
        }
        self.host.hidden_files = files;
        self.rebuild();
        true
    }

    /// How the host wants changes drawn: see [`Quiet`]. True when this changed the rows.
    pub fn set_quiet(&mut self, quiet: Quiet) -> bool {
        if self.host.quiet == quiet {
            return false;
        }
        self.host.quiet = quiet;
        self.rebuild();
        true
    }

    /// The hunks (file, hunk) that have a signature to show (`DiffViewer::gap_hint`): one that has no separator above it gets a row for it.
    /// True when this changed the rows.
    pub fn set_signed(&mut self, signed: HashSet<(usize, usize)>) -> bool {
        if self.host.signed == signed {
            return false;
        }
        self.host.signed = signed;
        self.rebuild();
        true
    }
}
