//! What the Walkthrough asks Review to show: a step's first line, a file's header, an excerpt, from either mode. They move Review's cursor (`ModExt::move_to`, `TreeExt::goto_file`), so they are
//! Review's, on the view; the Walkthrough's own code reaches them through `WalkHost` (`show_step`, `open_file_in_review`, `open_rest_in_review`, `open_in_review`, `open_excerpt_in_review`), which the window
//! implements with these.

use crate::prelude::*;
use rundr_change::steps;
use rundr_change::Mode;
use rundr_change::rest::{RailItem, rail_key};
use rundr_explain::model::ExcerptRef;
use rune::Tx;

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait RestExt {
    /// Enter on the row the rail's cursor is on: a step is shown in Review, a group opens or closes, a file is jumped to.
    fn rail_activate(&mut self, tx: &mut Tx);
    /// `l` (`open`) and `h` in the rail: `l` opens the group the cursor is on, or goes to its first file when it is open; `h` closes it, or goes
    /// from one of its files to the group.
    fn rail_expand(&mut self, open: bool, tx: &mut Tx);
    /// `]l` and `[l`: the cursor goes to the first line of the next (or previous) look-closely step's excerpt in the diff's order, its file unfolded.
    /// Err has what to tell the person: there is none, or none that way.
    fn jump_look(&mut self, next: bool, tx: &mut Tx) -> Result<(), String>;
    /// Review, with the cursor on the header of file `f` (the kit's number), from either mode: the player pauses. False when the file is not in the rows.
    fn open_file_in_review(&mut self, f: usize, now: f64, tx: &mut Tx) -> bool;
    /// "Open in Review" on the closing card: the first file of the rest that the diff has.
    fn open_rest_in_review(&mut self, now: f64, tx: &mut Tx) -> Result<(), String>;
}

impl<V: ReviewViews> RestExt for Change<V> {
    /// Enter on the row the rail's cursor is on: a step is shown in Review, a group opens or closes, a file is jumped to.
    fn rail_activate(&mut self, tx: &mut Tx) {
        match self.rail_items().get(self.lesson.rail.cursor).copied() {
            Some(RailItem::Step(n)) => {
                self.show_step(n, tx);
            }
            Some(RailItem::Group(g)) => self.rest_toggle(g),
            Some(RailItem::File(g, i)) => {
                if let Some(f) = self.rest().get(g).and_then(|group| group.files.get(i)).and_then(|p| self.body.diff.file_index(p)) {
                    self.goto_file(f, tx);
                }
            }
            None => {}
        }
    }

    /// `l` (`open`) and `h` in the rail: `l` opens the group the cursor is on, or goes to its first file when it is open; `h` closes it, or goes
    /// from one of its files to the group.
    fn rail_expand(&mut self, open: bool, tx: &mut Tx) {
        let items = self.rail_items();
        match (items.get(self.lesson.rail.cursor).copied(), open) {
            (Some(RailItem::Group(g)), true) => {
                if self.lesson.rail.open.contains(&g) {
                    if let Some(at) = items.iter().position(|i| *i == RailItem::File(g, 0)) {
                        self.lesson.rail.cursor = at;
                    }
                } else {
                    self.rest_toggle(g);
                }
            }
            (Some(RailItem::Group(g)), false) if self.lesson.rail.open.contains(&g) => self.rest_toggle(g),
            (Some(RailItem::File(g, _)), false) => {
                if let Some(at) = items.iter().position(|i| *i == RailItem::Group(g)) {
                    self.lesson.rail.cursor = at;
                }
            }
            _ => return,
        }
        if let Some(item) = self.rail_items().get(self.lesson.rail.cursor) {
            tx.scroll_into_view(rail_key(*item));
        }
    }

    /// `]l` and `[l`: the cursor goes to the first line of the next (or previous) look-closely step's excerpt in the diff's order, its file unfolded.
    /// Err has what to tell the person: there is none, or none that way.
    fn jump_look(&mut self, next: bool, tx: &mut Tx) -> Result<(), String> {
        let mut at: Vec<(usize, usize)> = (0..self.steps().len()).filter(|n| self.look_of(*n).is_some()).filter_map(|n| self.look_row(n).map(|r| (r, n))).collect();
        if at.is_empty() {
            return Err("This walkthrough has no steps that ask for a close look.".to_owned());
        }
        at.sort_unstable();
        let here = self.nav.cursor;
        let pick = if next { at.iter().find(|(r, _)| *r > here) } else { at.iter().rev().find(|(r, _)| *r < here) };
        let Some(&(_, n)) = pick else {
            return Err(if next { "No look-closely step further down." } else { "No look-closely step further up." }.to_owned());
        };
        if self.show_step(n, tx) { Ok(()) } else { Err(format!("\u{201c}{}\u{201d} is not in this diff.", self.steps()[n].title)) }
    }

    /// Review, with the cursor on the header of file `f` (the kit's number), from either mode: the player pauses. False when the file is not in the rows.
    fn open_file_in_review(&mut self, f: usize, now: f64, tx: &mut Tx) -> bool {
        let from_player = self.mode == Mode::Walkthrough;
        if from_player {
            self.lesson.walk.pause(now);
            self.lesson.walk.unwatch();
            // Where it came from: the step the player was on, or the page of the rest.
            self.lesson.back = Some(if self.lesson.walk.closing { rundr_change::Back::Rest } else { rundr_change::Back::Step(self.lesson.walk.step) });
            self.mode = Mode::Review;
            self.body.rows_rev += 1;
        }
        let went = self.goto_file(f, tx);
        if !went && from_player {
            self.mode = Mode::Walkthrough;
            self.lesson.back = None;
        }
        went
    }

    /// "Open in Review" on the closing card: the first file of the rest that the diff has.
    fn open_rest_in_review(&mut self, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(f) = self.rest().iter().flat_map(|g| &g.files).find_map(|p| self.body.diff.file_index(p)) else {
            return Err("None of the files of the rest is in this diff.".to_owned());
        };
        if self.open_file_in_review(f, now, tx) { Ok(()) } else { Err("That file is not in the rows.".to_owned()) }
    }
}

/// "Open in Review" of the player.
pub trait OpenInReviewExt {
    /// "Open in Review": the player pauses, the view goes to Review with the cursor on the step's first line (its file unfolded) and the
    /// lines of the excerpt washed for a moment. Err when the step's hunk is not in this diff: nothing changes then.
    fn open_in_review(&mut self, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// [`ChangeView::open_in_review`] for excerpt `i` of step `n`: the cursor on its first line (its file unfolded), its lines washed for a moment.
    fn open_excerpt_in_review(&mut self, n: usize, i: usize, now: f64, tx: &mut Tx) -> Result<(), String>;
}

impl<V: ReviewViews> OpenInReviewExt for Change<V> {
    /// "Open in Review": the player pauses, the view goes to Review with the cursor on the step's first line (its file unfolded) and the
    /// lines of the excerpt washed for a moment. Err when the step's hunk is not in this diff: nothing changes then.
    fn open_in_review(&mut self, now: f64, tx: &mut Tx) -> Result<(), String> {
        // The first excerpt that is still in the change: a stale one has nowhere to go.
        let first = self.steps().get(self.lesson.walk.step).and_then(|s| s.excerpts().position(|e| !e.stale)).unwrap_or(0);
        self.open_excerpt_in_review(self.lesson.walk.step, first, now, tx)
    }

    /// [`Change<V>::open_in_review`] for excerpt `i` of step `n`: the cursor on its first line (its file unfolded), its lines washed for a moment.
    fn open_excerpt_in_review(&mut self, n: usize, i: usize, now: f64, tx: &mut Tx) -> Result<(), String> {
        let missing = |v: &Change<V>| match v.steps().get(n) {
            Some(s) if s.excerpt_at(i).is_some_and(|e| e.stale) => format!("\u{201c}{}\u{201d} no longer matches this change.", s.title),
            other => format!("\u{201c}{}\u{201d} is not in this diff.", other.map_or("", |s| s.title.as_str())),
        };
        let Some(excerpt) = self.steps().get(n).and_then(|s| s.excerpt_at(i)).filter(|e| !e.stale).map(|e| (e.path.to_owned(), e.hunk_id.to_owned(), e.line_start, e.line_end)) else { return Err(missing(self)) };
        let probe = ExcerptRef { hunk_id: &excerpt.1, hunk_ref: "", path: &excerpt.0, line_start: excerpt.2, line_end: excerpt.3, excerpt: "", caption: "", notes: &[], stale: false };
        let Some((f, h)) = self.excerpt_place(&probe) else { return Err(missing(self)) };
        // An excerpt that is not wholly inside its hunk is no place to open.
        if rundr_change::index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize).and_then(|(_, hunk)| steps::span(&probe, hunk.lines.len())).is_none() {
            return Err(missing(self));
        }
        self.lesson.walk.pause(now);
        self.lesson.walk.unwatch();
        let Some(at) = self.reveal(f as usize, h as usize, Some(excerpt.2)) else { return Err(missing(self)) };
        self.lesson.rail.focus = false;
        self.lesson.rail.cursor = n;
        self.move_to(at, tx);
        self.mode = Mode::Review;
        self.forget_movement();
        self.lesson.back = Some(rundr_change::Back::Step(n));
        self.body.rows_rev += 1;
        Ok(())
    }
}

/// A path of a terminal's text (`real`: where it really is; the diff names a file by its path under the repository's top, which a space's folder may be below) at the
/// new-side `line`: Review shows that row, its file unfolded. A line the hunks do not show is the nearest line they do (a line past the end of the file is the last one); no
/// line is the file's first hunk. False when the file is not in this change: nothing moved.
pub fn open_path_in_review<V: ReviewViews>(v: &mut Change<V>, real: &std::path::Path, line: Option<u32>, tx: &mut Tx) -> bool {
    let Some(top) = v.subject.change.as_ref().map(|c| &c.repo_root) else { return false };
    let Ok(rel) = real.strip_prefix(top) else { return false };
    let Some(f) = v.body.diff.file_index(&rel.to_string_lossy().replace('\\', "/")) else { return false };
    let Some(file) = rundr_change::index_file(&v.subject.index, &v.body.file_map, f) else { return false };
    let near = |n: u32| file.hunks.iter().enumerate().flat_map(|(h, hunk)| hunk.lines.iter().enumerate().filter_map(move |(i, l)| l.new_no.map(|no| (no.abs_diff(n), h, i as u32)))).min();
    let (h, i) = line.and_then(near).map_or((0, None), |(_, h, i)| (h, Some(i)));
    let Some(at) = v.reveal(f, h, i) else { return false };
    v.lesson.walk.pause(tx.clock());
    v.lesson.walk.unwatch();
    v.move_to(at, tx);
    v.mode = Mode::Review;
    v.forget_movement();
    v.body.rows_rev += 1;
    true
}
