//! Review's own cursor: the row of the diff the keys are on, kept in view; what a key or a press opens, folds or ticks under it, the texts a bar or a folded file needs fetched first, and the search's step.

use crate::prelude::*;
use rundr_change::rows::{self, Row};
use rundr_change::{Open, Want, index_file};
use rundr_change::tree::follow_moves;
use rundr_explain::coverage::{Tick, is_countable};
use rune::Tx;
use rundr_change::Mode;
use std::ops::Range;

/// What a code character is wide in the code view, and what its gutter (the line number's cell, the bar and the paddings, and the slot of the `+`, vendor patch 0032) takes beside the digits:
/// the estimate the scroll margin counts wrapped lines with (see `ChangeView::row_height`).
pub const CODE_ADV: f32 = 7.8;
pub const GUTTER: f32 = 56.0 + opencode_code_view::diff::view::PLUS_SLOT;


pub trait CursorActs: ReviewHost {
    /// A press on one of a bar's buttons: the cursor goes to the bar, and a chunk of its lines opens up or down, or all of them.
    fn change_open_bar(&mut self, f: usize, gap: usize, how: Open, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) else { return };
        // The button is under the pointer: the cursor goes to its bar without scrolling to it, since the rows are about to change.
        v.nav.cursor = i;
        v.lesson.rail.focus = false;
        if let Err(w) = v.open(Want { file: f, gap, how }) {
            self.fetch_texts(&id, w, tx);
        }
        self.change_remember(tx);
    }
    /// A press on the bar of a hunk of whitespace-only changes (its button, or the row): the hunk opens, the cursor on its header.
    fn change_open_ws(&mut self, f: usize, h: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        let (fu, hu) = (f as u32, h as u32);
        v.open_quiet(fu, hu);
        v.lesson.rail.focus = false;
        if let Some(i) = v.hunk_row(fu, hu) {
            v.move_to(i, tx);
        }
        self.change_remember(tx);
    }
    /// A press on a file header's box: tick the file (every hunk of it marked, and it folds) or untick it (what was read is taken back, and it unfolds).
    fn change_tick(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        v.lesson.rail.focus = false;
        let ticked = v.tick_file(f, tx.clock(), tx);
        v.watch_offer();
        if let Err(message) = ticked {
            self.toast("Coverage", &message, false);
        }
        self.change_remember(tx);
    }
    /// A press on a file header's chevron: fold or unfold that file.
    fn change_fold(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        if let Some(i) = rows::file_row(&v.body.rows, f) {
            v.move_to(i, tx);
            v.toggle_file(tx);
        }
        self.change_remember(tx);
    }
    /// A press on a step of the rail: the cursor goes to the first line of its excerpt.
    fn change_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.view(&id).is_some_and(|v| v.mode == Mode::Walkthrough) {
            return self.walk_goto(n, tx);
        }
        let Some(v) = self.view_mut(&id) else { return };
        let shown = v.show_step(n, tx);
        let step = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        if !shown {
            self.toast("Step", &format!("\u{201c}{step}\u{201d} is not in this diff."), true);
        }
        self.change_remember(tx);
    }
    /// Reads the two texts of the file `want` names: at once from a fixture, else off the UI thread.
    fn fetch_texts(&mut self, id: &str, want: Want, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        if v.body.fetching.iter().any(|w| w.file == want.file) {
            return;
        }
        let (Some(blobs), Some(file)) = (v.subject.blobs.clone(), v.body.diff.files().get(want.file)) else { return };
        let (old_path, path) = (file.old_path.clone().or_else(|| file.new_path.clone()).unwrap_or_default(), file.path().to_owned());
        if blobs.instant() {
            let texts = blobs.texts(&old_path, &path);
            self.texts_arrived(id, want, texts, tx);
            return;
        }
        v.body.fetching.push(want);
        let (space, load_id) = (id.to_owned(), v.subject.load_id);
        self.spawn("rundr-change-blob", Box::new(move |post| {
            let texts = blobs.texts(&old_path, &path);
            post(Box::new(move |s: &mut Self, tx: &mut Tx| {
                if s.view(&space).is_some_and(|v| v.subject.load_id == load_id) {
                    s.texts_arrived(&space, want, texts, tx);
                }
            }));
        }));
    }
    fn texts_arrived(&mut self, id: &str, want: Want, texts: Result<(String, String), String>, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        let path = v.body.diff.files().get(want.file).map(|f| f.path().to_owned()).unwrap_or_default();
        match crate::kit::texts_arrived(v, want, texts) {
            Ok(()) => {
                if self.change_front() == Some(id) {
                    self.change_remember(tx);
                }
            }
            Err(message) => {
                v.body.fetching.retain(|w| w.file != want.file);
                self.toast(&format!("Could not open {path}"), &message, true);
            }
        }
    }
    /// Escape in the search input.
    fn change_search_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.find_bar_close(&id, tx);
    }
    /// The scroll viewport's rows, as the list reports them. True when the view must run again: what it draws of them is the file the toolbar and the tree follow (`followed`, the bar's
    /// "3/200"); the dwell (`Change::watch`) reads the range in the poll, which runs at every frame, and the sticky file header is the code view's own. The tree follows in the same call (state: its
    /// highlight and its folders; `TreeActs::change_tree_follow`), so the commit this asks for draws all of it and no poll has to find it a frame later.
    fn change_visible(&mut self, space: &str, rows: Range<usize>) -> bool {
        let Some(v) = self.view_mut(space) else { return false };
        if v.nav.visible == rows {
            return false;
        }
        let moves = follow_moves(&v.body.rows, v.nav.cursor, &v.nav.visible, &rows);
        v.nav.visible = rows;
        if moves {
            self.change_tree_follow(space);
        }
        moves
    }
}
impl<H: ReviewHost> CursorActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait ModExt {
    /// How tall row `i` is, estimated: a file's header, a bar and a note are what the code view draws them as, a line of code takes as many lines as its
    /// text wraps to in the text column (see [`rows::wrapped_lines`], the column an estimate of the code view's: its gutter and padding are [`GUTTER`] and a
    /// code character is [`CODE_ADV`] wide). What is not laid out yet is only known this way.
    fn row_height(&self, i: usize) -> f32;

    /// `M`: ticks the file under the cursor (see [`ChangeView::tick_file`]). A file that is not counted says so instead.
    fn mark(&mut self, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// The box of a file's header, or `M`: a file that is not viewed gets every hunk marked and is collapsed to its header (what is viewed is out of the
    /// way). A file that is viewed is unticked: the marks come off, the lines that were seen stay seen, and it is expanded. Not for a file that is
    /// not counted.
    fn tick_file(&mut self, f: usize, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// Moves the cursor to the row of the first line of step `n`'s excerpt (see [`ChangeView::reveal`]: its file unfolded, and, under "hide
    /// whitespace changes", the bar of a hunk of whitespace-only changes opened, so the excerpt is on screen: the person asked to see that code),
    /// the hunk's own row where the line has none. The keyboard goes back to the diff. False when the step's hunk is not in this diff.
    fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool;
    /// Puts the cursor on row `to` and keeps it in view with the margin.
    fn move_to(&mut self, to: usize, tx: &mut Tx);
    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&mut self, from: usize, tx: &mut Tx);
    /// `z a`, and `Enter` on a file's header: fold the cursor's file, or unfold it. The cursor stays on the file's
    /// header when it folds.
    fn toggle_file(&mut self, tx: &mut Tx);
    /// What `z o` and `Enter` open under the cursor: the bar's lines, the code around a hunk, a folded file. `Err` has
    /// what has to be fetched first.
    fn open_at_cursor(&mut self, tx: &mut Tx) -> Result<bool, Want>;
    /// `n` and `N`: the next or previous match, wrapping round. A message when there is none.
    fn search_step(&mut self, forward: bool, tx: &mut Tx) -> Option<String>;
    fn land(&mut self, m: rows::Match, tx: &mut Tx);
}

impl<V: ReviewViews> ModExt for Change<V> {
    /// How tall row `i` is, estimated: a file's header, a bar and a note are what the code view draws them as, a line of code takes as many lines as its
    /// text wraps to in the text column (see [`rows::wrapped_lines`], the column an estimate of the code view's: its gutter and padding are [`GUTTER`] and a
    /// code character is [`CODE_ADV`] wide). What is not laid out yet is only known this way.
    fn row_height(&self, i: usize) -> f32 {
        use opencode_code_view::{GAP_H, HEADER_H, LINE_H, NOTE_H};
        let Some(&row) = self.body.rows.get(i) else { return LINE_H };
        match row {
            Row::File(_) => HEADER_H,
            Row::Bar { .. } | Row::Ws { .. } => GAP_H,
            Row::Note(_) => NOTE_H,
            Row::Saved { .. } | Row::Compose { .. } | Row::Thread { .. } => 3.0 * LINE_H,
            Row::Line { .. } | Row::Ctx { .. } | Row::Code { .. } => {
                let [width, _] = self.nav.scroll_box.get();
                let gutter = GUTTER + self.gutter_digits() as f32 * CODE_ADV;
                // A split row is as tall as the taller of its two halves, each wrapped in its own column.
                if self.drawn_split() && self.split_file(row.file()) {
                    let cols = ((width / 2.0 - gutter) / CODE_ADV).floor().max(1.0) as usize;
                    let text = self.text_of(row);
                    return text.split('\n').map(|half| rows::wrapped_lines(half, cols)).max().unwrap_or(1) as f32 * LINE_H;
                }
                let cols = ((width - gutter) / CODE_ADV).floor().max(1.0) as usize;
                rows::wrapped_lines(&self.text_of(row), cols) as f32 * LINE_H
            }
        }
    }

    /// `M`: ticks the file under the cursor (see [`Change<V>::tick_file`]). A file that is not counted says so instead.
    fn mark(&mut self, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(row) = self.row(self.nav.cursor) else { return Ok(()) };
        self.tick_file(row.file(), now, tx)
    }

    /// The box of a file's header, or `M`: a file that is not viewed gets every hunk marked and is collapsed to its header (what is viewed is out of the
    /// way). A file that is viewed is unticked: the marks come off, the lines that were seen stay seen, and it is expanded. Not for a file that is
    /// not counted.
    fn tick_file(&mut self, f: usize, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(file) = index_file(&self.subject.index, &self.body.file_map, f) else { return Ok(()) };
        if !is_countable(file) {
            return Err(format!("{} is not counted toward coverage", file.path));
        }
        let untick = self.tick(f) == Some(Tick::Viewed);
        if let Some(index) = self.subject.index.as_ref() {
            self.reading.cover.set_file_viewed(index, file, !untick, now);
        }
        self.body.diff.set_collapsed(f, !untick);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.body.rows, f) {
            self.move_to(i, tx);
        }
        Ok(())
    }

    /// Moves the cursor to the row of the first line of step `n`'s excerpt (see [`Change<V>::reveal`]: its file unfolded, and, under "hide
    /// whitespace changes", the bar of a hunk of whitespace-only changes opened, so the excerpt is on screen: the person asked to see that code),
    /// the hunk's own row where the line has none. The keyboard goes back to the diff. False when the step's hunk is not in this diff.
    fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool {
        let Some(step) = self.steps().get(n).cloned() else { return false };
        // The first excerpt that is still in the change: a stale one has no place in the diff.
        let Some(first) = step.live_excerpts().next().map(|e| (e.path.to_owned(), e.hunk_id.to_owned(), e.line_start)) else { return false };
        let Some(f) = self.body.diff.file_index(&first.0) else { return false };
        let Some(h) = index_file(&self.subject.index, &self.body.file_map, f).and_then(|file| file.hunks.iter().position(|h| h.id == first.1)) else { return false };
        let Some(at) = self.reveal(f, h, Some(first.2)) else { return false };
        self.lesson.rail.focus = false;
        self.lesson.rail.cursor = n;
        self.move_to(at, tx);
        true
    }

    /// Puts the cursor on row `to` and keeps it in view with the margin.
    fn move_to(&mut self, to: usize, tx: &mut Tx) {
        let to = to.min(self.body.rows.len().saturating_sub(1));
        let from = self.nav.cursor;
        self.nav.cursor = to;
        self.prune_visit();
        self.show(from, tx);
    }

    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&mut self, from: usize, tx: &mut Tx) {
        if self.body.rows.is_empty() {
            return;
        }
        let (n, viewport) = (self.body.rows.len(), self.nav.scroll_box.get()[1]);
        // Wrapped lines make tall rows: the margin gives way before the cursor's own row would scroll out of view.
        let at = if self.body.wrap && viewport > 0.0 { rows::margin_row_tall(n, from, self.nav.cursor, viewport, |i| self.row_height(i)) } else { rows::margin_row(n, from, self.nav.cursor) };
        // The scroll that follows is this view's own, not the wheel's (see `gate`).
        self.own_scroll(tx.clock());
        self.scroll_to_row(at, false, tx);
    }

    /// `z a`, and `Enter` on a file's header: fold the cursor's file, or unfold it. The cursor stays on the file's
    /// header when it folds.
    fn toggle_file(&mut self, tx: &mut Tx) {
        let Some(row) = self.row(self.nav.cursor) else { return };
        let f = row.file();
        if self.body.diff.files().get(f).is_none_or(|file| file.hunks.is_empty()) {
            return;
        }
        let folded = self.body.diff.collapsed(f);
        self.body.diff.set_collapsed(f, !folded);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.body.rows, f) {
            self.move_to(i, tx);
        }
    }

    /// What `z o` and `Enter` open under the cursor: the bar's lines, the code around a hunk, a folded file. `Err` has
    /// what has to be fetched first.
    fn open_at_cursor(&mut self, tx: &mut Tx) -> Result<bool, Want> {
        let Some(row) = self.row(self.nav.cursor) else { return Ok(false) };
        let want = match row {
            Row::Bar { f, gap } => Want { file: f as usize, gap: gap as usize, how: Open::All },
            Row::Ws { f, h } => {
                self.open_quiet(f, h);
                return Ok(true);
            }
            Row::File(f) if self.body.diff.collapsed(f as usize) => {
                self.body.diff.set_collapsed(f as usize, false);
                self.rebuild_rows();
                if let Some(i) = rows::file_row(&self.body.rows, f as usize) {
                    self.move_to(i, tx);
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.open(want).map(|_| true)
    }

    /// `n` and `N`: the next or previous match, wrapping round. A message when there is none.
    fn search_step(&mut self, forward: bool, tx: &mut Tx) -> Option<String> {
        if self.nav.search.query.is_empty() {
            return Some("Nothing to repeat yet. Press / to search.".into());
        }
        let found = self.matches();
        let here = self.nav.search.at.filter(|(row, _)| *row == self.nav.cursor);
        let from = here.map_or((self.nav.cursor, None), |(row, col)| (row, Some(col)));
        match rows::next_match(&found, from, forward) {
            Some(i) => {
                self.land(found[i], tx);
                None
            }
            None => Some(format!("No match for \u{201c}{}\u{201d}", self.nav.search.query)),
        }
    }

    fn land(&mut self, m: rows::Match, tx: &mut Tx) {
        self.nav.search.at = Some((m.row, m.col));
        self.move_to(m.row, tx);
    }
}
