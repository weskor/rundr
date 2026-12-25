use crate::{rows, index_file};
use rundr_explain::coverage::{LookEntry, Tick, look_entries};
use rundr_git::diff::is_countable;
use rundr_explain::generator::rest::NOT_PLACED_TITLE;
use rundr_explain::model::{RestGroup, WalkthroughKind};
use crate::{Change, Views};
use crate::tree::Mark;
use crate::ids;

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

impl<V: Views> Change<V> {
    /// The groups of the walkthrough's rest (none for a summary, or no walkthrough).
    pub fn rest(&self) -> &[RestGroup] {
        match &self.lesson.walkthrough {
            Some(w) if w.kind == WalkthroughKind::Walkthrough => &w.rest,
            _ => &[],
        }
    }
    /// What the mark of group `g` of the rest says, when the generator filled it with files the model did not place (the group `Not on the tour`, or one whose files
    /// are all among those the generator appended): how many. None for any other group. The steps list's row and the rest's page carry it.
    pub fn appended_caveat(&self, g: usize) -> Option<String> {
        let group = self.rest().get(g)?;
        let appended = self.lesson.walkthrough.as_ref().and_then(|w| w.meta.appended_files.as_deref()).unwrap_or_default();
        let placed_by_nobody = group.title == NOT_PLACED_TITLE || (!group.files.is_empty() && group.files.iter().all(|f| appended.contains(f)));
        placed_by_nobody.then(|| crate::caveat::appended(group.files.len()))
    }
    /// The rail's rows in order: the steps, then each group of the rest followed by its files while it is open.
    pub fn rail_items(&self) -> Vec<RailItem> {
        let mut items: Vec<RailItem> = (0..self.steps().len()).map(RailItem::Step).collect();
        for (g, group) in self.rest().iter().enumerate() {
            items.push(RailItem::Group(g));
            if self.lesson.rail.open.contains(&g) {
                items.extend((0..group.files.len()).map(|i| RailItem::File(g, i)));
            }
        }
        items
    }
    /// The marks of the file at `path`, when the change has it.
    pub fn rest_marks(&self, path: &str) -> Option<Marks> {
        let f = self.body.diff.file_index(path)?;
        let file = index_file(&self.subject.index, &self.body.file_map, f)?;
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
        let here = self.lesson.rail.cursor.min(self.rail_items().len().saturating_sub(1));
        let item = self.rail_items().get(here).copied();
        if !self.lesson.rail.open.remove(&g) {
            self.lesson.rail.open.insert(g);
        }
        let items = self.rail_items();
        let on = item.filter(|i| items.contains(i)).or(Some(RailItem::Group(g)));
        if let Some(at) = on.and_then(|i| items.iter().position(|x| *x == i)) {
            self.lesson.rail.cursor = at;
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
        let Some(index) = self.subject.index.as_ref() else { return Vec::new() };
        look_entries(self.steps(), index, &self.reading.cover.file(), &self.reading.cover.excluded())
    }
    /// The row where look step `n`'s excerpt starts as the rows stand now: its first line, else its hunk's row, else its file's header.
    pub fn look_row(&self, n: usize) -> Option<usize> {
        let first = self.steps().get(n)?.live_excerpts().next()?.line_start;
        let (f, h) = self.step_place(n)?;
        self.line_row(f, h, first)
            .or_else(|| self.hunk_row(f, h))
            .or_else(|| rows::file_row(&self.body.rows, f as usize))
    }
    // ---- to Review ---------------------------------------------------------------------------------------------------------------
    /// "Next" in the player: the next step, and after the last one the closing card where the walkthrough has a rest (nothing otherwise).
    pub fn walk_next(&mut self, now: f64) {
        let last = self.lesson.walk.next_live().is_none();
        if last && !self.lesson.walk.closing && !self.lesson.walk.is_empty() && !self.rest().is_empty() {
            self.lesson.walk.close();
        } else {
            self.lesson.walk.next(now);
        }
    }
}
