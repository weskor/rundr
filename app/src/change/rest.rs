//! The rest of a walkthrough: the files that need no close reading (`Walkthrough.rest`, groups of renames, snapshots, lockfiles), the rail that
//! lists them under the steps, the keys that move in it, and Review's jump to the steps that ask for a close look (`]l`, `[l`). Pure rules and
//! the view's own state; `stepsview` and `read` draw them.

use super::rows;
use super::tree::Mark;
use super::{ChangeView, Mode, ids, index_file};
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::coverage::{LookEntry, Tick, is_countable, look_entries};
use rundr_explain::generator::rest::NOT_PLACED_TITLE;
use rundr_explain::model::{RestGroup, WalkthroughKind};

/// A row of the steps rail: the rail's cursor is an index into [`ChangeView::rail_items`], which lists every step, then every group of the rest
/// and the files of the groups that are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailItem {
    Step(usize),
    Group(usize),
    /// File `i` of group `g`.
    File(usize, usize),
}

/// The key of a rail row's element: what the rail scrolls to, and what a script finds it by.
pub fn rail_key(item: RailItem) -> String {
    match item {
        RailItem::Step(n) => ids::step_key(n),
        RailItem::Group(g) => format!("rest-{g}"),
        RailItem::File(g, i) => format!("rest-{g}-{i}"),
    }
}

/// What a file of the rest shows beside its name, the marks the file tree uses: its status letter, `+N −M` and its tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marks {
    /// The kit's file, which a jump takes.
    pub f: usize,
    pub mark: Mark,
    pub added: u32,
    pub removed: u32,
    /// Outside the totals (a lock file, a deleted or binary file): drawn faint, with no tick.
    pub dimmed: bool,
    /// Counts toward coverage: it has changed lines that count.
    pub counts: bool,
    pub tick: Option<Tick>,
}

impl ChangeView {
    /// The groups of the walkthrough's rest (none for a summary, or no walkthrough).
    pub fn rest(&self) -> &[RestGroup] {
        match &self.walkthrough {
            Some(w) if w.kind == WalkthroughKind::Walkthrough => &w.rest,
            _ => &[],
        }
    }

    /// What the mark of group `g` of the rest says, when the generator filled it with files the model did not place (the group `Not on the tour`, or one whose files
    /// are all among those the generator appended): how many. None for any other group. The steps list's row and the rest's page carry it.
    pub fn appended_caveat(&self, g: usize) -> Option<String> {
        let group = self.rest().get(g)?;
        let appended = self.walkthrough.as_ref().and_then(|w| w.meta.appended_files.as_deref()).unwrap_or_default();
        let placed_by_nobody = group.title == NOT_PLACED_TITLE || (!group.files.is_empty() && group.files.iter().all(|f| appended.contains(f)));
        placed_by_nobody.then(|| super::caveat::appended(group.files.len()))
    }

    /// The rail's rows in order: the steps, then each group of the rest followed by its files while it is open.
    pub fn rail_items(&self) -> Vec<RailItem> {
        let mut items: Vec<RailItem> = (0..self.steps().len()).map(RailItem::Step).collect();
        for (g, group) in self.rest().iter().enumerate() {
            items.push(RailItem::Group(g));
            if self.rail.open.contains(&g) {
                items.extend((0..group.files.len()).map(|i| RailItem::File(g, i)));
            }
        }
        items
    }

    /// The marks of the file at `path`, when the change has it.
    pub fn rest_marks(&self, path: &str) -> Option<Marks> {
        let f = self.diff.file_index(path)?;
        let file = index_file(&self.index, &self.file_map, f)?;
        Some(Marks { f, mark: Mark::of(file), added: file.additions, removed: file.deletions, dimmed: !is_countable(file), counts: self.file_figures(f).is_some(), tick: self.tick(f) })
    }

    /// How many of the files of group `g` that count toward coverage are viewed (ticked: every hunk of the file marked), and how many count.
    /// `None` when none of them does (a group of lock files and deleted files has nothing to read, so no check).
    pub fn group_figures(&self, g: usize) -> Option<(usize, usize)> {
        let group = self.rest().get(g)?;
        let (mut done, mut counted) = (0, 0);
        for marks in group.files.iter().filter_map(|p| self.rest_marks(p)).filter(|m| m.counts) {
            counted += 1;
            done += usize::from(marks.tick == Some(Tick::Viewed));
        }
        (counted > 0).then_some((done, counted))
    }

    /// Opens group `g` in the rail, or closes it. The rail's cursor stays on the same row, or on the group when its file went.
    pub fn rest_toggle(&mut self, g: usize) {
        if g >= self.rest().len() {
            return;
        }
        let here = self.rail.cursor.min(self.rail_items().len().saturating_sub(1));
        let item = self.rail_items().get(here).copied();
        if !self.rail.open.remove(&g) {
            self.rail.open.insert(g);
        }
        let items = self.rail_items();
        let on = item.filter(|i| items.contains(i)).or(Some(RailItem::Group(g)));
        if let Some(at) = on.and_then(|i| items.iter().position(|x| *x == i)) {
            self.rail.cursor = at;
        }
    }

    /// Enter on the row the rail's cursor is on: a step is shown in Review, a group opens or closes, a file is jumped to.
    pub fn rail_activate(&mut self, tx: &mut Tx) {
        match self.rail_items().get(self.rail.cursor).copied() {
            Some(RailItem::Step(n)) => {
                self.show_step(n, tx);
            }
            Some(RailItem::Group(g)) => self.rest_toggle(g),
            Some(RailItem::File(g, i)) => {
                if let Some(f) = self.rest().get(g).and_then(|group| group.files.get(i)).and_then(|p| self.diff.file_index(p)) {
                    self.goto_file(f, tx);
                }
            }
            None => {}
        }
    }

    /// `l` (`open`) and `h` in the rail: `l` opens the group the cursor is on, or goes to its first file when it is open; `h` closes it, or goes
    /// from one of its files to the group.
    pub fn rail_expand(&mut self, open: bool, tx: &mut Tx) {
        let items = self.rail_items();
        match (items.get(self.rail.cursor).copied(), open) {
            (Some(RailItem::Group(g)), true) => {
                if self.rail.open.contains(&g) {
                    if let Some(at) = items.iter().position(|i| *i == RailItem::File(g, 0)) {
                        self.rail.cursor = at;
                    }
                } else {
                    self.rest_toggle(g);
                }
            }
            (Some(RailItem::Group(g)), false) if self.rail.open.contains(&g) => self.rest_toggle(g),
            (Some(RailItem::File(g, _)), false) => {
                if let Some(at) = items.iter().position(|i| *i == RailItem::Group(g)) {
                    self.rail.cursor = at;
                }
            }
            _ => return,
        }
        if let Some(item) = self.rail_items().get(self.rail.cursor) {
            tx.scroll_into_view(rail_key(*item));
        }
    }

    // ---- the steps that ask for a close look ---------------------------------------------------------------------------------

    /// The reason step `n` asks for a close look, when it does.
    pub fn look_of(&self, n: usize) -> Option<&str> {
        self.steps().get(n)?.look.as_ref().map(|l| l.reason.as_str())
    }

    /// The steps that ask for a close look, in walkthrough order, with where each one is and whether it is done (see
    /// [`rundr_explain::coverage::step_done`]).
    pub fn looks(&self) -> Vec<LookEntry> {
        let Some(index) = self.index.as_ref() else { return Vec::new() };
        look_entries(self.steps(), index, &self.cover.file(), &self.cover.excluded())
    }

    /// The row where look step `n`'s excerpt starts as the rows stand now: its first line, else its hunk's row, else its file's header.
    fn look_row(&self, n: usize) -> Option<usize> {
        let first = self.steps().get(n)?.live_excerpts().next()?.line_start;
        let (f, h) = self.step_place(n)?;
        self.line_row(f, h, first)
            .or_else(|| self.hunk_row(f, h))
            .or_else(|| rows::file_row(&self.rows, f as usize))
    }

    /// `]l` and `[l`: the cursor goes to the first line of the next (or previous) look-closely step's excerpt in the diff's order, its file unfolded.
    /// Err has what to tell the person: there is none, or none that way.
    pub fn jump_look(&mut self, next: bool, tx: &mut Tx) -> Result<(), String> {
        let mut at: Vec<(usize, usize)> = (0..self.steps().len()).filter(|n| self.look_of(*n).is_some()).filter_map(|n| self.look_row(n).map(|r| (r, n))).collect();
        if at.is_empty() {
            return Err("This walkthrough has no steps that ask for a close look.".to_owned());
        }
        at.sort_unstable();
        let here = self.cursor;
        let pick = if next { at.iter().find(|(r, _)| *r > here) } else { at.iter().rev().find(|(r, _)| *r < here) };
        let Some(&(_, n)) = pick else {
            return Err(if next { "No look-closely step further down." } else { "No look-closely step further up." }.to_owned());
        };
        if self.show_step(n, tx) { Ok(()) } else { Err(format!("\u{201c}{}\u{201d} is not in this diff.", self.steps()[n].title)) }
    }

    // ---- to Review ---------------------------------------------------------------------------------------------------------------

    /// Review, with the cursor on the header of file `f` (the kit's number), from either mode: the player pauses. False when the file is not in the rows.
    pub fn open_file_in_review(&mut self, f: usize, now: f64, tx: &mut Tx) -> bool {
        let from_player = self.mode == Mode::Walkthrough;
        if from_player {
            self.walk.pause(now);
            self.walk.unwatch();
            // Where it came from: the step the player was on, or the page of the rest.
            self.back = Some(if self.walk.closing { super::Back::Rest } else { super::Back::Step(self.walk.step) });
            self.mode = Mode::Review;
            self.rows_rev += 1;
        }
        let went = self.goto_file(f, tx);
        if !went && from_player {
            self.mode = Mode::Walkthrough;
            self.back = None;
        }
        went
    }

    /// "Open in Review" on the closing card: the first file of the rest that the diff has.
    pub fn open_rest_in_review(&mut self, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(f) = self.rest().iter().flat_map(|g| &g.files).find_map(|p| self.diff.file_index(p)) else {
            return Err("None of the files of the rest is in this diff.".to_owned());
        };
        if self.open_file_in_review(f, now, tx) { Ok(()) } else { Err("That file is not in the rows.".to_owned()) }
    }

    /// "Next" in the player: the next step, and after the last one the closing card where the walkthrough has a rest (nothing otherwise).
    pub fn walk_next(&mut self, now: f64) {
        let last = self.walk.next_live().is_none();
        if last && !self.walk.closing && !self.walk.is_empty() && !self.rest().is_empty() {
            self.walk.close();
        } else {
            self.walk.next(now);
        }
    }
}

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
        let went = v.diff.file_index(&path).is_some_and(|f| v.open_file_in_review(f, now, tx));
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
        v.panel = super::Panel::None;
        let shown = v.show_step(n, tx);
        let title = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        if !shown {
            return self.toast("Step", format!("\u{201c}{title}\u{201d} is not in this diff."), true, None);
        }
        self.change_remember(tx);
    }
}
