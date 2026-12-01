//! The Review buffer as data, pure. A diff becomes one flat list of rows (file, hunk, collapsed bar, revealed
//! unchanged line, changed line); every motion and every search step is a function from the rows and a cursor
//! index to a new cursor index. Nothing here draws or touches the window. Port of
//! `tools/explain-mr/src/renderer/review/rows.ts`.
//!
//! The rows come from the kit's [`DiffState`] (its files, which are collapsed, how many lines of each unchanged
//! range are still hidden) and [`Reveals`], the app's own record of how many lines of each range were opened from
//! the top and from the bottom: the kit keeps that private and tells only the count still hidden.

use super::split::Mates;
use rundr_explain::model::Marker;
use rundr_explain::whitespace::{self, Ws};
use rune_kit::diff::{DiffState, Expand, FileDiff, FileStatus, Hunk, Line, LineKind};
use std::collections::HashSet;
use std::borrow::Cow;

/// Rows kept between the cursor and the top or bottom edge of the view.
pub const SCROLL_MARGIN: usize = 4;

/// One row of the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// A file's header.
    File(u32),
    /// A file with no lines to show: binary, or only renamed or re-moded.
    Note(u32),
    /// The "N lines collapsed" bar for the unchanged range before hunk `gap` (the last one: after the last hunk).
    Bar { f: u32, gap: u32 },
    /// An unchanged line opened from the range before hunk `gap`, by its old and new numbers.
    Ctx { f: u32, gap: u32, old: u32, new: u32 },
    /// A hunk's header: the signature of what it is in, or `path:line`.
    Hunk { f: u32, h: u32 },
    /// Line `i` of hunk `h`.
    Line { f: u32, h: u32, i: u32 },
    /// A saved note (note `n` of the view's notes) under the line or the hunk header it is on.
    Saved { f: u32, h: u32, n: u32 },
    /// The composer, under the line or the hunk header it writes on.
    Compose { f: u32, h: u32 },
    /// A thread of the request's discussion (thread `t` of the view's list, see `discuss`) under the line it is on, read-only.
    Thread { f: u32, h: u32, t: u32 },
    /// Line `no` (from 1) of a whole file open in the file buffer. The buffer's rows replace the diff's while it is open.
    Code { no: u32 },
    /// A hunk whose every change is whitespace only, folded to one bar while "hide whitespace changes" is on; it opens like the bar of
    /// unmodified lines (see [`Quiet`]).
    Ws { f: u32, h: u32 },
    /// The bar at the end of the buffer while "hide test files" is on and there are test files: "12 test files hidden · show". It belongs to no file.
    HiddenTests { n: u32 },
}

impl Row {
    /// The file the row belongs to, as the kit's state numbers them. A line of the file buffer has none (`usize::MAX`).
    pub fn file(self) -> usize {
        match self {
            Row::File(f) | Row::Note(f) | Row::Bar { f, .. } | Row::Ctx { f, .. } | Row::Hunk { f, .. } | Row::Ws { f, .. } | Row::Line { f, .. } | Row::Saved { f, .. } | Row::Thread { f, .. } | Row::Compose { f, .. } => f as usize,
            Row::Code { .. } | Row::HiddenTests { .. } => usize::MAX,
        }
    }
}

/// Lines opened at the top and at the bottom of each unchanged range of each file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reveals {
    files: Vec<Vec<(u32, u32)>>,
}

impl Reveals {
    pub fn new(files: &[FileDiff]) -> Reveals {
        Reveals { files: files.iter().map(|f| vec![(0, 0); f.hunks.len() + 1]).collect() }
    }

    /// The lines opened at the top and at the bottom of the range before hunk `gap` of file `f`.
    pub fn get(&self, f: usize, gap: usize) -> (u32, u32) {
        self.files.get(f).and_then(|g| g.get(gap)).copied().unwrap_or((0, 0))
    }

    /// Opens more of the range before hunk `gap` of file `f` through the kit, and records which end it grew from
    /// (the kit's own rule: `Up` grows the lines above the hunk below the range, everything else grows the lines
    /// under the hunk above it). Whether any line opened: nothing does without the file's whole text.
    pub fn expand(&mut self, diff: &mut DiffState, f: usize, gap: usize, how: Expand) -> bool {
        let before = diff.hidden(f, gap).unwrap_or(0);
        diff.expand(f, gap, how);
        let moved = before.saturating_sub(diff.hidden(f, gap).unwrap_or(0));
        if moved == 0 {
            return false;
        }
        let last = diff.files().get(f).is_some_and(|file| gap == file.hunks.len());
        if let Some(slot) = self.files.get_mut(f).and_then(|g| g.get_mut(gap)) {
            if how == Expand::Up && !last {
                slot.1 += moved;
            } else {
                slot.0 += moved;
            }
        }
        true
    }

    /// Lines opened at the top of the range before hunk `gap` of file `f` (under the hunk above it).
    fn top(&self, f: usize, gap: usize) -> u32 {
        self.get(f, gap).0
    }
}

/// The first line number a hunk covers on one side (the line after its start when it covers none), and one past its last.
fn side(start: u32, count: u32) -> (u32, u32) {
    let first = if count == 0 { start.saturating_add(1) } else { start.max(1) };
    (first, first.saturating_add(count))
}

fn spans(h: &Hunk) -> ((u32, u32), (u32, u32)) {
    (side(h.old_start, h.old_count), side(h.new_start, h.new_count))
}

/// Where a saved note goes among the rows of a hunk: under line `after` of hunk `h` of file `f`, or under the hunk's
/// header (`None`). `n` is the note's index in the view's notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub f: u32,
    pub h: u32,
    pub after: Option<u32>,
    pub n: u32,
}

/// Where a thread of the request's discussion goes: under line `after` of hunk `h` of file `f`. `t` is its index in the view's threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadAt {
    pub f: u32,
    pub h: u32,
    pub after: u32,
    pub t: u32,
}

/// Where the composer is: the same, and the note it is editing, whose own row it takes the place of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComposeAt {
    pub f: u32,
    pub h: u32,
    pub after: Option<u32>,
    pub editing: Option<u32>,
}

/// What is among a hunk's rows besides its lines: the request's threads, the saved notes and the composer.
#[derive(Clone, Debug, Default)]
pub struct Inserts {
    pub threads: Vec<ThreadAt>,
    pub notes: Vec<Placed>,
    pub compose: Option<ComposeAt>,
}

impl Inserts {
    /// Whether a note, or the composer, is in hunk `h` of file `f`.
    fn has_hunk(&self, f: u32, h: u32) -> bool {
        self.notes.iter().any(|p| (p.f, p.h) == (f, h)) || self.threads.iter().any(|p| (p.f, p.h) == (f, h)) || self.compose.is_some_and(|c| (c.f, c.h) == (f, h))
    }

    /// The rows that go under line `after` (or the header) of hunk `h` of file `f`: the request's threads, its notes in their order, then the
    /// composer. A note being edited has no row of its own while the composer is there.
    fn rows_at(&self, f: u32, h: u32, after: Option<u32>, out: &mut Vec<Row>) {
        let editing = self.compose.and_then(|c| c.editing);
        if let Some(line) = after {
            out.extend(self.threads.iter().filter(|p| (p.f, p.h, p.after) == (f, h, line)).map(|p| Row::Thread { f, h, t: p.t }));
        }
        out.extend(self.notes.iter().filter(|p| (p.f, p.h, p.after) == (f, h, after) && Some(p.n) != editing).map(|p| Row::Saved { f, h, n: p.n }));
        if self.compose.is_some_and(|c| (c.f, c.h, c.after) == (f, h, after)) {
            out.push(Row::Compose { f, h });
        }
    }
}

/// What "hide whitespace changes" does to the rows. Per file and hunk (as the kit numbers them), what each line is (see
/// [`whitespace::classify`]); the hunks that were opened by hand stay as they are. A removed line that has a partner is not a
/// row: its added partner is drawn alone, as an unchanged line. A hunk whose every change is whitespace only is one [`Row::Ws`]
/// bar unless it is open, or has a note or the composer in it.
pub struct Quiet<'a> {
    pub classes: &'a [Vec<Vec<Ws>>],
    pub open: &'a HashSet<(u32, u32)>,
}

impl Quiet<'_> {
    fn of(&self, f: usize, h: usize) -> &[Ws] {
        self.classes.get(f).and_then(|hunks| hunks.get(h)).map_or(&[], Vec::as_slice)
    }

    /// Whether line `i` of hunk `h` of file `f` is a removed line that is drawn with its partner, so it has no row.
    pub fn hidden(&self, diff: &DiffState, f: usize, h: usize, i: usize) -> bool {
        let removed = diff.files().get(f).and_then(|file| file.hunks.get(h)).and_then(|hunk| hunk.lines.get(i)).is_some_and(|l| l.kind == LineKind::Removed);
        removed && matches!(self.of(f, h).get(i), Some(Ws::Pair(_)))
    }

    /// How many changed lines a hunk has when every one of them is whitespace only; `None` when any is a real change (or it has none).
    pub fn only(&self, diff: &DiffState, f: usize, h: usize) -> Option<usize> {
        let hunk = diff.files().get(f).and_then(|file| file.hunks.get(h))?;
        let changed = hunk.lines.iter().filter(|l| l.kind != LineKind::Context).count();
        let quiet = self.of(f, h).iter().filter(|w| **w != Ws::No).count();
        (quiet > 0 && quiet == changed).then_some(quiet)
    }
}

/// What each line of the kit's hunk `hunk` is under "hide whitespace changes": the same rule as the index's
/// ([`whitespace::classify_hunk`]), over the kit's own lines.
pub fn classify_kit(hunk: &Hunk) -> Vec<Ws> {
    let lines: Vec<(Marker, &str)> = hunk
        .lines
        .iter()
        .map(|l| {
            let marker = match l.kind {
                LineKind::Added => Marker::Add,
                LineKind::Removed => Marker::Del,
                LineKind::Context => Marker::Context,
            };
            (marker, l.text.as_str())
        })
        .collect();
    whitespace::classify(&lines)
}

/// Every row of `diff`: under each file's header, unless it is collapsed, each unchanged range before a hunk (lines
/// opened under the hunk above, the bar for what is still hidden, the hunk's header, lines opened above the hunk)
/// and the hunk's lines; after the last hunk, the range to the end of the file when its length is known.
#[cfg(test)]
pub fn build(diff: &DiffState, reveals: &Reveals) -> Vec<Row> {
    build_with(diff, reveals, &Inserts::default(), None, None, &HashSet::new())
}

/// [`build`] with the saved notes and the composer among the rows of the hunks, and, with `quiet`, whitespace-only changes hidden. With `split`
/// a file that is drawn split has one row for a removed line and the added line beside it (see [`Mates`]), named by the added one; the rows of
/// every other file are the unified layout's. The files in `skip` (the kit's numbers) have no rows, and when there are any the last row is the bar
/// that says how many are not listed ([`Row::HiddenTests`]).
pub fn build_with(diff: &DiffState, reveals: &Reveals, inserts: &Inserts, quiet: Option<&Quiet>, split: Option<&Mates>, skip: &HashSet<u32>) -> Vec<Row> {
    build_rows(diff, reveals, inserts, quiet, split, skip, true)
}

/// [`build_with`] for the `next` view (`change::next`), which draws no row for a hunk's header: what the header said is in the bar of unchanged lines above
/// the hunk, or, where there is none, in a label row the code view draws and the cursor never stops on. Hunk-level notes stand where the header was, before
/// the hunk's first line. Whitespace-only changes (`quiet`) and test files (`skip`) are hidden as in the classic view, but the bar that says how many test
/// files are hidden is the toolbar's (`next::review`), not a row.
pub fn build_next(diff: &DiffState, reveals: &Reveals, inserts: &Inserts, quiet: Option<&Quiet>, split: Option<&Mates>, skip: &HashSet<u32>) -> Vec<Row> {
    build_rows(diff, reveals, inserts, quiet, split, skip, false)
}

fn build_rows(diff: &DiffState, reveals: &Reveals, inserts: &Inserts, quiet: Option<&Quiet>, split: Option<&Mates>, skip: &HashSet<u32>, hunk_rows: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    for (f, file) in diff.files().iter().enumerate() {
        let fu = f as u32;
        // A hidden file (see `kinds`) has no row at all: not its header, not its lines.
        if skip.contains(&fu) {
            continue;
        }
        rows.push(Row::File(fu));
        if diff.collapsed(f) {
            continue;
        }
        if file.hunks.is_empty() {
            rows.push(Row::Note(fu));
            continue;
        }
        let (mut old, mut new) = (1u32, 1u32);
        for gap in 0..=file.hunks.len() {
            let (top, bottom) = reveals.get(f, gap);
            let hidden = diff.hidden(f, gap);
            let ctx = |k: u32| Row::Ctx { f: fu, gap: gap as u32, old: old + k, new: new + k };
            rows.extend((0..top).map(ctx));
            if hidden.is_some_and(|n| n > 0) {
                rows.push(Row::Bar { f: fu, gap: gap as u32 });
            }
            // A hunk of whitespace-only changes is one bar, unless something of the person's is in it.
            let folded = gap < file.hunks.len() && quiet.is_some_and(|q| q.only(diff, f, gap).is_some() && !q.open.contains(&(fu, gap as u32)) && !inserts.has_hunk(fu, gap as u32));
            if gap < file.hunks.len() {
                if hunk_rows || folded {
                    rows.push(if folded { Row::Ws { f: fu, h: gap as u32 } } else { Row::Hunk { f: fu, h: gap as u32 } });
                }
                if !folded {
                    inserts.rows_at(fu, gap as u32, None, &mut rows);
                }
            }
            if let Some(hidden) = hidden {
                let len = hidden + top + bottom;
                rows.extend((len - bottom.min(len)..len).map(ctx));
            }
            let Some(h) = file.hunks.get(gap) else { break };
            if !folded {
                if let Some(mates) = split.filter(|m| m.splits(f)) {
                    for pair in mates.rows(h, f, gap) {
                        rows.push(Row::Line { f: fu, h: gap as u32, i: pair.anchor() });
                        for line in pair.lines() {
                            inserts.rows_at(fu, gap as u32, Some(line), &mut rows);
                        }
                    }
                } else {
                    for i in 0..h.lines.len() as u32 {
                        if !quiet.is_some_and(|q| q.hidden(diff, f, gap, i as usize)) {
                            rows.push(Row::Line { f: fu, h: gap as u32, i });
                        }
                        inserts.rows_at(fu, gap as u32, Some(i), &mut rows);
                    }
                }
            }
            let ((_, old_end), (_, new_end)) = spans(h);
            (old, new) = (old_end, new_end);
        }
    }
    if !skip.is_empty() && hunk_rows {
        rows.push(Row::HiddenTests { n: skip.len() as u32 });
    }
    rows
}

/// The line numbers a bar stands for, first and last (the new side's; the old side's in a deleted file): the unchanged
/// range before hunk `gap` of file `f` less the lines already opened at its two ends. `None` when none is left to open
/// or its length is not known.
pub fn bar_range(diff: &DiffState, reveals: &Reveals, f: usize, gap: usize) -> Option<(u32, u32)> {
    let file = diff.files().get(f)?;
    let hidden = diff.hidden(f, gap).filter(|n| *n > 0)?;
    let old_side = file.status == FileStatus::Deleted;
    // Where the range starts: the line after the hunk above it, or the file's first.
    let start = match gap.checked_sub(1).and_then(|g| file.hunks.get(g)) {
        Some(above) => {
            let (old, new) = spans(above);
            if old_side { old.1 } else { new.1 }
        }
        None => 1,
    };
    let first = start + reveals.top(f, gap);
    Some((first, first + hidden - 1))
}

/// The paths that start folded to their file row: deleted files, lockfiles and binary files.
pub fn initially_collapsed(file: &FileDiff, is_lock: bool) -> bool {
    file.status == FileStatus::Deleted || file.binary || is_lock
}

// ---------------------------------------------------------------------------------------------
// Text

/// What a hunk header shows: the signature git found above it, or `path:line` when it found none (a hunk at the
/// top of a file, or in a language git has no pattern for). Never the `@@` numbers.
pub fn hunk_title(section: &str, path: &str, line: u32) -> String {
    let section = section.trim();
    if section.is_empty() { format!("{path}:{line}") } else { section.to_owned() }
}

/// The line `path:line` names for a hunk: where it starts on the new side, on the old side for a deleted file.
pub fn hunk_line(file: &FileDiff, h: &Hunk) -> u32 {
    let ((old_first, _), (new_first, _)) = spans(h);
    if file.status == FileStatus::Deleted { old_first } else { new_first }
}

/// The number a line row shows in the gutter on the new side, else on the old (a removed line).
pub fn line_number(l: &Line) -> u32 {
    l.new.or(l.old).unwrap_or(0)
}

/// What the status line says about the cursor: `file 3 of 26 · hunk 7 of 41 · line 212`. `counted` is how many of the hunks count toward the figures
/// (the sub-bar's "of 3 hunks"): where it is fewer than all of them (a lock file's, a deleted file's) the hunk says so, `hunk 1 of 5 (3 counted)`.
pub fn position(diff: &DiffState, rows: &[Row], cursor: usize, counted: usize) -> String {
    let Some(&row) = rows.get(cursor) else { return String::new() };
    // A line of a whole-file buffer belongs to no file of the diff: the buffer says where the cursor is.
    if matches!(row, Row::Code { .. } | Row::HiddenTests { .. }) {
        return String::new();
    }
    let files = diff.files();
    let f = row.file();
    let total: usize = files.iter().map(|f| f.hunks.len()).sum();
    let before: usize = files.iter().take(f).map(|f| f.hunks.len()).sum();
    let mut out = format!("file {} of {}", f + 1, files.len());
    let hunk = match row {
        Row::Hunk { h, .. } | Row::Ws { h, .. } | Row::Line { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => Some(h as usize),
        Row::Bar { gap, .. } | Row::Ctx { gap, .. } => Some(gap as usize).filter(|g| *g < files[f].hunks.len()),
        Row::File(_) | Row::Note(_) | Row::Code { .. } | Row::HiddenTests { .. } => None,
    };
    if let Some(h) = hunk {
        out.push_str(&format!(" \u{b7} hunk {} of {total}", before + h + 1));
        if counted != total {
            out.push_str(&format!(" ({counted} counted)"));
        }
    }
    match row {
        Row::Line { h, i, .. } => {
            if let Some(l) = files[f].hunks.get(h as usize).and_then(|h| h.lines.get(i as usize)) {
                out.push_str(&format!(" \u{b7} line {}", line_number(l)));
            }
        }
        Row::Ctx { new, .. } => out.push_str(&format!(" \u{b7} line {new}")),
        Row::Saved { .. } => out.push_str(" \u{b7} note"),
        Row::Thread { .. } => out.push_str(" \u{b7} thread"),
        _ => {}
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Motions. `count` is the number of rows in the buffer; an empty buffer keeps the cursor at 0.

fn clamp(count: usize, index: usize) -> usize {
    index.min(count.saturating_sub(1))
}

pub fn line_down(count: usize, cursor: usize) -> usize {
    clamp(count, cursor + 1)
}

pub fn line_up(count: usize, cursor: usize) -> usize {
    clamp(count, cursor.saturating_sub(1))
}

/// `Ctrl-d`: half of the visible rows, at least one.
pub fn half_page_down(count: usize, cursor: usize, page_rows: usize) -> usize {
    clamp(count, cursor + (page_rows / 2).max(1))
}

pub fn half_page_up(count: usize, cursor: usize, page_rows: usize) -> usize {
    clamp(count, cursor.saturating_sub((page_rows / 2).max(1)))
}

pub fn to_bottom(count: usize) -> usize {
    count.saturating_sub(1)
}

/// The first row after `cursor` where `test` holds, or `cursor` when there is none.
fn seek_forward(rows: &[Row], cursor: usize, test: impl Fn(Row) -> bool) -> usize {
    (cursor + 1..rows.len()).find(|&i| test(rows[i])).unwrap_or_else(|| clamp(rows.len(), cursor))
}

/// The last row before `cursor` where `test` holds, or `cursor` when there is none.
fn seek_backward(rows: &[Row], cursor: usize, test: impl Fn(Row) -> bool) -> usize {
    (0..cursor.min(rows.len())).rev().find(|&i| test(rows[i])).unwrap_or_else(|| clamp(rows.len(), cursor))
}

fn is_hunk(r: Row) -> bool {
    matches!(r, Row::Hunk { .. } | Row::Ws { .. })
}

fn is_file(r: Row) -> bool {
    matches!(r, Row::File(_))
}

/// `] c`: the next hunk's header, in this file or a later one. A collapsed file has none to stop at.
pub fn next_hunk(rows: &[Row], cursor: usize) -> usize {
    seek_forward(rows, cursor, is_hunk)
}

/// `[ c`: from inside a hunk, its header; from a header, the header before it.
pub fn prev_hunk(rows: &[Row], cursor: usize) -> usize {
    seek_backward(rows, cursor, is_hunk)
}

/// Where a hunk's block of rows starts in a buffer with no hunk headers (see [`build_next`]): its first line, or the note, thread or composer before it, or
/// the one bar a hunk of whitespace-only changes is.
fn is_hunk_start(rows: &[Row], i: usize) -> bool {
    let of = |r: Row| match r {
        Row::Line { f, h, .. } | Row::Ws { f, h } | Row::Saved { f, h, .. } | Row::Thread { f, h, .. } | Row::Compose { f, h } => Some((f, h)),
        _ => None,
    };
    of(rows[i]).is_some() && (i == 0 || of(rows[i - 1]) != of(rows[i]))
}

/// `] c` where the buffer has no hunk headers: the start of the next hunk.
pub fn next_hunk_start(rows: &[Row], cursor: usize) -> usize {
    (cursor + 1..rows.len()).find(|&i| is_hunk_start(rows, i)).unwrap_or_else(|| clamp(rows.len(), cursor))
}

/// `[ c` where the buffer has no hunk headers: from inside a hunk, its start; from a start, the one before it.
pub fn prev_hunk_start(rows: &[Row], cursor: usize) -> usize {
    (0..cursor.min(rows.len())).rev().find(|&i| is_hunk_start(rows, i)).unwrap_or_else(|| clamp(rows.len(), cursor))
}

/// `]`: the next file's header.
pub fn next_file(rows: &[Row], cursor: usize) -> usize {
    seek_forward(rows, cursor, is_file)
}

/// `[`: from inside a file, its header; from a header, the header before it.
pub fn prev_file(rows: &[Row], cursor: usize) -> usize {
    seek_backward(rows, cursor, is_file)
}

fn is_thread(r: Row) -> bool {
    matches!(r, Row::Thread { .. })
}

/// `] d`: the next thread of the request's discussion, in this file or a later one.
pub fn next_thread(rows: &[Row], cursor: usize) -> usize {
    seek_forward(rows, cursor, is_thread)
}

/// `[ d`: the thread before the cursor.
pub fn prev_thread(rows: &[Row], cursor: usize) -> usize {
    seek_backward(rows, cursor, is_thread)
}

/// The index of the file's own row.
pub fn file_row(rows: &[Row], f: usize) -> Option<usize> {
    rows.iter().position(|r| *r == Row::File(f as u32))
}

/// Where the cursor stands after the rows were rebuilt: on `row` when it is still there, else at the same place in
/// the list (the first of the lines a bar opened, a file's header when it collapsed).
pub fn keep(rows: &[Row], before: Row, at: usize) -> usize {
    if let Some(i) = rows.iter().position(|r| *r == before) {
        return i;
    }
    // A file folded away leaves only its header.
    let folded = !rows.iter().any(|r| r.file() == before.file() && !is_file(*r));
    match file_row(rows, before.file()) {
        Some(i) if folded => i,
        _ => clamp(rows.len(), at),
    }
}

/// The row that makes the margin: scrolling to it keeps `SCROLL_MARGIN` rows between the cursor and the edge in the
/// direction the cursor moved.
pub fn margin_row(count: usize, from: usize, to: usize) -> usize {
    if to < from { to.saturating_sub(SCROLL_MARGIN) } else { clamp(count, to + SCROLL_MARGIN) }
}

/// [`margin_row`] for rows of different heights (`height` of row `i`, in points; wrapped lines make some tall): the margin is as many rows as
/// [`SCROLL_MARGIN`] says, but never so many that the cursor's own row and the rows between it and the margin row do not fit in `viewport`
/// points, which would scroll the cursor itself out of view. At the very least the cursor's row.
pub fn margin_row_tall(count: usize, from: usize, to: usize, viewport: f32, height: impl Fn(usize) -> f32) -> usize {
    let want = margin_row(count, from, to);
    let mut used = height(to);
    let mut at = to;
    while at != want {
        let next = if want > to { at + 1 } else { at - 1 };
        let h = height(next);
        if used + h > viewport {
            break;
        }
        used += h;
        at = next;
    }
    at
}

/// How many lines `text` takes in a text column `cols` characters wide, tabs stopping every four columns: a word that does not fit goes to the
/// next line, a word longer than a line starts on a line of its own and is broken where lines end, and spaces never start a line. An estimate of
/// what the text layout does, for what has to be known before a row is laid out (the scroll margin); always at least one line.
pub fn wrapped_lines(text: &str, cols: usize) -> usize {
    let cols = cols.max(1);
    let (mut lines, mut col, mut word) = (1usize, 0usize, 0usize);
    let end_word = |lines: &mut usize, col: &mut usize, word: &mut usize| {
        let w = std::mem::take(word);
        if w == 0 {
            return;
        }
        if *col + w <= cols {
            *col += w;
        } else if w <= cols {
            *lines += 1;
            *col = w;
        } else {
            if *col > 0 {
                *lines += 1;
            }
            *lines += (w - 1) / cols;
            *col = (w - 1) % cols + 1;
        }
    };
    for c in text.chars() {
        if c.is_whitespace() {
            end_word(&mut lines, &mut col, &mut word);
            col = (if c == '\t' { col + 4 - col % 4 } else { col + 1 }).min(cols);
        } else {
            word += 1;
        }
    }
    end_word(&mut lines, &mut col, &mut word);
    lines
}

// ---------------------------------------------------------------------------------------------
// Search: a plain substring, smart case (an upper-case letter in the query makes it exact).

/// An occurrence in one row's text: byte offset and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub col: usize,
    pub len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub row: usize,
    pub col: usize,
    pub len: usize,
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Every occurrence of `query` in `text`, left to right, not overlapping; none for an empty query.
pub fn find_in(text: &str, query: &str) -> Vec<Hit> {
    if query.is_empty() {
        return Vec::new();
    }
    let exact = query.chars().any(char::is_uppercase);
    let key = |c: char| if exact { c } else { fold(c) };
    let needle: Vec<char> = query.chars().map(key).collect();
    let hay: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, key(c))).collect();
    let mut hits = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()].iter().map(|(_, c)| *c).eq(needle.iter().copied()) {
            let end = hay.get(i + needle.len()).map_or(text.len(), |(b, _)| *b);
            hits.push(Hit { col: hay[i].0, len: end - hay[i].0 });
            i += needle.len();
        } else {
            i += 1;
        }
    }
    hits
}

/// Every occurrence of `query` in a buffer of `count` rows, in reading order.
pub fn search_rows<'a>(count: usize, text_at: impl Fn(usize) -> Cow<'a, str>, query: &str) -> Vec<Match> {
    if query.is_empty() {
        return Vec::new();
    }
    (0..count).flat_map(|row| find_in(&text_at(row), query).into_iter().map(move |h| Match { row, col: h.col, len: h.len })).collect()
}

/// The first match on or after `row`, wrapping to the first.
pub fn match_from(matches: &[Match], row: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.iter().position(|m| m.row >= row).unwrap_or(0))
}

/// The match after (`forward`) or before the place `from` (a row and a column; a cursor that is not on a match
/// counts as column `None`, before the row's first), wrapping round the buffer.
pub fn next_match(matches: &[Match], from: (usize, Option<usize>), forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    let (row, col) = from;
    if forward {
        let after = |m: &Match| m.row > row || (m.row == row && col.is_none_or(|c| m.col > c));
        Some(matches.iter().position(after).unwrap_or(0))
    } else {
        let before = |m: &Match| m.row < row || (m.row == row && col.is_some_and(|c| m.col < c));
        Some(matches.iter().rposition(before).unwrap_or(matches.len() - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::diff::parse;

    const PATCH: &str = "\
diff --git a/a.rs b/a.rs
index 1111111..2222222 100644
--- a/a.rs
+++ b/a.rs
@@ -2,3 +2,3 @@ fn one()
 keep
-old one
+new one
 tail
@@ -20,3 +20,4 @@ fn two()
 keep
 keep
+added
 tail
diff --git a/b.lock b/b.lock
index 1111111..2222222 100644
--- a/b.lock
+++ b/b.lock
@@ -1,2 +1,2 @@
-x
+y
 z
diff --git a/c.rs b/c.rs
index 1111111..2222222 100644
--- a/c.rs
+++ b/c.rs
@@ -1,2 +1,2 @@
-p
+q
 r
";

    fn state() -> (DiffState, Reveals) {
        let files = parse(PATCH);
        let reveals = Reveals::new(&files);
        let mut diff = DiffState::new(files);
        diff.set_collapsed(1, true);
        (diff, reveals)
    }

    fn rows() -> Vec<Row> {
        let (diff, reveals) = state();
        build(&diff, &reveals)
    }

    #[test]
    fn rows_are_files_then_bars_headers_and_lines_and_a_collapsed_file_has_only_its_header() {
        use Row::*;
        let r = rows();
        assert_eq!(
            r,
            [
                File(0),
                Bar { f: 0, gap: 0 },
                Hunk { f: 0, h: 0 },
                Line { f: 0, h: 0, i: 0 },
                Line { f: 0, h: 0, i: 1 },
                Line { f: 0, h: 0, i: 2 },
                Line { f: 0, h: 0, i: 3 },
                Bar { f: 0, gap: 1 },
                Hunk { f: 0, h: 1 },
                Line { f: 0, h: 1, i: 0 },
                Line { f: 0, h: 1, i: 1 },
                Line { f: 0, h: 1, i: 2 },
                Line { f: 0, h: 1, i: 3 },
                File(1),
                File(2),
                Hunk { f: 2, h: 0 },
                Line { f: 2, h: 0, i: 0 },
                Line { f: 2, h: 0, i: 1 },
                Line { f: 2, h: 0, i: 2 },
            ],
            "the first hunk of c.rs starts at line 1, so nothing is collapsed above it, and nothing is known below the last hunk without the file's text"
        );
    }

    #[test]
    fn line_motions_stop_at_the_edges_and_an_empty_buffer_keeps_zero() {
        assert_eq!((line_down(5, 3), line_down(5, 4), line_down(0, 0)), (4, 4, 0));
        assert_eq!((line_up(5, 1), line_up(5, 0), line_up(0, 0)), (0, 0, 0));
        assert_eq!((to_bottom(5), to_bottom(0)), (4, 0));
        assert_eq!((half_page_down(100, 10, 20), half_page_down(100, 95, 20), half_page_down(100, 0, 1), half_page_down(100, 0, 0)), (20, 99, 1, 1));
        assert_eq!((half_page_up(100, 25, 20), half_page_up(100, 3, 20), half_page_up(100, 0, 20)), (15, 0, 0));
    }

    #[test]
    fn hunk_motions_land_on_headers_and_skip_collapsed_files() {
        let r = rows();
        let hunks: Vec<usize> = (0..r.len()).filter(|&i| is_hunk(r[i])).collect();
        assert_eq!(hunks, [2, 8, 15], "the lockfile is collapsed: it has no header row");
        assert_eq!(next_hunk(&r, 0), 2);
        assert_eq!(next_hunk(&r, 2), 8);
        assert_eq!(next_hunk(&r, 8), 15, "across a collapsed file");
        assert_eq!(next_hunk(&r, 15), 15, "no hunk after the last: the cursor stays");
        assert_eq!(prev_hunk(&r, 10), 8, "from inside a hunk: its own header");
        assert_eq!(prev_hunk(&r, 8), 2, "from a header: the one before");
        assert_eq!(prev_hunk(&r, 2), 2, "none before the first");
        assert_eq!(prev_hunk(&r, 15), 8);
    }

    #[test]
    fn file_motions_land_on_file_headers() {
        let r = rows();
        assert_eq!(next_file(&r, 0), 13);
        assert_eq!(next_file(&r, 13), 14, "a collapsed file is one row");
        assert_eq!(next_file(&r, 14), 14, "none after the last");
        assert_eq!(next_file(&r, 99), r.len() - 1, "a cursor past the end is clamped");
        assert_eq!(prev_file(&r, 10), 0, "from inside a file: its header");
        assert_eq!(prev_file(&r, 13), 0, "from a header: the one before");
        assert_eq!(prev_file(&r, 14), 13);
        assert_eq!(prev_file(&r, 0), 0);
        assert_eq!((next_hunk(&[], 0), prev_file(&[], 0)), (0, 0));
    }

    #[test]
    fn the_cursor_keeps_its_row_through_a_rebuild_and_falls_back_to_the_header_of_a_folded_file() {
        let (mut diff, reveals) = state();
        let before = build(&diff, &reveals);
        let on_line = Row::Line { f: 0, h: 1, i: 2 };
        let at = before.iter().position(|r| *r == on_line).unwrap();
        diff.set_collapsed(1, false);
        let after = build(&diff, &reveals);
        assert_eq!(after[keep(&after, on_line, at)], on_line, "the lockfile opening above does not move a row in the first file");
        diff.set_collapsed(0, true);
        let folded = build(&diff, &reveals);
        assert_eq!(folded[keep(&folded, on_line, at)], Row::File(0), "folding the file under the cursor leaves it on the file's header");
    }

    #[test]
    fn the_margin_row_keeps_four_rows_in_the_direction_of_the_move() {
        assert_eq!(margin_row(100, 10, 11), 15);
        assert_eq!(margin_row(100, 10, 9), 5);
        assert_eq!(margin_row(100, 1, 0), 0);
        assert_eq!(margin_row(100, 97, 98), 99, "clamped to the last row");
    }

    #[test]
    fn titles_are_the_signature_or_path_and_line_and_the_cursor_reads_as_file_hunk_line() {
        assert_eq!(hunk_title("  fn parse(patch: &str)  ", "src/a.rs", 4), "fn parse(patch: &str)");
        assert_eq!(hunk_title("", "src/a.rs", 4), "src/a.rs:4");
        assert_eq!(hunk_title("   ", "src/a.rs", 1), "src/a.rs:1");
        let (diff, reveals) = state();
        let r = build(&diff, &reveals);
        assert_eq!(position(&diff, &r, 0, 4), "file 1 of 3");
        assert_eq!(position(&diff, &r, 8, 4), "file 1 of 3 \u{b7} hunk 2 of 4");
        assert_eq!(position(&diff, &r, 12, 4), "file 1 of 3 \u{b7} hunk 2 of 4 \u{b7} line 23");
        assert_eq!(position(&diff, &r, 16, 4), "file 3 of 3 \u{b7} hunk 4 of 4 \u{b7} line 1", "a removed line shows its old number");
        assert_eq!(position(&diff, &r, 12, 3), "file 1 of 3 \u{b7} hunk 2 of 4 (3 counted) \u{b7} line 23", "where fewer hunks count than there are, the hunk says so");
        assert_eq!(position(&diff, &[], 0, 0), "");
        let files = parse(PATCH);
        assert_eq!(hunk_line(&files[0], &files[0].hunks[1]), 20);
        assert_eq!(hunk_line(&files[0], &files[0].hunks[0]), 2);
    }

    fn texts<'a>(lines: &'a [&'a str]) -> impl Fn(usize) -> Cow<'a, str> {
        move |i| Cow::Borrowed(lines[i])
    }

    #[test]
    fn search_is_a_substring_and_an_upper_case_letter_makes_it_exact() {
        let lines = ["let Foo = foo(1);", "FOO", "nothing", "food foo"];
        let all = search_rows(lines.len(), texts(&lines), "foo");
        assert_eq!(all.iter().map(|m| (m.row, m.col)).collect::<Vec<_>>(), [(0, 4), (0, 10), (1, 0), (3, 0), (3, 5)], "smart case: every spelling");
        let exact = search_rows(lines.len(), texts(&lines), "Foo");
        assert_eq!(exact.iter().map(|m| (m.row, m.col)).collect::<Vec<_>>(), [(0, 4)]);
        assert!(search_rows(lines.len(), texts(&lines), "").is_empty());
        assert!(search_rows(lines.len(), texts(&lines), "zzz").is_empty());
        assert_eq!(find_in("aaaa", "aa").len(), 2, "matches do not overlap");
        assert_eq!(find_in("caf\u{e9} \u{c9}t\u{e9}", "\u{e9}t"), [Hit { col: 6, len: 3 }], "bytes, not characters, and folded: \u{c9}t is \u{e9}t");
    }

    #[test]
    fn stepping_wraps_round_the_buffer_in_both_directions() {
        let lines = ["a", "ab", "b", "a b a"];
        let m = search_rows(lines.len(), texts(&lines), "a");
        let places: Vec<(usize, usize)> = m.iter().map(|m| (m.row, m.col)).collect();
        assert_eq!(places, [(0, 0), (1, 0), (3, 0), (3, 4)]);
        assert_eq!(match_from(&m, 0), Some(0));
        assert_eq!(match_from(&m, 2), Some(2), "the first match on or after the row");
        assert_eq!(match_from(&m, 4), Some(0), "past the last: wraps to the first");
        assert_eq!(match_from(&[], 0), None);
        assert_eq!(next_match(&m, (0, Some(0)), true), Some(1));
        assert_eq!(next_match(&m, (3, Some(4)), true), Some(0), "forward from the last wraps");
        assert_eq!(next_match(&m, (0, Some(0)), false), Some(3), "back from the first wraps");
        assert_eq!(next_match(&m, (3, Some(4)), false), Some(2));
        assert_eq!(next_match(&m, (2, None), true), Some(2), "off a match: the next one after the row's start");
        assert_eq!(next_match(&m, (2, None), false), Some(1));
        assert_eq!(next_match(&[], (0, None), true), None);
    }

    #[test]
    fn the_margin_is_four_rows_of_whatever_height_until_the_cursor_would_not_fit_with_them() {
        let same = |_: usize| 20.0;
        assert_eq!(margin_row_tall(100, 3, 10, 400.0, same), margin_row(100, 3, 10), "rows of a line each: the usual margin");
        assert_eq!(margin_row_tall(100, 10, 3, 400.0, same), margin_row(100, 10, 3), "and upward");
        // Rows of 300 points in a viewport of 700: the cursor's row and one more is all that fits, whichever way it moves.
        let tall = |_: usize| 300.0;
        assert_eq!(margin_row_tall(100, 3, 10, 700.0, tall), 11);
        assert_eq!(margin_row_tall(100, 10, 3, 700.0, tall), 2);
        // A row that leaves no room for another is the margin alone: the cursor is what has to be in sight.
        assert_eq!(margin_row_tall(100, 3, 10, 500.0, tall), 10);
        assert_eq!(margin_row_tall(100, 3, 10, 200.0, tall), 10);
        // Mixed heights: the short rows take their share, the tall one stops the margin where it would not fit.
        let mixed = |i: usize| if i == 12 { 400.0 } else { 20.0 };
        assert_eq!(margin_row_tall(100, 3, 10, 100.0, mixed), 11, "12 is 400 points: it does not fit in 100");
        assert_eq!(margin_row_tall(100, 3, 10, 480.0, mixed), 14, "but it does in 480");
        assert_eq!(margin_row_tall(10, 0, 9, 400.0, same), 9, "the last row ends the margin");
    }

    #[test]
    fn a_line_wraps_to_as_many_lines_as_its_words_need_in_a_column_of_so_many_characters() {
        assert_eq!(wrapped_lines("", 10), 1);
        assert_eq!(wrapped_lines("short", 10), 1);
        assert_eq!(wrapped_lines("aaaa bbbb", 9), 1, "exactly the width");
        assert_eq!(wrapped_lines("aaaa bbbb cccc", 9), 2, "the word that does not fit goes down");
        assert_eq!(wrapped_lines("aaaa bbbb cccc dddd", 9), 2);
        assert_eq!(wrapped_lines("aaaa bbbb cccc dddd eeee", 9), 3);
        assert_eq!(wrapped_lines(&"x".repeat(25), 10), 3, "a word longer than the line is broken where the line ends");
        assert_eq!(wrapped_lines(&format!("ab {}", "x".repeat(25)), 10), 4, "and it starts on a line of its own");
        assert_eq!(wrapped_lines("\t\tx", 6), 2, "a tab is up to four columns");
        assert_eq!(wrapped_lines("a    ", 3), 1, "spaces at the end of a line never start another");
        assert_eq!(wrapped_lines(&"word ".repeat(60), 100), 3, "300 characters of words in a hundred columns");
    }
}
