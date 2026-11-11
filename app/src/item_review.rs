//! The review surface of one work item: what its worktree changed against the merge base with its target (a patch,
//! read by the kit's diff parser), the request's unresolved threads placed on the lines they refer to, and a note
//! sent to the worker about the lines the person selected. This is its state and its logic; `views/item.rs` draws it.
//!
//! The diff is computed by `rundr_lead::diff` with `git` in the worktree, the threads fetched with
//! `forge::feedback`, each off the UI thread; a result belongs to the item and the generation it was asked for,
//! so one that arrives after the surface moved on is dropped. A load is asked for only when the item's request
//! or its worktree actually changed (or on Refresh); a newer load stops the older one's `git`. Nothing is ever
//! written to the forge.

use crate::state::{Overlay, Rundr};
use rundr_lead::diff::{Change, Changed, Compared, Omitted, Outcome};
use rundr_lead::exec::Cancel;
use rundr_lead::forge::Feedback;
use rundr_lead::{Review, ReviewState, Thread, ThreadSide, WorkItem};
use rune::{TextEdit, Tx};
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, FileStatus, LineRange, LineRef, Side, parse};
use rune_kit::{FileNode, FileTree, TreeModel};
use serde_json::json;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering;

/// Lines of unchanged code kept around a change when the patch is a whole file.
pub const CONTEXT: u32 = 3;

/// Where loading the change stands.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    /// Nothing asked for yet.
    #[default]
    Idle,
    Loading,
    /// There is a change to show.
    Ready,
    /// The worktree matches its merge base.
    Empty,
    /// The worktree's folder is gone.
    Missing(String),
    Failed(String),
}

/// Where the request's threads stand.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Threads {
    #[default]
    Idle,
    Loading,
    Done,
    /// The branch has no request (yet): no threads to show.
    NoRequest,
    Failed(String),
}

/// One changed file, as the file tree lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    pub path: String,
    pub old_path: Option<String>,
    pub change: Change,
    pub added: u32,
    pub removed: u32,
    pub binary: bool,
    /// The index of its diff in the `DiffState`, when its patch is shown (not when it was cut for size).
    pub diff: Option<usize>,
    /// Unresolved threads that are about this file.
    pub threads: u32,
    /// Why the file has no patch, as the word its badge shows (`None`: it has one, or none was asked for).
    pub left_out: Option<&'static str>,
}

/// A thread placed on a line of the diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub thread: usize,
    pub file: usize,
    pub side: Side,
    pub line: u32,
}

/// Why a thread is listed in the head and not under a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No file, or no line: a thread about the request, not a place.
    NoLine,
    /// The forge says the code has changed since it was written.
    Outdated,
    /// Its file or its line is not in what the diff shows.
    NotShown,
    /// The worktree is not the request's head (or the line's text is not what the thread was written on): a line
    /// number of the pushed version may point at other code here, so it is not drawn on any line.
    MaybeMoved,
}

impl Why {
    /// What the list says after the place.
    pub fn note(self) -> &'static str {
        match self {
            Why::NoLine => "",
            Why::Outdated => " (outdated: the code has changed since)",
            Why::NotShown => " (not on a line this diff shows)",
            Why::MaybeMoved => " (may have moved: this worktree is not the request's pushed version)",
        }
    }
}

/// A thread listed in the head, by index in `threads`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub thread: usize,
    pub why: Why,
}

/// The parts of a request that decide what the surface shows: a change in any of them is a reason to read the change and
/// the threads again (checks, approvals and the title are not).
pub fn load_key(r: &Review) -> (ReviewState, String, u32, String, Option<u64>) {
    (r.state, r.head.clone(), r.unresolved, r.target.clone(), r.number)
}

/// What the forge said about a request's threads: its head commit, the review threads and a reviewer's own summaries.
pub struct Read {
    pub head: String,
    pub threads: Vec<Thread>,
    pub summaries: Vec<Thread>,
}

/// A note being sent: what the field held and which lines were selected when Send was pressed, to tell afterwards what
/// the person has typed or selected since.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub raw: String,
    pub selection: Option<LineRange>,
}

/// The note of an item the surface is not showing: kept for the session.
struct Draft {
    note: TextEdit,
    pending: Option<Pending>,
    error: Option<String>,
}

/// The surface's state: one item at a time.
pub struct ItemReview {
    /// The work item shown (empty: none).
    pub id: String,
    pub phase: Phase,
    pub compared: Option<Compared>,
    pub files: Vec<FileMeta>,
    /// Files that are in the list with no patch, each with why (too big, unreadable, a repository of its own, too many).
    pub omitted: Vec<Omitted>,
    pub diff: DiffState,
    pub tree: TreeModel<FileNode<FileMeta>>,
    /// The file shown (its path).
    pub selected: Option<String>,
    /// The request's unresolved review threads: as many as the sidebar and the board count.
    pub threads: Vec<Thread>,
    /// A reviewer's own words with the changes they asked for (GitHub): listed, not counted.
    pub summaries: Vec<Thread>,
    /// The request's head commit as the forge gave it (empty: not known): what the worktree is compared with to tell
    /// whether the threads' line numbers are this worktree's.
    pub request_head: String,
    pub threads_phase: Threads,
    pub landed: Vec<Landed>,
    /// Threads listed in the head and not under a line, each with why.
    pub orphans: Vec<Orphan>,
    /// The thread navigation stands at (index in `landed`).
    pub at_thread: Option<usize>,
    /// The note for the worker, and what became of sending it.
    pub note: TextEdit,
    pub sending: bool,
    /// What the field and the selection were when the note in flight was sent.
    pub pending: Option<Pending>,
    pub send_error: Option<String>,
    /// The last note was delivered (the surface says so until the next selection).
    pub sent: bool,
    /// The message of the last send in a scene (a scene sends nothing; a test reads it).
    pub last_message: Option<String>,
    /// Whether every unchanged range between hunks can be opened.
    pub expandable: bool,
    /// Bumped for every load asked for: an answer for an older one is dropped.
    pub generation: u64,
    /// Stops the `git` of the load in flight when a newer one is asked for.
    pub cancel: Cancel,
    /// A change is being read (its `git` runs now).
    pub loading_diff: bool,
    /// Thread fetches running now (`gh` and `glab` are not stopped; across items too), and whether another was asked for
    /// meanwhile: it runs when they are done.
    pub(crate) threads_running: u32,
    pub(crate) threads_again: bool,
    /// The worktree's state is being looked at (to see whether the change shown is out of date).
    pub(crate) checking: bool,
    patch_hash: u64,
    /// The file last shown of each item, so reopening an item comes back to it.
    remembered: HashMap<String, String>,
    /// The unsent note of each item the surface is not showing.
    drafts: HashMap<String, Draft>,
}

impl Default for ItemReview {
    fn default() -> ItemReview {
        ItemReview {
            id: String::new(),
            phase: Phase::Idle,
            compared: None,
            files: Vec::new(),
            omitted: Vec::new(),
            diff: DiffState::new(Vec::new()),
            tree: TreeModel::new(),
            selected: None,
            threads: Vec::new(),
            summaries: Vec::new(),
            request_head: String::new(),
            threads_phase: Threads::Idle,
            landed: Vec::new(),
            orphans: Vec::new(),
            at_thread: None,
            note: TextEdit::new(""),
            sending: false,
            pending: None,
            send_error: None,
            sent: false,
            last_message: None,
            expandable: false,
            generation: 0,
            cancel: Cancel::default(),
            loading_diff: false,
            threads_running: 0,
            threads_again: false,
            checking: false,
            patch_hash: 0,
            remembered: HashMap::new(),
            drafts: HashMap::new(),
        }
    }
}

fn hash_of(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Where each thread goes: under a line of a file's diff, or listed in the head with why. A line is the one the thread's own
/// `side` numbers (an old-side thread, on a deleted line, is under the old line, not the new line with that number).
/// A thread whose line is of the pushed version is drawn only where it still points at what it was written on: when
/// the thread carries the text of its line (`anchor`), where the line's text is that; else only when the worktree is the
/// request's head (`at_head`, no edits on top). Anywhere else it is listed as possibly moved, never put on a wrong line.
pub fn place(threads: &[Thread], files: &[FileDiff], at_head: bool) -> (Vec<Landed>, Vec<Orphan>) {
    let mut landed = Vec::new();
    let mut orphans = Vec::new();
    for (i, t) in threads.iter().enumerate() {
        let spot = (|| -> Result<(usize, Side, u32), Why> {
            let (Some(path), Some(line)) = (t.path.as_deref(), t.line) else { return Err(Why::NoLine) };
            if t.outdated {
                return Err(Why::Outdated);
            }
            let file = files.iter().position(|f| f.new_path.as_deref() == Some(path) || (f.new_path.is_none() && f.old_path.as_deref() == Some(path))).ok_or(Why::NotShown)?;
            let side = if t.side == ThreadSide::Old { Side::Old } else { Side::New };
            let shown = files[file].hunks.iter().flat_map(|h| &h.lines).find(|l| l.number(side) == Some(line)).ok_or(Why::NotShown)?;
            let same = match &t.anchor {
                Some(anchor) => shown.text.trim_end() == anchor.trim_end(),
                None => at_head,
            };
            if same { Ok((file, side, line)) } else { Err(Why::MaybeMoved) }
        })();
        match spot {
            Ok((file, side, line)) => landed.push(Landed { thread: i, file, side, line }),
            Err(why) => orphans.push(Orphan { thread: i, why }),
        }
    }
    landed.sort_by_key(|l| (l.file, l.side, l.line, l.thread));
    (landed, orphans)
}

/// The order the file tree lists paths in: at each level the folders come before the files, each by natural order of name.
pub fn tree_order(a: &str, b: &str) -> std::cmp::Ordering {
    let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    for i in 0..pa.len().min(pb.len()) {
        if pa[i] == pb[i] {
            continue;
        }
        let (dir_a, dir_b) = (i + 1 < pa.len(), i + 1 < pb.len());
        return dir_b.cmp(&dir_a).then_with(|| rune_kit::natural_cmp(pa[i], pb[i]));
    }
    pa.len().cmp(&pb.len())
}

/// Where a line of the diff is in the file as it is now: its number on the new side, if it has one. A deleted line is
/// not in the file (`None`). An unchanged line the diff gives by its old number has its new one (the lines of the changes
/// above it moved it); that holds inside a hunk and in a range between hunks that was opened.
fn new_number(file: &FileDiff, at: LineRef) -> Option<u32> {
    if at.side == Side::New {
        return Some(at.line);
    }
    if let Some(line) = file.hunks.iter().flat_map(|h| &h.lines).find(|l| l.old == Some(at.line)) {
        return line.new;
    }
    // Between hunks: the offset the hunks before it left (old and new counts differ by what they added and removed).
    let first = |start: u32, count: u32| if count == 0 { start + 1 } else { start.max(1) };
    let mut delta = 0i64;
    for h in &file.hunks {
        let (old_first, new_first) = (first(h.old_start, h.old_count), first(h.new_start, h.new_count));
        if old_first > at.line {
            break;
        }
        delta = i64::from(new_first + h.new_count) - i64::from(old_first + h.old_count);
    }
    u32::try_from(i64::from(at.line) + delta).ok()
}

/// The new-side line a deleted line (by its old number) stands before: the next line of its hunk that is in the file now,
/// else the last one before it.
fn after_deletion(file: &FileDiff, old: u32) -> Option<u32> {
    let hunk = file.hunks.iter().find(|h| h.lines.iter().any(|l| l.old == Some(old)))?;
    let at = hunk.lines.iter().position(|l| l.old == Some(old))?;
    hunk.lines[at..].iter().find_map(|l| l.new).or_else(|| hunk.lines[..at].iter().rev().find_map(|l| l.new))
}

/// The text of line `n` of `side`: a line of a hunk, else of the whole file when the diff has it (an opened range).
fn side_text(file: &FileDiff, side: Side, n: u32) -> Option<String> {
    if let Some(l) = file.hunks.iter().flat_map(|h| &h.lines).find(|l| l.number(side) == Some(n)) {
        return Some(l.text.clone());
    }
    file.text(side)?.lines().nth(n.checked_sub(1)? as usize).map(str::to_owned)
}

fn change_of(status: FileStatus) -> Change {
    match status {
        FileStatus::Added => Change::Added,
        FileStatus::Deleted => Change::Deleted,
        FileStatus::Renamed | FileStatus::Copied => Change::Renamed,
        FileStatus::Modified => Change::Modified,
    }
}

impl ItemReview {
    /// What `diff` of the file at `path` is, by its path after the change (before it, for a deleted file).
    fn diff_index(files: &[FileDiff], path: &str) -> Option<usize> {
        files.iter().position(|f| f.new_path.as_deref() == Some(path) || (f.new_path.is_none() && f.old_path.as_deref() == Some(path)))
    }

    /// Reads the patch of `files` into the diff, the file list and the tree.
    fn show(&mut self, changed: &[Changed], patch: &str, full_context: bool) {
        let mut parsed = parse(patch);
        if full_context {
            parsed = parsed.into_iter().map(|f| f.fold(CONTEXT)).collect();
        }
        self.show_parsed(changed, parsed, full_context);
    }

    /// [`Self::show`] for diffs already read (a scene builds them from texts, with no git and no patch).
    pub fn show_parsed(&mut self, changed: &[Changed], mut parsed: Vec<FileDiff>, full_context: bool) {
        // The diff lists its files in the order the file tree does (folders first, names in natural order), so going down the
        // tree and scrolling down the diff are the same walk.
        parsed.sort_by(|a, b| tree_order(a.path(), b.path()));
        let mut files: Vec<FileMeta> = changed
            .iter()
            .map(|c| {
                let at = Self::diff_index(&parsed, &c.path);
                let (added, removed, binary) = at.map_or((0, 0, false), |i| (parsed[i].additions() as u32, parsed[i].deletions() as u32, parsed[i].binary));
                FileMeta { path: c.path.clone(), old_path: c.old_path.clone(), change: c.change, added, removed, binary, diff: at, threads: 0, left_out: self.omitted.iter().find(|o| o.path == c.path).map(|o| o.reason.badge()) }
            })
            .collect();
        // A file the patch has but the list does not (a path git quoted differently): still listed.
        for (i, f) in parsed.iter().enumerate() {
            if !files.iter().any(|m| m.diff == Some(i)) {
                let path = f.path().to_owned();
                files.push(FileMeta { path, old_path: f.old_path.clone().filter(|_| f.status == FileStatus::Renamed), change: change_of(f.status), added: f.additions() as u32, removed: f.deletions() as u32, binary: f.binary, diff: Some(i), threads: 0, left_out: None });
            }
        }
        files.sort_by(|a, b| tree_order(&a.path, &b.path));
        self.expandable = full_context && parsed.iter().any(FileDiff::expandable);
        let mode = self.diff.mode();
        self.diff = DiffState::new(parsed);
        self.diff.set_mode(mode);
        self.files = files;
        self.tree = FileTree::new().key("item-files").build(self.files.iter().map(|f| (f.path.clone(), f.clone())));
        self.tree.expand_all();
        self.apply_threads_to_files();
    }

    /// Counts and places the threads on the current files: annotations on the diff, the marks on the files.
    fn apply_threads_to_files(&mut self) {
        let at_head = self.compared.as_ref().is_some_and(|c| c.is_at(&self.request_head));
        let (landed, orphans) = place(&self.threads, self.diff.files(), at_head);
        for f in &mut self.files {
            f.threads = self.threads.iter().filter(|t| t.path.as_deref() == Some(f.path.as_str())).count() as u32;
            if let Some(data) = self.tree.get_mut(&f.path).and_then(|n| n.data.as_mut()) {
                data.threads = f.threads;
            }
        }
        self.diff.set_annotations(landed.iter().map(|l| Annotation::new(l.file, LineRef::new(l.side, l.line), format!("t{}", l.thread))).collect());
        self.landed = landed;
        self.orphans = orphans;
        self.at_thread = None;
    }

    /// The change arrived (or could not be had). Returns whether the surface changed: an answer for what is already shown
    /// changes nothing, so a refresh that finds the same change leaves the scroll position alone.
    pub fn apply_outcome(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Diff { compared, files, patch, omitted, full_context } => {
                let key = hash_of(&patch) ^ hash_of(&format!("{compared:?}{files:?}{omitted:?}"));
                if self.phase == Phase::Ready && key == self.patch_hash {
                    return false;
                }
                self.patch_hash = key;
                self.compared = Some(compared);
                self.omitted = omitted;
                self.show(&files, &patch, full_context);
                self.phase = Phase::Ready;
                // The file shown stays; else the one this item had last time; else the first.
                let want = self.selected.clone().filter(|p| self.files.iter().any(|f| f.path == *p)).or_else(|| self.remembered.get(&self.id).cloned().filter(|p| self.files.iter().any(|f| f.path == *p)));
                self.selected = want.or_else(|| self.files.iter().find(|f| f.diff.is_some()).map(|f| f.path.clone()));
                if let Some(p) = self.selected.clone() {
                    self.tree.select(&p);
                }
            }
            Outcome::Empty { compared } => {
                self.reset_change();
                self.compared = Some(compared);
                self.phase = Phase::Empty;
            }
            Outcome::MissingWorktree(path) => {
                self.reset_change();
                self.phase = Phase::Missing(path);
            }
            Outcome::Failed(why) => {
                self.reset_change();
                self.phase = Phase::Failed(why);
            }
        }
        true
    }

    fn reset_change(&mut self) {
        self.compared = None;
        self.files.clear();
        self.omitted.clear();
        self.diff = DiffState::new(Vec::new());
        self.tree = TreeModel::new();
        self.landed.clear();
        self.orphans = self.threads.iter().enumerate().map(|(thread, t)| Orphan { thread, why: if t.path.is_none() || t.line.is_none() { Why::NoLine } else if t.outdated { Why::Outdated } else { Why::NotShown } }).collect();
        self.patch_hash = 0;
        self.expandable = false;
    }

    /// The request's threads arrived: `Ok(None)` when the branch has no request, `Err` when they could not be read.
    pub fn apply_threads(&mut self, result: Result<Option<Read>, String>) {
        match result {
            Ok(Some(read)) => {
                self.threads = read.threads;
                self.summaries = read.summaries;
                self.request_head = read.head;
                self.threads_phase = Threads::Done;
            }
            Ok(None) => {
                self.threads.clear();
                self.summaries.clear();
                self.request_head.clear();
                self.threads_phase = Threads::NoRequest;
            }
            Err(e) => {
                // The threads already shown stay; only their state says they could not be refreshed.
                self.threads_phase = Threads::Failed(e);
                return;
            }
        }
        self.apply_threads_to_files();
    }

    /// The unresolved review threads, however they are placed: the number the sidebar and the board show.
    pub fn unresolved(&self) -> usize {
        self.threads.len()
    }

    pub fn file_at(&self, path: &str) -> Option<&FileMeta> {
        self.files.iter().find(|f| f.path == path)
    }

    /// The path of the file whose diff is `index`.
    pub fn path_of_diff(&self, index: usize) -> Option<&str> {
        self.files.iter().find(|f| f.diff == Some(index)).map(|f| f.path.as_str())
    }

    /// The selected lines as a file, the lines (`12-14`), the side they are on and their text. Numbers are the file as it is
    /// now (the new side), which is what a worker edits: an unchanged line is its new number even when the diff reports it
    /// on the old side, and a range that starts or ends on a deleted line is measured from where the deletion was. A range of
    /// deleted lines only is on the old side, and says so.
    pub fn selection(&self) -> Option<Selected> {
        let sel: LineRange = self.diff.selection()?;
        let file = self.diff.files().get(sel.file)?;
        let (a, b) = (new_number(file, sel.start), new_number(file, sel.end));
        let (side, from, to) = match (a, b) {
            (None, None) => {
                let (x, y) = (sel.start.line.min(sel.end.line), sel.start.line.max(sel.end.line));
                (Side::Old, x, y)
            }
            _ => {
                // A deleted line stands where the line after it now is.
                let at = |l: LineRef, n: Option<u32>| n.or_else(|| after_deletion(file, l.line));
                let (x, y) = (at(sel.start, a)?, at(sel.end, b)?);
                (Side::New, x.min(y), x.max(y))
            }
        };
        // Only the lines that are quoted or previewed are read: a selection of thousands of lines is rebuilt on every frame.
        let text = (from..=to).take(QUOTED_LINES).filter_map(|n| side_text(file, side, n)).collect::<Vec<_>>().join("\n");
        Some(Selected { path: file.path().to_owned(), from, to, side, text })
    }

    /// Next (or previous) thread on a line, wrapping: the one to scroll to.
    pub fn step_thread(&mut self, forward: bool) -> Option<Landed> {
        let n = self.landed.len();
        if n == 0 {
            return None;
        }
        let next = match (self.at_thread, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        };
        self.at_thread = Some(next);
        self.landed.get(next).cloned()
    }

    /// The request's threads, as the forge gave them with the request's head commit and a reviewer's own summaries.
    pub fn set_threads(&mut self, head: &str, threads: Vec<Thread>, summaries: Vec<Thread>) {
        self.apply_threads(Ok(Some(Read { head: head.to_owned(), threads, summaries })));
    }

    /// Fills the surface with a change and threads that are already known (a test). The request's head is the worktree's.
    #[cfg(test)]
    pub fn load_synthetic(&mut self, id: &str, outcome: Outcome, threads: Vec<Thread>) {
        self.id = id.to_owned();
        let head = match &outcome {
            Outcome::Diff { compared, .. } | Outcome::Empty { compared } => compared.head_full.clone(),
            _ => String::new(),
        };
        self.set_threads(&head, threads, Vec::new());
        self.apply_outcome(outcome);
        self.finish_synthetic();
    }

    /// A scene's diffs, read from texts: shown as a diff of a worktree is, without a patch to read.
    #[allow(clippy::too_many_arguments)]
    pub fn load_synthetic_files(&mut self, id: &str, compared: Compared, changed: Vec<Changed>, diffs: Vec<FileDiff>, head: &str, threads: Vec<Thread>, summaries: Vec<Thread>) {
        self.id = id.to_owned();
        self.set_threads(head, threads, summaries);
        self.compared = Some(compared);
        self.show_parsed(&changed, diffs, true);
        self.phase = Phase::Ready;
        self.finish_synthetic();
    }

    fn finish_synthetic(&mut self) {
        self.generation += 1;
        if self.selected.is_none() {
            self.selected = self.files.iter().find(|f| f.diff.is_some()).map(|f| f.path.clone());
        }
        if let Some(p) = self.selected.clone() {
            self.tree.select(&p);
        }
    }
}

/// Lines the person picked in the diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    pub path: String,
    pub from: u32,
    pub to: u32,
    pub side: Side,
    /// The first [`QUOTED_LINES`] of them (the rest are counted by `from` and `to`).
    pub text: String,
}

/// What may be in the line an agent is typed, for a piece of text that is not the person's own (a file path, a line of code):
/// control characters and the ones that move or hide text are dropped (a line break, tab or escape is a space or nothing); `&`,
/// `<`, `>` and `"` are written as entities so the text cannot close the tag or the quote; and `$`, `` ` ``, `\` and `!` are
/// entities too, so that were the line ever typed into a shell, nothing in it would expand.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '$' => out.push_str("&#36;"),
            '`' => out.push_str("&#96;"),
            '\\' => out.push_str("&#92;"),
            '!' => out.push_str("&#33;"),
            '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => out.push(' '),
            // C0, DEL and C1 controls; zero-width and bidirectional marks (they reorder or hide what is read).
            c if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{061c}' | '\u{feff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// How many lines of the selection the message quotes, and how long each may be.
pub const QUOTED_LINES: usize = 3;
const QUOTED_WIDTH: usize = 100;

/// What the worker is sent: one line in a `<rundr …>` tag (so a paste cannot split it, as the lead's news), naming the
/// work item, the file, the lines and the side, quoting the selection's first lines, then the person's note.
pub fn worker_message(item: &str, sel: &Selected, note: &str) -> String {
    let quoted: Vec<String> = sel.text.lines().take(QUOTED_LINES).map(|l| format!("\"{}\"", esc(&l.trim_end().chars().take(QUOTED_WIDTH).collect::<String>()))).collect();
    let total = (sel.to - sel.from + 1) as usize;
    let more = if total > QUOTED_LINES { format!(" (and {} more lines)", total - QUOTED_LINES) } else { String::new() };
    let range = if sel.from == sel.to { sel.from.to_string() } else { format!("{}-{}", sel.from, sel.to) };
    let side = if sel.side == Side::Old { "old" } else { "new" };
    let quote = if quoted.is_empty() { String::new() } else { format!(" The lines: {}{more}.", quoted.join(" / ")) };
    format!("<rundr review=\"{}\" file=\"{}\" lines=\"{range}\" side=\"{side}\">The user selected these lines of {}.{quote} Their note: {}</rundr>", esc(item), esc(&sel.path), esc(&sel.path), esc(note.trim()))
}

impl Rundr {
    /// The item shown in the surface.
    pub fn reviewed_item(&self) -> Option<&WorkItem> {
        self.lead.item(&self.item_review.id)
    }

    /// `review.open`: opens the surface for a work item. It shows at once and fills as `git` and the forge answer.
    pub fn open_item_review(&mut self, id: &str) -> Result<serde_json::Value, String> {
        if self.lead.item(id).is_none() {
            return Err(format!("no work item {id}"));
        }
        let was = self.item_review.id.clone();
        if was != id {
            let r = &mut self.item_review;
            // What the person had written for the item they leave is kept for the session, and so is the file they were at.
            if !was.is_empty() {
                if let Some(p) = r.selected.clone() {
                    r.remembered.insert(was.clone(), p);
                }
                r.drafts.insert(was, Draft { note: std::mem::replace(&mut r.note, TextEdit::new("")), pending: r.pending.take(), error: r.send_error.take() });
            }
            r.cancel.store(true, Ordering::Relaxed);
            let (remembered, mut drafts, generation) = (std::mem::take(&mut r.remembered), std::mem::take(&mut r.drafts), r.generation + 1);
            // A fetch that is running for the item left still counts: it is not stopped, and another does not pile on it.
            let (threads_running, threads_again) = (r.threads_running, r.threads_again);
            let mut next = ItemReview { id: id.to_owned(), remembered, generation, threads_running, threads_again, ..ItemReview::default() };
            if let Some(d) = drafts.remove(id) {
                next.sending = d.pending.is_some();
                (next.note, next.pending, next.send_error) = (d.note, d.pending, d.error);
            }
            next.drafts = drafts;
            self.item_review = next;
            self.item_review.diff.set_mode(if self.ui.review_split { DiffMode::Split } else { DiffMode::Unified });
        }
        self.board_close_detail();
        self.open_overlay(Overlay::Item);
        self.load_item_review();
        Ok(json!({ "id": id }))
    }

    /// The board's detail strip gives way to the surface (a work item's detail is one place at a time).
    fn board_close_detail(&mut self) {
        self.overlays.retain(|o| !matches!(o, Overlay::Board));
    }

    /// Asks for the change and the threads of the item shown again: on opening and on Refresh. A load already running is stopped
    /// (its `git` is killed) and this one takes its place.
    pub fn load_item_review(&mut self) {
        let Some(item) = self.reviewed_item().cloned() else { return };
        let target = self.lead.review(&item.id).map(|r| r.target.clone()).filter(|t| !t.is_empty());
        let r = &mut self.item_review;
        r.cancel.store(true, Ordering::Relaxed);
        r.cancel = Cancel::default();
        r.generation += 1;
        r.loading_diff = true;
        let (generation, cancel) = (r.generation, r.cancel.clone());
        if r.phase != Phase::Ready {
            r.phase = Phase::Loading;
        }
        // A scene has no git and no forge: it holds the answer already.
        if crate::scenes::requested() {
            r.loading_diff = false;
            return;
        }
        let (id, diff_item) = (item.id.clone(), item.clone());
        self.host.spawn("rundr-review-diff", move |host| {
            let outcome = rundr_lead::diff::compute(&diff_item, target.as_deref(), &cancel);
            host.post(move |s, tx| s.item_diff_loaded(&id, generation, outcome, tx));
        });
        self.load_item_threads(&item);
    }

    /// Fetches the request's threads: one fetch at a time (`gh` and `glab` are not stopped), and one asked for while it runs
    /// follows it.
    fn load_item_threads(&mut self, item: &WorkItem) {
        let r = &mut self.item_review;
        if r.threads_running > 0 {
            r.threads_again = true;
            return;
        }
        r.threads_running += 1;
        if r.threads_phase != Threads::Done {
            r.threads_phase = Threads::Loading;
        }
        let (id, item) = (item.id.clone(), item.clone());
        self.host.spawn("rundr-review-threads", move |host| {
            let result = rundr_lead::forge::feedback(&item);
            host.post(move |s, _| s.item_threads_loaded(&id, result));
        });
    }

    /// The change arrived for `(id, generation)`.
    pub fn item_diff_loaded(&mut self, id: &str, generation: u64, outcome: Outcome, tx: &mut Tx) {
        if self.item_review.id != id || self.item_review.generation != generation {
            return;
        }
        self.item_review.loading_diff = false;
        let first = self.item_review.phase != Phase::Ready;
        if self.item_review.apply_outcome(outcome) && first {
            // Opening: scroll to the file the item had last time.
            if let Some(p) = self.item_review.selected.clone() {
                self.show_file(&p, tx);
            }
        }
        if let Some(p) = self.item_review.selected.clone() {
            self.item_review.remembered.insert(id.to_owned(), p);
        }
    }

    /// The threads arrived. They are the latest the forge said for `id`, unless another fetch was asked for since (it runs now).
    pub fn item_threads_loaded(&mut self, id: &str, result: Result<Feedback, String>) {
        let r = &mut self.item_review;
        r.threads_running = r.threads_running.saturating_sub(1);
        if std::mem::take(&mut r.threads_again) {
            if let Some(item) = self.reviewed_item().cloned() {
                self.load_item_threads(&item);
            }
            return;
        }
        if r.id != id {
            return;
        }
        // No request is a state of its own (typed by the forge call), never read from an error's words.
        r.apply_threads(result.map(|f| match f {
            Feedback::NoRequest { .. } => None,
            Feedback::Threads { head, threads, changes } => Some(Read { head, threads, summaries: changes }),
        }));
    }

    /// The item's request was read again by a poll (`changed`: its state, head, threads or target differ from before) or
    /// by a refresh: the surface, if it is open on the item, reads the change again only when something it shows changed: the
    /// request, or the worktree. A poll that finds the same request leaves a slow load alone.
    pub fn item_review_changed(&mut self, id: &str, changed: bool) {
        if self.item_review.id != id || !self.overlays.iter().any(|o| matches!(o, Overlay::Item)) {
            return;
        }
        if changed {
            self.load_item_review();
        } else {
            self.check_worktree();
        }
    }

    /// Looks at the worktree (off the UI thread) and reads the change again if it is not the one that is shown: new commits, an edit.
    fn check_worktree(&mut self) {
        let Some(item) = self.reviewed_item().cloned() else { return };
        let r = &mut self.item_review;
        // A load that is running reads the worktree as it is: nothing to compare with until it is done.
        if r.loading_diff || r.checking || !matches!(r.phase, Phase::Ready | Phase::Empty) || crate::scenes::requested() {
            return;
        }
        r.checking = true;
        let (id, cancel) = (item.id.clone(), r.cancel.clone());
        self.host.spawn("rundr-review-stamp", move |host| {
            let stamp = rundr_lead::diff::stamp(&item, &cancel);
            host.post(move |s, _| s.worktree_checked(&id, stamp));
        });
    }

    fn worktree_checked(&mut self, id: &str, stamp: Option<String>) {
        if self.item_review.id != id {
            return;
        }
        self.item_review.checking = false;
        let shown = self.item_review.compared.as_ref().map(|c| c.stamp.clone());
        if self.item_review.loading_diff || stamp.is_none() || stamp == shown {
            return;
        }
        self.load_item_review();
    }

    /// Shows `path`: the diff scrolls to its header and the tree follows.
    pub fn show_file(&mut self, path: &str, tx: &mut Tx) {
        let Some(f) = self.item_review.file_at(path).cloned() else { return };
        self.item_review.selected = Some(path.to_owned());
        self.item_review.remembered.insert(self.item_review.id.clone(), path.to_owned());
        if let Some(i) = f.diff {
            self.item_review.diff.scroll_to_file(i, tx);
        }
        self.item_review.tree.reveal(path, tx);
    }

    /// Scrolls to the next (or previous) thread on a line.
    pub fn step_thread(&mut self, forward: bool, tx: &mut Tx) {
        if let Some(l) = self.item_review.step_thread(forward) {
            self.item_review.diff.scroll_to_line(l.file, LineRef::new(l.side, l.line), tx);
        }
    }

    /// Unified or split, remembered.
    pub fn set_review_split(&mut self, split: bool) {
        self.item_review.diff.set_mode(if split { DiffMode::Split } else { DiffMode::Unified });
        self.ui.review_split = split;
        self.save_ui();
    }

    /// Sends the note, with the selected lines, to the item's worker: only to a terminal whose agent is in the foreground (a
    /// shell prompt would run it), off the UI thread through the core, once per press (a send in flight takes no second), and
    /// what went wrong is said and the note kept.
    pub fn send_to_worker(&mut self) {
        if self.item_review.sending {
            return;
        }
        let Some((item, text)) = self.prepare_send() else { return };
        let pending = Pending { raw: self.item_review.note.text.clone(), selection: self.item_review.diff.selection() };
        // A scene has no core and no worker to talk to.
        if crate::scenes::requested() {
            self.item_review.last_message = Some(text);
            self.item_review.pending = Some(pending);
            self.worker_sent(&item.id, Ok(()));
            return;
        }
        let Some(core) = self.core.clone() else {
            self.item_review.send_error = Some("Not connected to the core.".into());
            return;
        };
        self.item_review.sending = true;
        self.item_review.pending = Some(pending);
        let id = item.id.clone();
        // The core types it only if the worker's agent has the status it has now: were the agent to end while the core waits for a
        // person's draft in that terminal, nothing is typed into the shell it leaves.
        let status = self.live.get(&item.terminal).and_then(|r| r["status"].as_str().or_else(|| r["status"]["state"].as_str())).filter(|w| matches!(*w, "idle" | "working")).map(str::to_owned);
        self.host.spawn("rundr-review-send", move |host| {
            let mut params = json!({ "terminal": item.terminal, "text": text });
            if let Some(status) = status {
                params["if"] = json!(status);
            }
            let result = core.call_timeout("terminal.send", params, std::time::Duration::from_secs(90)).map(|_| ()).map_err(|e| match rundr_core::hc::error_kind(&e) {
                Some("blocked") => "the worker is waiting for you to answer a question in its terminal".to_owned(),
                Some("finished") => "the worker's terminal has ended".to_owned(),
                Some("status_mismatch") => "the worker's agent changed state while the note waited (it may have ended), so nothing was typed".to_owned(),
                _ => format!("{e:#}"),
            });
            host.post(move |s, _| s.worker_sent(&id, result));
        });
    }

    /// The worker to write to and the message, or nothing and the reason in the surface: no lines selected, no note, or a
    /// worker whose agent is not in the foreground (its terminal shows a shell: a line typed there would be run).
    pub fn prepare_send(&mut self) -> Option<(WorkItem, String)> {
        let item = self.reviewed_item().cloned()?;
        let Some(sel) = self.item_review.selection() else {
            self.item_review.send_error = Some("Select the lines first: press a line number, drag or Shift-click for a range.".into());
            return None;
        };
        let note = self.item_review.note.text.trim().to_owned();
        if note.is_empty() {
            self.item_review.send_error = Some("Write the note for the worker first.".into());
            return None;
        }
        if !self.agent_runs(&item.terminal) {
            self.item_review.send_error = Some(format!("The worker's agent is not running in {} (its terminal shows a shell), so nothing was typed. Start it again, or go to the worker.", item.terminal));
            return None;
        }
        self.item_review.send_error = None;
        let text = worker_message(&item.id, &sel, &note);
        Some((item, text))
    }

    /// What became of the send. On success the note and the selection go, unless the person has written or selected something
    /// else meanwhile (that stays); on a failure they stay, with the reason. For an item the surface has moved away from, a toast
    /// tells, and its draft is the one that is cleared or kept.
    pub(crate) fn worker_sent(&mut self, id: &str, result: Result<(), String>) {
        let r = &mut self.item_review;
        if r.id == id {
            r.sending = false;
            let pending = r.pending.take();
            match result {
                Ok(()) => r.sent_ok(pending),
                Err(e) => r.send_error = Some(format!("The worker did not get the note: {e}.")),
            }
            return;
        }
        let branch = self.lead.item(id).map_or_else(|| id.to_owned(), |i| i.branch.clone());
        match (result, r.drafts.get_mut(id)) {
            (Ok(()), Some(d)) => {
                if let Some(p) = d.pending.take() {
                    d.note = unsent_rest(&d.note, &p.raw);
                }
                d.error = None;
                self.toast(format!("Note sent to {id}'s worker"), branch, false, None);
            }
            (Err(e), draft) => {
                if let Some(d) = draft {
                    d.pending = None;
                    d.error = Some(format!("The worker did not get the note: {e}."));
                }
                self.toast(format!("The note for {id}'s worker was not sent"), format!("{branch}: {e}. It is still in the item's note field."), true, None);
            }
            (Ok(()), None) => self.toast(format!("Note sent to {id}'s worker"), branch, false, None),
        }
    }
}

/// What the field holds after a note that began as `sent` was delivered: nothing if the person wrote no more; what they added
/// after it; or all of it when what they have is not an extension of what was sent.
fn unsent_rest(field: &TextEdit, sent: &str) -> TextEdit {
    match field.text.strip_prefix(sent) {
        Some("") => TextEdit::new(""),
        Some(rest) => TextEdit::new(rest.trim_start()),
        None => field.clone(),
    }
}

impl ItemReview {
    /// The note was delivered: the field and the selection are cleared and the surface says so, except for what the person wrote or
    /// selected after pressing Send.
    fn sent_ok(&mut self, pending: Option<Pending>) {
        match pending {
            Some(p) => {
                self.note = unsent_rest(&self.note, &p.raw);
                if self.diff.selection() == p.selection {
                    self.diff.set_selection(None);
                }
            }
            None => {
                self.note = TextEdit::new("");
                self.diff.set_selection(None);
            }
        }
        self.send_error = None;
        self.sent = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_lead::diff::{Reason, Target};
    use rundr_lead::Note;

    const PATCH: &str = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,5 +1,6 @@\n fn a() {\n-    let x = 1;\n+    let x = 2;\n+    let y = 3;\n     x\n }\n\n";

    fn thread(path: Option<&str>, line: Option<u32>, outdated: bool) -> Thread {
        Thread { path: path.map(str::to_owned), line, side: ThreadSide::New, outdated, anchor: None, notes: vec![Note { author: "ann".into(), body: "why?".into() }] }
    }

    /// A thread as GitHub gives one: on a side, with the text of the line it was written on.
    fn written_on(path: &str, line: u32, side: ThreadSide, text: &str) -> Thread {
        Thread { side, anchor: Some(text.to_owned()), ..thread(Some(path), Some(line), false) }
    }

    fn compared() -> Compared {
        Compared { branch: "feat".into(), head: "abc1234".into(), head_full: "abc1234def".into(), target: "origin/main".into(), source: Target::Request, merge_base: "def5678".into(), uncommitted: false, edited: false, stamp: "s1".into() }
    }

    fn modified(path: &str) -> Changed {
        Changed { path: path.into(), old_path: None, change: Change::Modified }
    }

    #[test]
    fn a_thread_lands_on_its_file_and_line_and_the_ones_that_cannot_are_listed_not_dropped() {
        let files = parse(PATCH);
        let threads = [
            thread(Some("src/a.rs"), Some(3), false),  // an added line
            thread(Some("src/a.rs"), Some(1), false),  // a context line of the hunk
            thread(Some("src/a.rs"), Some(40), false), // a line the diff does not show
            thread(Some("src/b.rs"), Some(1), false),  // a file the diff does not hold
            thread(Some("src/a.rs"), Some(3), true),   // outdated: its line numbers are of an older commit
            thread(Some("src/a.rs"), None, false),     // no line
            thread(None, None, false),                 // not about a place
        ];
        let (landed, orphans) = place(&threads, &files, true);
        assert_eq!(landed.iter().map(|l| (l.thread, l.file, l.side, l.line)).collect::<Vec<_>>(), [(1, 0, Side::New, 1), (0, 0, Side::New, 3)], "in the order of the diff");
        let why: Vec<(usize, Why)> = orphans.iter().map(|o| (o.thread, o.why)).collect();
        assert_eq!(why, [(2, Why::NotShown), (3, Why::NotShown), (4, Why::Outdated), (5, Why::NoLine), (6, Why::NoLine)]);
        assert_eq!(landed.len() + orphans.len(), threads.len(), "every thread is somewhere");
    }

    /// The review's P2-3: a comment on a deleted line has an old-file number, and was drawn under whichever new line had it.
    #[test]
    fn a_comment_on_a_deleted_line_is_under_that_old_line_and_not_under_the_new_line_with_its_number() {
        let files = parse(PATCH);
        // Line 2 of the old file is `let x = 1;` (removed); line 2 of the new file is `let x = 2;`.
        let on_removed = written_on("src/a.rs", 2, ThreadSide::Old, "    let x = 1;");
        let on_added = written_on("src/a.rs", 2, ThreadSide::New, "    let x = 2;");
        let (landed, orphans) = place(&[on_removed, on_added], &files, false);
        assert!(orphans.is_empty(), "{orphans:?}");
        assert_eq!(landed.iter().map(|l| (l.thread, l.side, l.line)).collect::<Vec<_>>(), [(0, Side::Old, 2), (1, Side::New, 2)], "each on its own side");
        // In the diff view the annotation is drawn under the line of its side.
        let mut r = ItemReview::default();
        r.load_synthetic("w1", Outcome::Diff { compared: compared(), files: vec![modified("src/a.rs")], patch: PATCH.into(), omitted: Vec::new(), full_context: false }, vec![written_on("src/a.rs", 2, ThreadSide::Old, "    let x = 1;")]);
        assert_eq!(r.diff.annotations().iter().map(|a| (a.at.side, a.at.line)).collect::<Vec<_>>(), [(Side::Old, 2)]);
    }

    /// The review's P2-3: the worktree has moved on from the request's pushed head; a line number of the pushed version must
    /// not put a thread on whatever line has that number now.
    #[test]
    fn a_thread_is_not_drawn_on_a_line_the_worktree_has_moved_but_listed_as_possibly_moved() {
        // The thread was written on `x` (line 4 of the pushed version, `fn a() {` being line 1). Here a local edit added two lines
        // above it: line 4 is `let y = 3;` now, and `x` is line 6.
        let local = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,5 +1,8 @@\n fn a() {\n+    // new\n+    // lines\n-    let x = 1;\n+    let x = 2;\n+    let y = 3;\n     x\n }\n";
        let files = parse(local);
        let on_x = written_on("src/a.rs", 4, ThreadSide::New, "    x");
        let (landed, orphans) = place(std::slice::from_ref(&on_x), &files, false);
        assert!(landed.is_empty() && orphans == [Orphan { thread: 0, why: Why::MaybeMoved }], "listed, not drawn on `let x = 2;`: {landed:?} {orphans:?}");
        // The same thread, with the worktree exactly the pushed version (the diff is the request's): it is where it was written.
        let pushed = parse("diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,5 +1,6 @@\n fn a() {\n-    let x = 1;\n+    let x = 2;\n+    let y = 3;\n     x\n }\n");
        let on_x_pushed = written_on("src/a.rs", 4, ThreadSide::New, "    x");
        assert_eq!(place(&[on_x_pushed], &pushed, false).0.len(), 1, "the line holds what the thread was written on: drawn there, whatever else the worktree has changed");
        // A thread that carries no text (GitLab) is drawn only while the worktree is the request's head.
        let bare = thread(Some("src/a.rs"), Some(4), false);
        assert_eq!(place(std::slice::from_ref(&bare), &files, true).0.len(), 1, "at the request's head, the numbers are the worktree's");
        assert_eq!(place(&[bare], &files, false).1[0].why, Why::MaybeMoved, "with edits on top they may not be");
    }

    #[test]
    fn whether_the_worktree_is_the_requests_head_decides_for_threads_with_no_text() {
        let mut c = compared();
        c.head_full = "abc1234def0123456789".into();
        assert!(c.is_at("abc1234def0123456789") && c.is_at("abc1234"), "the commit, whole or short");
        assert!(!c.is_at("") && !c.is_at("ffff000"), "another commit, or not known");
        c.edited = true;
        assert!(!c.is_at("abc1234def0123456789"), "edits on top of the commit");
        // Through the surface: the same unanchored thread is under its line while the worktree is the head, and listed once edited.
        let mut r = ItemReview::default();
        let outcome = |c: Compared| Outcome::Diff { compared: c, files: vec![modified("src/a.rs")], patch: PATCH.into(), omitted: Vec::new(), full_context: false };
        r.load_synthetic("w1", outcome(compared()), vec![thread(Some("src/a.rs"), Some(3), false)]);
        assert_eq!((r.landed.len(), r.orphans.len()), (1, 0));
        r.apply_outcome(outcome(Compared { edited: true, uncommitted: true, stamp: "s2".into(), ..compared() }));
        assert_eq!((r.landed.len(), r.orphans.iter().map(|o| o.why).collect::<Vec<_>>()), (0, vec![Why::MaybeMoved]));
    }

    #[test]
    fn the_diff_lists_its_files_in_the_order_of_the_file_tree() {
        let mut r = ItemReview::default();
        let names = ["README.md", "src/b.rs", "docs/z.md", "src/a/deep.rs", "Cargo.toml", "src/a.rs"];
        let patch: String = names.iter().map(|n| format!("diff --git a/{n} b/{n}\n--- a/{n}\n+++ b/{n}\n@@ -1 +1 @@\n-x\n+y\n")).collect();
        let changed: Vec<Changed> = names.iter().map(|n| modified(n)).collect();
        r.id = "w1".into();
        r.apply_outcome(Outcome::Diff { compared: compared(), files: changed, patch, omitted: Vec::new(), full_context: false });
        let order: Vec<&str> = r.diff.files().iter().map(|f| f.path()).collect();
        assert_eq!(order, ["docs/z.md", "src/a/deep.rs", "src/a.rs", "src/b.rs", "Cargo.toml", "README.md"], "folders first at every level, then files by name");
        assert_eq!(r.selected.as_deref(), Some("docs/z.md"), "the first file of the tree is the one shown");
    }

    #[test]
    fn the_change_fills_the_file_list_the_diff_and_the_marks_and_a_refresh_with_the_same_change_changes_nothing() {
        let mut r = ItemReview::default();
        let changed = vec![modified("src/a.rs"), Changed { path: "big.dat".into(), old_path: None, change: Change::Added }];
        let omitted = vec![Omitted { path: "big.dat".into(), reason: Reason::TooBig }];
        let outcome = Outcome::Diff { compared: compared(), files: changed, patch: PATCH.into(), omitted, full_context: false };
        r.load_synthetic("w1", outcome.clone(), vec![written_on("src/a.rs", 3, ThreadSide::New, "    let y = 3;"), thread(Some("src/a.rs"), Some(99), false)]);
        assert_eq!(r.phase, Phase::Ready);
        let a = r.file_at("src/a.rs").unwrap();
        assert_eq!((a.added, a.removed, a.diff, a.threads), (2, 1, Some(0), 2), "counts from the patch, both threads mark the file");
        let big = r.file_at("big.dat").unwrap();
        assert_eq!((big.diff, big.left_out), (None, Some("too big")), "a file whose patch was cut is listed, with no diff, and says why");
        assert_eq!((r.landed.len(), r.orphans.len(), r.diff.annotations().len()), (1, 1, 1));
        assert_eq!(r.selected.as_deref(), Some("src/a.rs"), "the first file that has a diff is shown");
        assert!(!r.apply_outcome(outcome), "the same change again: nothing to redraw, the scroll stays");
    }

    #[test]
    fn a_refresh_keeps_the_selected_file_and_reopening_an_item_comes_back_to_its_file() {
        let mut r = ItemReview::default();
        let two = |patch2: &str| Outcome::Diff {
            compared: compared(),
            files: vec![modified("src/a.rs"), modified("src/b.rs")],
            patch: format!("{PATCH}{}", patch2.replace("FILE", "src/b.rs")),
            omitted: Vec::new(),
            full_context: false,
        };
        r.id = "w1".into();
        r.apply_outcome(two("diff --git a/FILE b/FILE\n--- a/FILE\n+++ b/FILE\n@@ -1 +1 @@\n-x\n+y\n"));
        r.selected = Some("src/b.rs".into());
        // The worktree changed meanwhile: the new patch is shown and the file stays.
        assert!(r.apply_outcome(two("diff --git a/FILE b/FILE\n--- a/FILE\n+++ b/FILE\n@@ -1 +1 @@\n-x\n+z\n")));
        assert_eq!(r.selected.as_deref(), Some("src/b.rs"));
        // The file is gone from the change: the first one is shown instead.
        let gone = Outcome::Diff { compared: compared(), files: vec![modified("src/a.rs")], patch: PATCH.into(), omitted: Vec::new(), full_context: false };
        r.apply_outcome(gone);
        assert_eq!(r.selected.as_deref(), Some("src/a.rs"));
    }

    #[test]
    fn nothing_changed_a_missing_worktree_and_a_failure_each_show_their_own_outcome_and_keep_the_threads_listed() {
        let mut r = ItemReview::default();
        r.set_threads("abc1234def", vec![thread(Some("src/a.rs"), Some(3), false)], Vec::new());
        r.apply_outcome(Outcome::Empty { compared: compared() });
        assert_eq!(r.phase, Phase::Empty);
        assert_eq!(r.orphans, [Orphan { thread: 0, why: Why::NotShown }], "with no diff the threads are all listed in the head");
        r.apply_outcome(Outcome::MissingWorktree("/w/gone".into()));
        assert_eq!(r.phase, Phase::Missing("/w/gone".into()));
        r.apply_outcome(Outcome::Failed("main is not a branch".into()));
        assert_eq!(r.phase, Phase::Failed("main is not a branch".into()));
        assert!(r.files.is_empty() && r.compared.is_none());
    }

    #[test]
    fn a_failed_refresh_of_the_threads_keeps_the_ones_shown_and_no_request_means_none() {
        let mut r = ItemReview::default();
        r.set_threads("h", vec![thread(None, None, false)], Vec::new());
        r.apply_threads(Err("no network".into()));
        assert_eq!((r.threads.len(), r.threads_phase.clone()), (1, Threads::Failed("no network".into())));
        r.apply_threads(Ok(None));
        assert_eq!((r.threads.len(), r.threads_phase), (0, Threads::NoRequest));
    }

    /// The review's P3-3: a change request's own text was counted with the threads, so the surface said 3 where the sidebar said 2.
    #[test]
    fn the_surfaces_count_is_the_number_the_sidebar_and_the_board_show() {
        let mut r = ItemReview::default();
        r.set_threads("h", vec![thread(Some("src/a.rs"), Some(3), false), thread(Some("src/a.rs"), Some(1), false)], vec![thread(None, None, false)]);
        assert_eq!((r.unresolved(), r.summaries.len()), (2, 1), "Review::unresolved counts review threads only");
    }

    #[test]
    fn next_and_previous_thread_walk_the_ones_on_lines_and_wrap() {
        let mut r = ItemReview::default();
        let outcome = Outcome::Diff { compared: compared(), files: vec![modified("src/a.rs")], patch: PATCH.into(), omitted: Vec::new(), full_context: false };
        r.load_synthetic("w1", outcome, vec![thread(Some("src/a.rs"), Some(3), false), thread(Some("src/a.rs"), Some(1), false)]);
        let lines: Vec<u32> = (0..3).map(|_| r.step_thread(true).unwrap().line).collect();
        assert_eq!(lines, [1, 3, 1], "forward, then round again");
        assert_eq!(r.step_thread(false).unwrap().line, 3);
        assert!(ItemReview::default().step_thread(true).is_none());
    }

    /// The review's S2: an unchanged line came back as the old side with its old number (`lines="24" side="old"`).
    #[test]
    fn the_lines_sent_are_numbered_as_the_file_is_now_whichever_side_the_diff_reports() {
        let mut r = ItemReview::default();
        let outcome = Outcome::Diff { compared: compared(), files: vec![modified("src/a.rs")], patch: PATCH.into(), omitted: Vec::new(), full_context: false };
        r.load_synthetic("w1", outcome, Vec::new());
        let select = |r: &mut ItemReview, a: LineRef, b: LineRef| {
            r.diff.set_selection(Some(LineRange { file: 0, start: a, end: b }));
            r.selection().unwrap()
        };
        // `x` is old line 3 and new line 4: the diff may say either.
        let ctx = select(&mut r, LineRef::new(Side::Old, 3), LineRef::new(Side::Old, 3));
        assert_eq!((ctx.from, ctx.to, ctx.side, ctx.text.as_str()), (4, 4, Side::New, "    x"), "the new number of an unchanged line");
        // From an unchanged line (old numbers) to an added one: one range in the new file.
        let mixed = select(&mut r, LineRef::new(Side::Old, 1), LineRef::new(Side::New, 3));
        assert_eq!((mixed.from, mixed.to, mixed.side, mixed.text.as_str()), (1, 3, Side::New, "fn a() {\n    let x = 2;\n    let y = 3;"));
        // A range that starts on a deleted line is measured from where the deletion was.
        let from_deleted = select(&mut r, LineRef::new(Side::Old, 2), LineRef::new(Side::New, 3));
        assert_eq!((from_deleted.from, from_deleted.to, from_deleted.side), (2, 3, Side::New));
        // Only deleted lines: they are in the old file, and say so.
        let deleted = select(&mut r, LineRef::new(Side::Old, 2), LineRef::new(Side::Old, 2));
        assert_eq!((deleted.from, deleted.to, deleted.side, deleted.text.as_str()), (2, 2, Side::Old, "    let x = 1;"));
    }

    #[test]
    fn the_message_to_the_worker_names_the_file_the_lines_the_first_lines_of_the_selection_and_the_note_on_one_line() {
        let sel = Selected { path: "src/a.rs".into(), from: 12, to: 16, side: Side::New, text: "fn a() {\n    let x = \"<1>\";\n    x".into() };
        let m = worker_message("w3", &sel, "  Please rename x.\nAnd test it. ");
        assert!(m.starts_with("<rundr review=\"w3\" file=\"src/a.rs\" lines=\"12-16\" side=\"new\">") && m.ends_with("</rundr>"), "{m}");
        assert!(m.contains("\"fn a() {\" / \"    let x = &quot;&lt;1&gt;&quot;;\" / \"    x\" (and 2 more lines)"), "{m}");
        assert!(m.contains("Their note: Please rename x. And test it.</rundr>"), "{m}");
        assert!(!m.contains('\n'), "one line, so a paste cannot split it");
        let one = worker_message("w3", &Selected { from: 5, to: 5, side: Side::Old, text: String::new(), ..sel }, "n");
        assert!(one.contains("lines=\"5\" side=\"old\"") && !one.contains("The lines:"), "{one}");
    }

    /// The review's S1: a line of the worker's own file, or a file name, went into the message inside double quotes; typed into a
    /// shell (the agent having ended while the core waited), `$( )` in it would have run.
    #[test]
    fn nothing_in_the_message_expands_in_a_shell_and_no_control_byte_reaches_the_agent() {
        let sel = Selected { path: "src/$(touch pwned).rs".into(), from: 1, to: 1, side: Side::New, text: "echo \"$(rm -rf ~)\" `id` \\n !! \u{1b}[31m\u{3}x\u{7f}\u{85}\u{202e}y\tz".into() };
        let m = worker_message("w1", &sel, "keep `this` & $HOME!");
        assert!(!m.contains(['$', '`', '\\', '!']), "no character a shell expands inside quotes survives: {m}");
        assert!(m.contains("&#36;&#40;") || m.contains("&#36;("), "it is written as an entity the agent can read: {m}");
        assert!(!m.chars().any(|c| c.is_control() || c == '\u{202e}'), "no control or bidi byte: {m:?}");
        assert!(m.contains("[31mx") && m.contains("y z"), "what is left is still the text: {m}");
        assert!(m.contains("Their note: keep &#96;this&#96; &amp; &#36;HOME&#33;</rundr>"), "{m}");
    }

    #[test]
    fn a_comment_asks_to_be_read_again_only_when_something_it_shows_changed() {
        let r = |state, head: &str, unresolved| Review { state, number: Some(7), unresolved, head: head.into(), target: "main".into(), ..Review::none() };
        let base = load_key(&r(ReviewState::Comments, "aaa", 2));
        assert_eq!(base, load_key(&Review { title: "renamed".into(), ..r(ReviewState::Comments, "aaa", 2) }), "a title is not shown here");
        assert_ne!(base, load_key(&r(ReviewState::Comments, "bbb", 2)), "a push");
        assert_ne!(base, load_key(&r(ReviewState::Comments, "aaa", 1)), "a thread resolved");
        assert_ne!(base, load_key(&r(ReviewState::Ready, "aaa", 2)), "the state");
    }
}
