//! The Changes view's model value: [`Change`], one per space the Change view is open for (and one more, parked inside it, while a commit or the uncommitted changes are shown), and the one thing it asks of what the
//! window keeps beside it ([`Views`]). Its methods are in the modules of this crate, one `impl` per concern; the window's own (they scroll the window, or touch the code view's state) are in `app/src/change/`.

use crate::blobs::{self};
use crate::parts::{Body, Browse, Kinds, Lesson, Nav, Reading, Subject, Writing};
use crate::cover::Cover;
use crate::layers::Panel;
use crate::notes::Notes;
use crate::rows::{self, Quiet, Reveals, Row};
use crate::split::Mates;
use crate::steps::{self, Check};
use crate::{Anchor, Left, Load, Loaded, Mode, Open, Rail, Want, columns, dwell, index_hunk, line_offsets, notes};
use rundr_explain::coverage::{Tally, Tick, is_countable};
use rundr_explain::model::{CoverageFile, NotesFile, Step};
use rundr_explain::whitespace::Ws;
use rune_kit::diff::{FileDiff, Side};
use std::borrow::Cow;
use rundr_settings::seq::Act;
use rune_kit::diff::{DiffState, Expand};
use std::collections::{BTreeMap, HashSet};

/// What the model asks of the state the window keeps beside each view (`Change::views`): nothing it could not do without, which is two things.
pub trait Views: Default {
    /// The narration's speed (a test seam the window reads from the environment: `change::seams::wpm`).
    fn wpm(&self) -> f64;
    /// A walkthrough was installed (or taken away): what was worked out for the last one (the placed diagram, the narration's spans, the pan) is dropped.
    fn forget_walkthrough(&mut self);
}

/// For the model's own tests and fixtures: no window state.
impl Views for () {
    fn wpm(&self) -> f64 {
        crate::walk::BASE_WPM
    }

    fn forget_walkthrough(&mut self) {}
}

/// What the window keeps beside a view's model, per view: the code view's documents, the pages' frames with rune's `Live` and the springs of the diagram's pan. The model never looks at it, except to
/// say that a walkthrough was installed and how fast the narration is ([`Views`]); `V` is the window's own type for it.
pub struct Change<V> {
    /// What the view shows besides the diff.
    pub mode: Mode,
    /// What the view is of: the change it pinned, the diff index and the texts behind it, the source it shows (the range, a commit, the uncommitted changes, a snapshot), the commits of the range, the working tree, and how the range stands with the repository.
    pub subject: Subject,
    /// What kind each changed file is, by the person's own rules and git's attributes, and whether the test files are hidden.
    pub kinds: Kinds,
    /// The diff as the kit parsed it, the rows over it (what Review lists), the layout they are in and the texts that are being fetched for the unchanged lines between hunks.
    pub body: Body,
    /// Where the person is in the rows: the cursor, the rows in view, the search, the keys typed so far, and what the last frame said of the scroll.
    pub nav: Nav,
    /// What has been read: the coverage and the session it is saved in, the dwell that counts lines as seen, and the gate in front of it.
    pub reading: Reading,
    /// What is being written on the change: the notes, the composer, the lines selected for the next note, and the panel in front of the diff.
    pub writing: Writing,
    /// The repository read from inside the view, at the change's head: the file list, the whole file open in place of the diff, the search, and the file tree.
    pub browse: Browse,
    /// The walkthrough: the session's steps and the rail, the player's one copy of its position, the diagram's plan, where Review was opened from, and making a walkthrough.
    pub lesson: Lesson,
    /// The prompt asking the agent about lines, or the list of agents it waits on ([`ask`]).
    pub ask: Option<rundr_automations::ask::Ask>,
    /// The ids of the notes on their way to an agent (typed and not answered yet, queued, or waiting for the choice of an agent): they count as sent, so a second press does not send them twice.
    pub told_flying: std::collections::BTreeSet<String>,
    /// While a commit is shown, the range's own view, parked here (see [`commits`]).
    pub parked: Option<Box<Change<V>>>,
    /// The request's existing discussion on this view's diff: its threads, where they sit among the rows and which are unfolded (see `discuss`).
    pub discuss: crate::discuss::Threads,
    /// What came of the notes and questions sent to an agent from this space: its send records, copied here by the window ([`crate::sends`]).
    pub sends: crate::sends::View,
    /// What the window keeps beside this view's model (see [`Views`]).
    pub views: V,
}

impl<V: Views> Change<V> {
    /// A view waiting for its change.
    pub fn new(load_id: u64) -> Change<V> {
        Change {
            mode: Mode::default(),
            subject: Subject::new(load_id),
            kinds: Kinds::default(),
            body: Body::default(),
            nav: Nav::default(),
            reading: Reading::default(),
            writing: Writing::default(),
            browse: Browse::default(),
            lesson: Lesson::default(),
            ask: None,
            told_flying: Default::default(),
            parked: None,
            discuss: crate::discuss::Threads::default(),
            sends: crate::sends::View::default(),
            views: V::default(),
        }
    }
}

impl<V: Views> Change<V> {
    /// A view that has its change: the patch parsed again by the kit (the same text the index was made from).
    pub fn ready(load_id: u64, loaded: Loaded, anchor: Option<&Anchor>) -> Change<V> {
        let mut v = Change::new(load_id);
        v.fill(loaded, anchor);
        v
    }
    /// The load's answer.
    pub fn fill(&mut self, loaded: Loaded, anchor: Option<&Anchor>) {
        self.fill_carrying(loaded, anchor, None);
    }
    /// [`Change::fill`] for a refresh: what the view had in the range it leaves (`left`) goes with it. Coverage and notes are added to
    /// the new session's (see [`cover::Cover::absorb`], [`notes::Notes::absorb`]), so what was read or written while the new range
    /// loaded is not lost, and the open composer is put back under the same hunk; where its hunk is gone, what was typed is saved as a
    /// note (listed as unanchored) rather than dropped. True when that is what became of the draft.
    pub fn fill_carrying(&mut self, loaded: Loaded, anchor: Option<&Anchor>, left: Option<Left<'_>>) -> bool {
        let Loaded { change, patch, index, blobs, session, extra, .. } = loaded;
        // Where threads sit is by the old range's numbers: they are placed again for the new one (`requests::discussion`).
        self.discuss_forget_places();
        // The composer first, while the range it is in is still the view's.
        let mut put_back = None;
        let mut draft_saved = false;
        if let (Some(left), Some(compose)) = (left.as_ref(), self.writing.compose)
            && let Some(place) = self.compose_place(compose)
        {
            if index.files.iter().any(|f| f.path == place.path && f.hunks.iter().any(|h| h.id == place.hunk_id)) {
                put_back = Some((compose, place));
            } else {
                draft_saved = matches!(self.compose_save(left.draft, left.now), Some(notes::Outcome::Created(_) | notes::Outcome::Updated(_)));
            }
        }
        let files = rune_kit::diff::parse(&patch);
        self.body.reveals = Reveals::new(&files);
        self.body.history.clear();
        self.body.new_lines.clear();
        self.body.columns = files.iter().flat_map(|f| f.hunks.iter().flat_map(|h| h.lines.iter())).map(|l| columns(&l.text)).max().unwrap_or(0);
        let last = files.iter().flat_map(|f| f.hunks.last().map(|h| h.new_start.max(h.old_start) + h.new_count.max(h.old_count))).max().unwrap_or(0);
        self.body.digits = (last.max(1).ilog10() + 1).max(3);
        self.body.ws = files.iter().map(|f| f.hunks.iter().map(rows::classify_kit).collect()).collect();
        self.body.ws_open.clear();
        self.body.diff = DiffState::new(files);
        self.body.delta_chars = self
            .body.diff
            .files()
            .iter()
            .map(|f| {
                let (adds, dels) = (f.additions(), f.deletions());
                let part = |n: usize| if n > 0 { 1 + n.to_string().len() } else { 0 };
                part(adds) + part(dels) + usize::from(adds > 0 && dels > 0)
            })
            .max()
            .unwrap_or(0);
        for (f, file) in self.body.diff.files().to_vec().iter().enumerate() {
            let lock = index.files.iter().find(|x| x.path == file.path()).is_some_and(|x| x.is_lock);
            if rows::initially_collapsed(file, lock) {
                self.body.diff.set_collapsed(f, true);
            }
        }
        self.body.file_map = self.body.diff.files().iter().map(|file| index.files.iter().position(|x| x.path == file.path()).filter(|n| index.files[*n].hunks.len() == file.hunks.len())).collect();
        let (dir, coverage, walkthrough, notes) = match session {
            Some(s) => (Some(s.dir), s.coverage, s.walkthrough, s.notes),
            None => (None, CoverageFile::default(), None, NotesFile::default()),
        };
        self.reading.cover = Cover::open(&index, coverage, dir.clone());
        self.writing.notes = Notes::open(notes, dir);
        self.reading.cover.set_excluded(&index, if self.body.hide_ws { rundr_explain::coverage::excluded_lines(&index) } else { Default::default() });
        if let Some(left) = &left {
            self.reading.cover.absorb(&index, left.cover, left.now);
            self.writing.notes.absorb(left.notes, left.now);
            // Which files were viewed: the same hunks, still viewed; other hunks, "Changed" (the digest the person saw stays in the coverage).
            if let Some(old) = self.subject.index.as_ref() {
                self.reading.cover.carry_files(old, left.cover, &index, left.now);
            }
        }
        // A file that is viewed (every hunk marked: the box, `M`, or `m` on each hunk) starts collapsed, as it was when it was ticked. A file read through by
        // dwell alone is not viewed and starts open.
        for f in 0..self.body.diff.files().len() {
            let file = &self.body.diff.files()[f];
            if self.reading.cover.summary().ticks.get(file.path()) == Some(&Tick::Viewed) {
                self.body.diff.set_collapsed(f, true);
            }
        }
        self.install_walkthrough(walkthrough);
        self.writing.selection = None;
        self.writing.compose = None;
        self.writing.panel = Panel::None;
        self.browse.buffer = None;
        self.reading.offer = false;
        self.reading.was_read = None;
        self.lesson.rail = Rail::default();
        self.reading.dwell.clear();
        self.reading.started = false;
        self.reading.moved = false;
        self.nav.scroll_seen.set(None);
        self.subject.load = if index.files.is_empty() { Load::Empty } else { Load::Ready };
        self.subject.change = Some(change);
        self.subject.index = Some(index);
        self.subject.blobs = Some(blobs);
        self.subject.notices = extra.notices;
        self.kinds.generated = extra.generated;
        self.kinds.visit = None;
        self.recompute_kinds();
        self.tree_rebuild();
        if let Some((compose, place)) = put_back {
            self.writing.compose = self.compose_placed(compose, &place);
        }
        self.rebuild_rows();
        self.nav.cursor = anchor.and_then(|a| self.locate(a)).unwrap_or(0);
        // A change that is viewed when it opens offers nothing: the offer is for the file that completes it while it is being read.
        self.reading.was_read = Some(self.all_viewed());
        draft_saved
    }
    pub fn fail(&mut self, message: String) {
        self.subject.load = Load::Failed(message);
    }
    /// Whether there is a diff to read.
    pub fn ready_to_read(&self) -> bool {
        self.subject.load == Load::Ready
    }
    /// How many files the rule before "viewed is explicit" counted as viewed and this one does not: files read through by dwell alone, never ticked
    /// (see `rundr_explain::coverage::read_through_unticked`). What the session's own coverage says, so a credit from a commit is not counted.
    pub fn unticked_reads(&self) -> usize {
        match self.subject.index.as_ref() {
            Some(index) => rundr_explain::coverage::read_through_unticked(index, &self.reading.cover.own(), &self.reading.cover.excluded()).len(),
            None => 0,
        }
    }
    // ---- coverage and the steps ---------------------------------------------------------------
    /// Whether line `i` of hunk `h` of file `f` has been seen.
    pub fn line_seen(&self, f: usize, h: usize, i: usize) -> bool {
        index_hunk(&self.subject.index, &self.body.file_map, f, h).is_some_and(|(_, hunk)| self.reading.cover.line_seen(hunk, i as u32))
    }
    /// A file's figures when it counts (it has changed lines and is not a lock file, a deleted file or a binary one).
    pub fn file_figures(&self, f: usize) -> Option<Tally> {
        let path = self.body.diff.files().get(f)?.path();
        self.reading.cover.summary().files.get(path).copied().filter(|t| t.lines_total > 0)
    }
    /// The change's changed lines seen and in all, and its hunks read and in all.
    pub fn total(&self) -> Tally {
        self.reading.cover.summary().total
    }
    /// The one count of files: the files that count, how many are viewed, and the files that are not counted.
    pub fn file_count(&self) -> crate::count::FileCount {
        crate::count::FileCount::of(&self.reading.cover.summary())
    }
    /// A changed line of a counted file that has not been seen yet.
    pub fn unseen(&self, f: u32, h: u32, i: u32) -> bool {
        index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize)
            .is_some_and(|(file, hunk)| is_countable(file) && hunk.lines.get(i as usize).is_some_and(|l| l.is_changed()) && !self.reading.cover.is_excluded(&hunk.id, i) && !self.reading.cover.line_seen(hunk, i))
    }
    /// Looks at what is in view at `now` (the window's clock) and marks the changed lines that have been in view for
    /// `dwell` seconds. `active`: watching is allowed (the window is active, this view is in front in Review, nothing is
    /// open over it and a key has been pressed); when it is not, what was watched is forgotten, so the time starts
    /// again. True when coverage changed.
    pub fn watch(&mut self, active: bool, now: f64, dwell: f64) -> bool {
        let end = self.nav.visible.end.min(self.body.rows.len());
        let rows: Vec<Row> = if active && self.ready_to_read() { self.body.rows[self.nav.visible.start.min(end)..end].to_vec() } else { Vec::new() };
        self.watch_rows(&rows, active, now, dwell)
    }
    /// [`Change::watch`] for the rows `rows` (Review's are the ones in its viewport; the Read layout's, those of the also-files it unfolded in
    /// place that are in its own).
    pub fn watch_rows(&mut self, rows: &[Row], active: bool, now: f64, dwell: f64) -> bool {
        if !active || !self.ready_to_read() {
            self.reading.dwell.clear();
            return false;
        }
        // A split row holds two lines, and both are read with it.
        let in_view: Vec<dwell::Key> = rows
            .iter()
            .flat_map(|row| match *row {
                Row::Line { f, h, i } => [Some(i), self.mate(f as usize, h as usize, i as usize)].into_iter().flatten().filter(|&line| self.unseen(f, h, line)).map(|line| (f, h, line)).collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect();
        self.reading.dwell.observe(in_view, now);
        let mut by_hunk: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for (f, h, i) in self.reading.dwell.take_due(now, dwell) {
            by_hunk.entry((f, h)).or_default().push(i);
        }
        let mut changed = false;
        for ((f, h), lines) in by_hunk {
            if let (Some(index), Some((file, hunk))) = (self.subject.index.as_ref(), index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize)) {
                changed |= self.reading.cover.mark_seen(index, file, hunk, &lines, now);
            }
        }
        changed
    }
    /// When the first line in view is due to be marked, on the window's clock.
    pub fn next_due(&self, dwell: f64) -> Option<f64> {
        self.reading.dwell.next_due(dwell)
    }
    /// Forgets what was in view: the view lost the keyboard or the screen.
    pub fn unwatch(&mut self) {
        self.reading.dwell.clear();
    }
    /// What a file's box shows: `Viewed` when every hunk of it that counts is marked (lines seen by dwell never make one), `Changed` when the file
    /// was viewed and the range now has other hunks in it, none when it is not viewed or does not count.
    pub fn tick(&self, f: usize) -> Option<Tick> {
        let path = self.body.diff.files().get(f)?.path();
        self.reading.cover.summary().ticks.get(path).copied()
    }
    /// The steps of the session's walkthrough (none for a summary, or no walkthrough).
    pub fn steps(&self) -> &[Step] {
        steps::of(self.lesson.walkthrough.as_ref())
    }
    /// Whether Review shows the rail of steps.
    pub fn has_rail(&self) -> bool {
        self.mode == Mode::Review && self.ready_to_read() && !self.steps().is_empty()
    }
    /// How step `n`'s box in the rail looks.
    pub fn check_of(&self, n: usize) -> Check {
        match (self.steps().get(n), self.subject.index.as_ref()) {
            (Some(step), Some(index)) => steps::check(step, index, &self.reading.cover.file(), &self.reading.cover.excluded()),
            _ => Check::Open,
        }
    }
    /// How far the walkthrough's steps are (see [`rundr_explain::coverage::steps_done`]): the steps that count and how many are done.
    pub fn steps_progress(&self) -> rundr_explain::coverage::StepsDone {
        match self.subject.index.as_ref() {
            Some(index) => rundr_explain::coverage::steps_done(self.steps(), index, &self.reading.cover.file(), &self.reading.cover.excluded()),
            None => Default::default(),
        }
    }
    /// The one count of the walkthrough's steps (the tab, the list, the rail and the bar's tooltip write theirs from it).
    pub fn step_count(&self) -> crate::count::StepCount {
        crate::count::StepCount::of(self.steps_progress(), self.steps().len())
    }
    /// The step the cursor is in: the one the player is on (`walk.step`) when its excerpt holds the cursor's line, so Review and the
    /// player agree about the step when two overlap; else the step that owns the hunk under the cursor: the first on that hunk whose
    /// lines hold the cursor's line, else the first on the hunk; none when no step is on it (or the cursor is on a file's header).
    pub fn step_at_cursor(&self) -> Option<usize> {
        let (f, h, lines): (u32, u32, Vec<u32>) = match self.row(self.nav.cursor)? {
            Row::Ws { f, h } | Row::Saved { f, h, .. } | Row::Thread { f, h, .. } | Row::Compose { f, h } => (f, h, Vec::new()),
            // A row can hold two lines (a split row; a whitespace-only pair drawn as one): either may be the step's.
            Row::Line { f, h, i } => (f, h, self.row_lines(f as usize, h as usize, i)),
            Row::Bar { f, gap } | Row::Ctx { f, gap, .. } => (f, gap, Vec::new()),
            Row::File(_) | Row::Note(_) | Row::Code { .. } => return None,
        };
        let (_, hunk) = index_hunk(&self.subject.index, &self.body.file_map, f as usize, h as usize)?;
        let holds = |s: &Step, l: &u32| steps::holds(s, &hunk.id, *l);
        if self.steps().get(self.lesson.walk.step).is_some_and(|s| lines.iter().any(|l| holds(s, l))) {
            return Some(self.lesson.walk.step);
        }
        let holding = lines.iter().find_map(|l| steps::owner(self.steps(), &hunk.id, Some(*l)).filter(|n| holds(&self.steps()[*n], l)));
        holding.or_else(|| steps::owner(self.steps(), &hunk.id, lines.first().copied()))
    }
    /// The row to put the cursor on for line `line` of hunk `h` of file `f` (the hunk's own row with none), after opening what hides it: a
    /// folded file unfolds, and a hunk folded to one bar of whitespace-only changes (`Row::Ws`) opens when a line of it is asked for, like a
    /// press on the bar does, so that the line is a row and is seen. A jump to a hunk itself lands on its bar. A line with no row of its own (the
    /// removed half of a whitespace-only pair, which is drawn with its added partner) is its partner's row; a line that is nowhere falls back to the
    /// hunk's row. `None` when the file or the hunk is not in the rows.
    pub fn reveal(&mut self, f: usize, h: usize, line: Option<u32>) -> Option<usize> {
        self.body.diff.files().get(f)?;
        // A jump to a test file that is hidden shows it for this visit: the person asked for that code.
        self.show_hidden(f);
        if self.body.diff.collapsed(f) {
            self.body.diff.set_collapsed(f, false);
            self.rebuild_rows();
        }
        let (fu, hu) = (f as u32, h as u32);
        if line.is_some() && self.body.rows.contains(&Row::Ws { f: fu, h: hu }) {
            self.open_quiet(fu, hu);
        }
        line.and_then(|i| self.line_row(fu, hu, i)).or_else(|| self.hunk_row(fu, hu))
    }
    /// The row a hunk starts at: the whitespace-only bar that stands for it, or the first row of its block (the rows have no hunk headers).
    pub fn hunk_row(&self, f: u32, h: u32) -> Option<usize> {
        self.body.rows
            .iter()
            .position(|r| matches!(*r, Row::Ws { f: rf, h: rh } if (rf, rh) == (f, h)))
            .or_else(|| self.body.rows.iter().position(|r| matches!(*r, Row::Line { f: rf, h: rh, .. } | Row::Saved { f: rf, h: rh, .. } | Row::Thread { f: rf, h: rh, .. } | Row::Compose { f: rf, h: rh } if (rf, rh) == (f, h))))
    }
    /// `space s`: the keys go to the rail of steps, or back to the diff. Without a rail nothing moves.
    pub fn toggle_rail(&mut self) {
        if !self.has_rail() {
            return;
        }
        if !self.lesson.rail.focus {
            self.lesson.rail.cursor = self.step_at_cursor().unwrap_or(self.lesson.rail.cursor).min(self.rail_items().len().saturating_sub(1));
        }
        self.lesson.rail.focus = !self.lesson.rail.focus;
    }
    // ---- rows ---------------------------------------------------------------------
    pub fn rebuild_rows(&mut self) {
        let before = self.body.rows.get(self.nav.cursor).copied();
        self.rebuild_rows_keeping(before);
    }
    /// The hunks of whitespace-only changes that stay open while "hide whitespace changes" is on: the ones opened from their bar, and the one
    /// the selection is in.
    pub fn quiet_open(&self) -> HashSet<(u32, u32)> {
        let mut open = self.body.ws_open.clone();
        open.extend(self.writing.selection.map(|s| (s.f, s.h)));
        open
    }
    /// "Hide whitespace changes" on or off for this view: the rows and the figures change, the diff and what is stored do not. True when it
    /// was another setting. Not before the change has loaded: the flag is all there is to set then, and the load reads it.
    pub fn set_hide_whitespace(&mut self, on: bool) -> bool {
        if self.body.hide_ws == on {
            return false;
        }
        self.body.hide_ws = on;
        self.body.ws_open.clear();
        if let Some(index) = self.subject.index.as_ref() {
            self.reading.cover.set_excluded(index, if on { rundr_explain::coverage::excluded_lines(index) } else { Default::default() });
            self.reading.dwell.clear();
            self.rebuild_rows();
        }
        true
    }
    /// What line `i` of hunk `h` of file `f` is under "hide whitespace changes": [`Ws::No`] while the option is off and for a real change. A
    /// line that is not `No` is drawn as an unchanged line, is outside the totals, and, removed with a partner, has no row of its own.
    pub fn quiet_class(&self, f: usize, h: usize, i: usize) -> Ws {
        if !self.body.hide_ws {
            return Ws::No;
        }
        self.body.ws.get(f).and_then(|hunks| hunks.get(h)).and_then(|lines| lines.get(i)).copied().unwrap_or(Ws::No)
    }
    /// Whether line `i` of hunk `h` of file `f` is a removed line that is drawn together with its added partner: it has no row.
    pub fn line_hidden(&self, f: usize, h: usize, i: usize) -> bool {
        let removed = self.body.diff.files().get(f).and_then(|file| file.hunks.get(h)).and_then(|hunk| hunk.lines.get(i)).is_some_and(|l| l.kind == rune_kit::diff::LineKind::Removed);
        removed && matches!(self.quiet_class(f, h, i), Ws::Pair(_))
    }
    /// How many changed lines a folded hunk of whitespace-only changes holds (what its bar says).
    pub fn quiet_count(&self, f: usize, h: usize) -> usize {
        self.body.ws.get(f).and_then(|hunks| hunks.get(h)).map_or(0, |lines| lines.iter().filter(|w| **w != Ws::No).count())
    }
    /// The whitespace-only hunk bar `Enter`, `z o` or a press opens: its hunk shows as it is, a header and its lines.
    pub fn open_quiet(&mut self, f: u32, h: u32) {
        self.body.ws_open.insert((f, h));
        self.rebuild_rows();
    }
    /// [`Change::rebuild_rows`] with the cursor kept on `before` (`None`: on its place in the list). While the file buffer
    /// is open the diff's rows are not the ones drawn: they are laid out again when it closes.
    pub fn rebuild_rows_keeping(&mut self, before: Option<Row>) {
        if self.defer_rows() {
            return;
        }
        let open = self.quiet_open();
        let quiet = self.body.hide_ws.then_some(Quiet { classes: &self.body.ws, open: &open });
        self.body.mates = if self.body.split { Mates::build(self.body.diff.files(), self.body.hide_ws.then_some(self.body.ws.as_slice())) } else { Mates::default() };
        let hidden = self.hidden_files();
        self.body.rows = rows::build_rows(&self.body.diff, &self.body.reveals, &self.inserts(), quiet.as_ref(), self.body.split.then_some(&self.body.mates), &hidden);
        self.body.rows_rev += 1;
        if let Some(row) = before {
            // A removed line whose row is its added partner's (the layout changed, or the pairs did) is that row.
            let row = match row {
                Row::Line { f, h, i } if !self.body.rows.contains(&row) => self.mate(f as usize, h as usize, i as usize).map_or(row, |m| Row::Line { f, h, i: m }),
                row => row,
            };
            self.nav.cursor = rows::keep(&self.body.rows, row, self.nav.cursor);
        }
        self.nav.cursor = self.nav.cursor.min(self.body.rows.len().saturating_sub(1));
    }
    pub fn row(&self, i: usize) -> Option<Row> {
        self.body.rows.get(i).copied()
    }
    /// Where the cursor's row is, by what is on it.
    pub fn anchor(&self) -> Option<Anchor> {
        let row = self.row(self.nav.cursor)?;
        // A line of the file buffer is nowhere in the diff: the cursor that is remembered is the diff's, which waits.
        let file = self.body.diff.files().get(row.file())?;
        let path = file.path().to_owned();
        let hunks = file.hunks.len() as u32;
        Some(match row {
            Row::File(_) | Row::Note(_) | Row::Code { .. } => Anchor { path, hunk: None, line: None },
            Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => Anchor { path, hunk: Some(h), line: None },
            Row::Line { h, i, .. } => Anchor { path, hunk: Some(h), line: Some(i) },
            Row::Bar { gap, .. } | Row::Ctx { gap, .. } => Anchor { path, hunk: Some(gap).filter(|g| *g < hunks), line: None },
        })
    }
    /// The row an anchor names, or its hunk's header, or its file's.
    pub fn locate(&self, a: &Anchor) -> Option<usize> {
        let f = self.body.diff.file_index(&a.path)? as u32;
        let find = |row: Row| self.body.rows.iter().position(|r| *r == row);
        let in_file = || find(Row::File(f));
        match (a.hunk, a.line) {
            (Some(h), Some(i)) => self.line_row(f, h, i).or_else(|| self.hunk_row(f, h)).or_else(in_file),
            (Some(h), None) => self.hunk_row(f, h).or_else(in_file),
            _ => in_file(),
        }
    }
    /// The title a hunk's header shows: the signature in the index (what git found above the hunk), else the kit's
    /// own reading of the same patch, else `path:line`.
    pub fn hunk_title(&self, f: usize, h: usize) -> String {
        let Some(file) = self.body.diff.files().get(f) else { return String::new() };
        let Some(hunk) = file.hunks.get(h) else { return String::new() };
        let section = self
            .subject.index
            .as_ref()
            .and_then(|i| i.files.iter().find(|x| x.path == file.path()))
            .filter(|x| x.hunks.len() == file.hunks.len())
            .map_or(hunk.section.as_str(), |x| x.hunks[h].section.as_str());
        rows::hunk_title(section, file.path(), rows::hunk_line(file, hunk))
    }
    /// The words of a bar.
    pub fn bar_text(&self, f: usize, gap: usize) -> String {
        match self.body.diff.hidden(f, gap).unwrap_or(0) {
            1 => "1 unchanged line".to_owned(),
            n => format!("{n} unchanged lines"),
        }
    }
    /// The words of a hunk's bar while its whitespace-only changes are hidden.
    pub fn ws_text(&self, f: usize, h: usize) -> String {
        match self.quiet_count(f, h) {
            1 => "whitespace only \u{b7} 1 line".to_owned(),
            n => format!("whitespace only \u{b7} {n} lines"),
        }
    }
    /// An unchanged line opened from a range, from the file's whole new text.
    pub fn ctx_text(&self, f: usize, new: u32) -> &str {
        let (Some(file), Some(lines)) = (self.body.diff.files().get(f), self.body.new_lines.get(&f)) else { return "" };
        let (Some(text), Some(&(a, b))) = (file.text(Side::New), lines.get((new as usize).wrapping_sub(1))) else { return "" };
        text.get(a as usize..b as usize).unwrap_or("")
    }
    /// What a row says, which is also what search looks through.
    pub fn text_of(&self, row: Row) -> Cow<'_, str> {
        let files = self.body.diff.files();
        match row {
            Row::File(f) => Cow::Borrowed(files[f as usize].path()),
            Row::Note(_) | Row::Compose { .. } => Cow::Borrowed(""),
            Row::Bar { f, gap } => Cow::Owned(self.bar_text(f as usize, gap as usize)),
            Row::Ctx { f, new, .. } => Cow::Borrowed(self.ctx_text(f as usize, new)),
            Row::Ws { f, h } => Cow::Owned(self.ws_text(f as usize, h as usize)),
            // A split row's two halves are one text for search (the old half's, a line break, the new half's): a match is on one side or the other
            // by where it is in it, and no query holds a line break.
            Row::Line { f, h, i } => {
                let lines = &files[f as usize].hunks[h as usize].lines;
                match self.mate(f as usize, h as usize, i as usize) {
                    Some(_) => {
                        let pair = self.pair_at(f as usize, h as usize, i);
                        let (old, new) = (pair.old.unwrap_or(i), pair.new.unwrap_or(i));
                        Cow::Owned(format!("{}\n{}", lines[old as usize].text, lines[new as usize].text))
                    }
                    None => Cow::Borrowed(lines[i as usize].text.as_str()),
                }
            }
            Row::Saved { n, .. } => Cow::Owned(self.writing.notes.get(n as usize).map(|note| note.body.clone()).unwrap_or_default()),
            Row::Thread { t, .. } => Cow::Owned(self.discuss.text_of(t as usize)),
            Row::Code { no } => Cow::Borrowed(self.buffer_text(no)),
        }
    }
    // ---- the cursor -----------------------------------------------------------------
    /// One motion of the buffer: where the cursor goes.
    pub fn motion(&self, act: Act) -> Option<usize> {
        let n = self.body.rows.len();
        let page = self.nav.visible.len().max(2);
        Some(match act {
            Act::Down => rows::line_down(n, self.nav.cursor),
            Act::Up => rows::line_up(n, self.nav.cursor),
            Act::Top => 0,
            Act::Bottom => rows::to_bottom(n),
            Act::HalfDown => rows::half_page_down(n, self.nav.cursor, page),
            Act::HalfUp => rows::half_page_up(n, self.nav.cursor, page),
            Act::NextHunk => rows::next_hunk_start(&self.body.rows, self.nav.cursor),
            Act::PrevHunk => rows::prev_hunk_start(&self.body.rows, self.nav.cursor),
            Act::NextFile => rows::next_file(&self.body.rows, self.nav.cursor),
            Act::PrevFile => rows::prev_file(&self.body.rows, self.nav.cursor),
            _ => return None,
        })
    }
    // ---- folding and opening ------------------------------------------------------------
    /// `z k` and `z j` on a bar: opens a chunk of its lines, up or down. `Err` has what has to be fetched first; `Ok(false)`:
    /// the cursor is not on a bar.
    pub fn open_chunk_at_cursor(&mut self, how: Open) -> Result<bool, Want> {
        let Some(Row::Bar { f, gap }) = self.row(self.nav.cursor) else { return Ok(false) };
        self.open(Want { file: f as usize, gap: gap as usize, how }).map(|_| true)
    }
    /// Opens lines now when the file has its texts; else says what to fetch.
    pub fn open(&mut self, want: Want) -> Result<(), Want> {
        let Some(file) = self.body.diff.files().get(want.file) else { return Ok(()) };
        if !file.expandable() {
            return Err(want);
        }
        let hunks = file.hunks.len();
        let Want { file: f, gap, how } = want;
        let mut did = false;
        match how {
            Open::All => did |= self.expand(f, gap, Expand::All),
            // Every range of the file (expand all).
            Open::Every => {
                for g in 0..=hunks {
                    did |= self.expand(f, g, Expand::All);
                }
            }
            // After the last hunk there is nothing below to grow from: the kit would grow the same lines as `Down`.
            Open::Up if gap < hunks => did |= self.expand(f, gap, Expand::Up),
            Open::Up => {}
            Open::Down => did |= self.expand(f, gap, Expand::Down),
        }
        if did {
            let from = self.nav.cursor;
            self.rebuild_rows();
            if self.nav.cursor > from && self.nav.cursor + rows::SCROLL_MARGIN >= self.nav.visible.end {
                self.nav.reveal = Some(from);
            }
        }
        Ok(())
    }
    pub fn expand(&mut self, f: usize, gap: usize, how: Expand) -> bool {
        let did = self.body.reveals.expand(&mut self.body.diff, f, gap, how);
        if did {
            self.body.history.push((f, gap, how));
        }
        did
    }
    /// File `file` read as two texts (the answer of a fetch): the file now holds them, and what was waiting opens.
    pub fn texts_arrived(&mut self, want: Want, texts: Result<(String, String), String>) -> Result<(), String> {
        let (old, new) = texts?;
        let Some(original) = self.body.diff.files().get(want.file) else { return Ok(()) };
        let opened = blobs::opened(original, &old, &new)?;
        let lines = line_offsets(&new);
        // The file's own lines can be wider, and number higher, than anything in a hunk.
        self.body.digits = self.body.digits.max((lines.len() as u32).max(1).ilog10() + 1);
        self.body.columns = self.body.columns.max(new.lines().map(columns).max().unwrap_or(0));
        let collapsed: Vec<bool> = (0..self.body.diff.files().len()).map(|f| self.body.diff.collapsed(f)).collect();
        let mut files: Vec<FileDiff> = self.body.diff.files().to_vec();
        files[want.file] = opened;
        self.body.diff.set_files(files);
        for (f, folded) in collapsed.into_iter().enumerate() {
            self.body.diff.set_collapsed(f, folded);
        }
        self.body.reveals = Reveals::new(self.body.diff.files());
        for (f, gap, how) in std::mem::take(&mut self.body.history) {
            self.expand(f, gap, how);
        }
        self.body.new_lines.insert(want.file, lines);
        self.body.fetching.retain(|w| w.file != want.file);
        // What the person asked for, now that it can be done.
        let _ = self.open(want);
        self.rebuild_rows();
        Ok(())
    }
    // ---- search ----------------------------------------------------------------------
    pub fn matches(&self) -> Vec<rows::Match> {
        rows::search_rows(self.body.rows.len(), |i| self.text_of(self.body.rows[i]), &self.nav.search.query)
    }
    /// `/`: the input opens; Escape will put things back as they are now.
    pub fn search_begin(&mut self) {
        self.nav.search.origin = Some((self.nav.cursor, self.nav.search.query.clone(), self.nav.search.at));
        self.nav.search.open = true;
    }
    // ---- what the footer says ----------------------------------------------------------
}
