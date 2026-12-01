//! The `next` Changes view: the rebuild of Review on OpenCode (Rune)'s own crates, `opencode-ui` for the chrome (its palette, panel
//! chrome, tree rows, tooltips) and `opencode-code-view` for the diff. It is drawn beside the classic view and chosen by `settings.json`'s
//! `changes_ui` or `RUNDR_CHANGES_UI=next` (see [`Rundr::changes_next`]); nothing of the classic view's own code changed what it does.
//!
//! What stays shared is the model: a [`ChangeView`] still holds the files, the rows the cursor moves over, the coverage, the notes, the
//! threads and the keys, so every key means what it means in the classic view. What is new is the drawing and the glue between the two:
//!
//! - [`State`] holds the code view's own state over the same files ([`DiffDocState`]) and is brought up to date by [`ChangeView::next_sync`]
//!   (the files, how many lines each separator opened, which files are folded, the layout, the lines seen, the cursor, the selection).
//! - [`diff`] draws the diff with `opencode_code_view::diff::DiffViewer` and is the host of its line notes ([`diff::Notes`]): the cards under
//!   a line (the composer, a saved note, a thread) and the gutter's `+`.
//! - [`frame`] is the card and what is under the header: Review ([`review`]: the toolbar, the filter and the tree beside the diff), the other modes'
//!   classic content, or a state; [`header`] and [`menu`] the 48 pt header and its `⋯` menu; [`cards`] the three cards; [`find`] the floating find bar;
//!   [`pop`] the notes popover. The sidebar's collapse while the view is in front is `state::Rundr::rail`.
//!
//! The rows differ from the classic view's in one way: there is no row for a hunk's header (see `rows::build_next`), since the bar of
//! unchanged lines above a hunk says what it is in.

pub mod cards;
pub mod diff;
pub mod find;
pub mod frame;
pub mod header;
pub mod menu;
pub mod pop;
pub mod review;
pub mod tree;
#[cfg(test)]
mod tests;

use super::rows::Row;
use super::{ChangeView, Rundr};
use opencode_code_view::diff::{DiffDocState, RowLoc};
use opencode_ui::palette::Pal;
use rune::Tx;
use rune_kit::diff::{DiffMode, FileDiff, LineKind, Side};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The key of the diff's element (the code view's root): its rows are `df<file>.…`, the scroll area `chg-diff/scroll-scroll-area/scroll`.
pub const DIFF_KEY: &str = "chg-diff";

/// Where the code view's own state is kept: the diff it draws, and what it needs to know about the model's rows.
#[derive(Default)]
pub struct State {
    /// Whether this view is drawn by `next` (see [`Rundr::changes_next`]): its rows have no hunk headers and are not filtered.
    pub on: bool,
    pub doc: DiffDocState,
    /// What the files the code view holds were when they were handed over.
    files_fp: u64,
    /// The model's `rows_rev` and the coverage's generation the code view is brought up to date with.
    rows_seen: u64,
    cover_seen: u64,
    /// Lines of the files by (file, number) on each side: the hunk and the line index of the model.
    by_new: HashMap<(usize, u32), (u32, u32)>,
    by_old: HashMap<(usize, u32), (u32, u32)>,
    /// The rows under each line of each hunk (notes, threads, the composer), by (file, hunk, line index).
    pub under: HashMap<(u32, u32, u32), Vec<Row>>,
    /// The model's rows by what they are: the row to put the cursor on for something the code view reported.
    index: HashMap<Row, usize>,
}

/// The identity of a set of files for the code view: what is handed over again when it changes (a file's texts arrive, another source is chosen).
fn fingerprint(files: &[FileDiff]) -> u64 {
    let mut h = DefaultHasher::new();
    files.len().hash(&mut h);
    for f in files {
        (f.path(), f.status, f.binary, f.hunks.len()).hash(&mut h);
        for hunk in &f.hunks {
            (hunk.old_start, hunk.new_start, hunk.lines.len(), &hunk.section).hash(&mut h);
        }
        f.text(Side::New).map(str::len).hash(&mut h);
    }
    h.finish()
}

/// The code view's row for the model's row `row`: what the cursor's mark is drawn on. A saved note, a thread and the composer hang from their
/// line and are marked by their own card.
pub fn loc_of(row: Row) -> Option<RowLoc> {
    Some(match row {
        Row::File(f) => RowLoc::File(f as usize),
        Row::Note(f) => RowLoc::Note(f as usize),
        Row::Bar { f, gap } => RowLoc::Gap { file: f as usize, gap: gap as usize },
        Row::Ctx { f, old, new, .. } => RowLoc::Ctx { file: f as usize, old, new },
        Row::Line { f, h, i } => RowLoc::Line { file: f as usize, hunk: h as usize, line: i as usize },
        Row::Hunk { .. } | Row::Ws { .. } | Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. } | Row::Code { .. } | Row::HiddenTests { .. } => return None,
    })
}

/// The model's row for what the code view calls `loc`.
pub fn row_of(loc: RowLoc) -> Row {
    match loc {
        RowLoc::File(f) => Row::File(f as u32),
        RowLoc::Note(f) => Row::Note(f as u32),
        RowLoc::Gap { file, gap } => Row::Bar { f: file as u32, gap: gap as u32 },
        RowLoc::Ctx { file, old, new } => Row::Ctx { f: file as u32, gap: 0, old, new },
        RowLoc::Line { file, hunk, line } => Row::Line { f: file as u32, h: hunk as u32, i: line as u32 },
        RowLoc::Pair { file, hunk, add, .. } => Row::Line { f: file as u32, h: hunk as u32, i: add as u32 },
    }
}

impl ChangeView {
    /// The index of the model's row that is `row`, ignoring which range a context line was opened from.
    fn row_at_loc(&self, loc: RowLoc) -> Option<usize> {
        let row = row_of(loc);
        match row {
            Row::Ctx { f, old, new, .. } => self.rows.iter().position(|r| matches!(*r, Row::Ctx { f: rf, old: ro, new: rn, .. } if (rf, ro, rn) == (f, old, new))),
            row => self.next.index.get(&row).copied(),
        }
    }

    /// The code view's row the model's row `at` is drawn on, for scrolling to it: a note, a thread or the composer is drawn under its line.
    pub fn next_key_of(&self, at: usize) -> Option<String> {
        let mut at = at;
        loop {
            let row = *self.rows.get(at)?;
            match row {
                Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. } if at > 0 => at -= 1,
                Row::Saved { f, h, .. } | Row::Thread { f, h, .. } | Row::Compose { f, h } => return self.next.doc.row_at(RowLoc::Line { file: f as usize, hunk: h as usize, line: 0 }).and_then(|r| self.next.doc.row_key(r)).map(str::to_owned),
                row => return loc_of(row).and_then(|loc| self.next.doc.row_at(loc)).and_then(|r| self.next.doc.row_key(r)).map(str::to_owned),
            }
        }
    }

    /// The model's rows between the first and the last the code view has in view, as `visible` holds them.
    pub fn next_rows_in_view(&mut self, rows: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let (mut first, mut last) = (None, None);
        for r in rows {
            let Some(loc) = self.next.doc.row_loc(r) else { continue };
            let Some(i) = self.row_at_loc(loc) else { continue };
            first = Some(first.map_or(i, |f: usize| f.min(i)));
            last = Some(last.map_or(i, |l: usize| l.max(i)));
        }
        match (first, last) {
            // The notes, threads and the composer under the last line are in view with it.
            (Some(a), Some(b)) => a..(b + 1 + self.rows[b + 1..].iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count()),
            _ => 0..0,
        }
    }

    /// Draws this view with `next` or not (see [`Rundr::next_apply`]): the rows are made again for the other kind of row, and the view the range is parked under follows.
    pub fn use_next(&mut self, on: bool) -> bool {
        let mut changed = false;
        if self.next.on != on {
            self.next.on = on;
            self.next.files_fp = 0;
            self.rebuild_rows();
            changed = true;
        }
        if let Some(parked) = self.parked.as_deref_mut() {
            changed |= parked.use_next(on);
        }
        changed
    }

    /// Brings the code view's state up to date with the model. True when something it draws changed.
    pub fn next_sync(&mut self) -> bool {
        if !self.next.on {
            return false;
        }
        let mut changed = false;
        let fp = fingerprint(self.diff.files());
        let files_changed = fp != self.next.files_fp;
        if files_changed {
            self.next.doc.set_files(self.diff.files().to_vec());
            self.next.files_fp = fp;
            let (mut by_new, mut by_old) = (HashMap::new(), HashMap::new());
            for (f, file) in self.diff.files().iter().enumerate() {
                for (h, hunk) in file.hunks.iter().enumerate() {
                    for (i, line) in hunk.lines.iter().enumerate() {
                        let at = (h as u32, i as u32);
                        if let Some(n) = line.new {
                            by_new.insert((f, n), at);
                        }
                        if let Some(n) = line.old {
                            by_old.insert((f, n), at);
                        }
                    }
                }
            }
            self.next.by_new = by_new;
            self.next.by_old = by_old;
            self.next.rows_seen = u64::MAX;
            self.next.cover_seen = u64::MAX;
            changed = true;
        }
        if self.next.rows_seen != self.rows_rev {
            self.next.rows_seen = self.rows_rev;
            let mode = if self.drawn_split() { DiffMode::Split } else { DiffMode::Unified };
            self.next.doc.set_mode(mode);
            self.next.doc.set_wrap(self.wrap);
            for f in 0..self.diff.files().len() {
                self.next.doc.set_collapsed(f, self.diff.collapsed(f));
                for gap in 0..=self.diff.files()[f].hunks.len() {
                    let (top, bottom) = self.reveals.get(f, gap);
                    self.next.doc.set_gap_shown(f, gap, top, bottom);
                }
            }
            self.next.index = self.rows.iter().enumerate().map(|(i, r)| (*r, i)).collect();
            let mut under: HashMap<(u32, u32, u32), Vec<Row>> = HashMap::new();
            let inserts = self.inserts();
            let at = |f: u32, h: u32, after: Option<u32>| (f, h, after.unwrap_or(0));
            for t in &inserts.threads {
                under.entry(at(t.f, t.h, Some(t.after))).or_default().push(Row::Thread { f: t.f, h: t.h, t: t.t });
            }
            for p in &inserts.notes {
                if inserts.compose.is_some_and(|c| c.editing == Some(p.n)) {
                    continue;
                }
                under.entry(at(p.f, p.h, p.after)).or_default().push(Row::Saved { f: p.f, h: p.h, n: p.n });
            }
            if let Some(c) = inserts.compose {
                under.entry(at(c.f, c.h, c.after)).or_default().push(Row::Compose { f: c.f, h: c.h });
            }
            self.next.under = under;
            changed = true;
        }
        if self.next.cover_seen != self.cover.generation() || files_changed {
            self.next.cover_seen = self.cover.generation();
            let mut seen: HashSet<(usize, Side, u32)> = HashSet::new();
            for (f, file) in self.diff.files().iter().enumerate() {
                for (h, hunk) in file.hunks.iter().enumerate() {
                    for (i, line) in hunk.lines.iter().enumerate() {
                        if line.kind == LineKind::Context || !self.line_seen(f, h, i) {
                            continue;
                        }
                        match (line.kind, line.old, line.new) {
                            (LineKind::Removed, Some(n), _) => seen.insert((f, Side::Old, n)),
                            (_, _, Some(n)) => seen.insert((f, Side::New, n)),
                            _ => false,
                        };
                    }
                }
            }
            changed |= self.next.doc.set_seen(seen);
        }
        let mark = self.row(self.cursor).and_then(loc_of);
        changed |= self.next.doc.set_mark(mark);
        changed |= self.next_sync_selection();
        changed
    }

    /// The selection of lines the model holds, as the code view's selection (a range of one side's numbers).
    fn next_sync_selection(&mut self) -> bool {
        let want = self.selection.and_then(|s| {
            let lines = &self.diff.files().get(s.f as usize)?.hunks.get(s.h as usize)?.lines;
            let (a, b) = s.range();
            let at = |i: u32| {
                let l = lines.get(i as usize)?;
                match (l.kind, l.old, l.new) {
                    (LineKind::Removed, Some(n), _) => Some(rune_kit::diff::LineRef::new(Side::Old, n)),
                    (_, _, Some(n)) => Some(rune_kit::diff::LineRef::new(Side::New, n)),
                    _ => None,
                }
            };
            Some(rune_kit::diff::LineRange { file: s.f as usize, start: at(a)?, end: at(b)? })
        });
        if self.next.doc.selection() == want {
            return false;
        }
        self.next.doc.set_selection(want);
        true
    }

    /// The hunk and the line of the model that line `n` of `side` of file `f` is: the side a line is drawn on is its new one, its old one for a removed line.
    pub fn next_line_at(&self, f: usize, side: Side, n: u32) -> Option<(u32, u32)> {
        match side {
            Side::New => self.next.by_new.get(&(f, n)).copied(),
            Side::Old => self.next.by_old.get(&(f, n)).copied(),
        }
    }

    /// Whether line `i` of hunk `h` of file `f` is drawn with its annotations under the side `side`: a removed line under the old side, any other
    /// under the new one (so a line that is on both sides, in the split layout, has its card once).
    pub fn next_card_side(&self, f: u32, h: u32, i: u32) -> Side {
        let removed = self.diff.files().get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)).is_some_and(|l| l.kind == LineKind::Removed);
        if removed { Side::Old } else { Side::New }
    }
}

/// The palette of the `next` view: OpenCode's, for the window's appearance. One source of truth for what it draws: `opencode_ui`'s palette
/// and the kit built from it (`opencode_ui::palette::kit`), never the app's own kit for what the view puts on the screen.
pub fn pal(s: &Rundr) -> &'static Pal {
    opencode_ui::palette::pal(s.dark())
}

impl Rundr {
    /// A press on a card: the cursor is on it, so the keys that mean a note or a thread (`e`, `d d`, Enter) mean this one.
    pub fn next_card_press(&mut self, at: Row, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id)
            && let Some(i) = v.rows.iter().position(|r| *r == at)
        {
            v.move_to(i, tx);
        }
        self.change_remember(tx);
    }

    /// What `e` and `d d` do, from a card's buttons: the cursor is on the card they are on.
    pub fn next_note_act(&mut self, act: super::keys::Act, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_note_act(&id, act, tx);
        self.change_remember(tx);
    }

    /// Whether the window draws the `next` Changes view: `RUNDR_CHANGES_UI=next` (or `classic`) says so first, then `settings.json`'s `changes_ui`.
    pub fn changes_next(&self) -> bool {
        match std::env::var("RUNDR_CHANGES_UI").ok().and_then(|v| crate::settings::ChangesUi::parse(&v)) {
            Some(ui) => ui == crate::settings::ChangesUi::Next,
            None => self.settings.changes_ui == crate::settings::ChangesUi::Next,
        }
    }

    /// Makes every view draw the way the window says (the setting changed, a view was made): the rows are made again for the other kind of row.
    pub fn next_apply(&mut self) -> bool {
        let want = self.changes_next();
        let mut changed = false;
        for v in self.changes.values_mut() {
            changed |= v.use_next(want);
        }
        if changed {
            self.change_apply_options();
        }
        // The filter field cannot say that it changed: the tree narrows when its text is not what the tree was narrowed to.
        if tree::filter_changed(self) {
            self.change_tree_filter_edited();
            changed = true;
        }
        changed
    }
}
