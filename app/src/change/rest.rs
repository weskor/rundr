//! The rest of a walkthrough: the files that need no close reading (`Walkthrough.rest`, groups of renames, snapshots, lockfiles), the rail that
//! lists them under the steps, the keys that move in it, and Review's jump to the steps that ask for a close look (`]l`, `[l`). Pure rules and
//! the view's own state; `stepsview` and `read` draw them.
use super::ext::*;
use rundr_change::rest::{RailItem, rail_key};

use super::ChangeView;
use rundr_change::Mode;
use crate::state::Rundr;
use rune::Tx;
// ---- the window's side -----------------------------------------------------------------------------------------------------------

impl Rundr {
    /// A press on a group of the rest (the rail's row, or the closing card's): it opens or closes in the rail.
    pub fn change_rest_toggle(&mut self, g: usize, _tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id) {
            v.rest_toggle(g);
        }
    }

    /// A press on a file of group `g` (the rail's row, or the closing card's): Review, on the file's header.
    pub fn change_rest_file(&mut self, g: usize, i: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(&id) else { return };
        let Some(path) = v.rest().get(g).and_then(|group| group.files.get(i)).cloned() else { return };
        let went = v.body.diff.file_index(&path).is_some_and(|f| v.open_file_in_review(f, now, tx));
        if !went {
            return self.toast("The rest", format!("\u{201c}{path}\u{201d} is not in this diff."), true, None);
        }
        self.change_remember(tx);
    }
}

impl Rundr {
    /// A press on a look-closely step of the closing summary: the panel goes, and the cursor is on the first line of the step's excerpt in Review.
    pub fn change_jump_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        v.writing.panel = super::Panel::None;
        let shown = v.show_step(n, tx);
        let title = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        if !shown {
            return self.toast("Step", format!("\u{201c}{title}\u{201d} is not in this diff."), true, None);
        }
        self.change_remember(tx);
    }
}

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

impl RestExt for ChangeView {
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
