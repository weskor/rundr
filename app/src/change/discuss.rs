//! The request's existing discussion in the Change view, read-only: its review threads under the lines they are on in Review (unified and split) and
//! in the Read layout, a mark in the icon column, `]d` and `[d` between them, the header's "N unresolved", and a section of the Overview that lists
//! every one. This file is what it does (the state, where a thread goes, the folds, the jumps, the words); what it looks like is [`super::discussview`];
//! what reads it is `requests::discussion`, and where a thread belongs against the diff is `rundr_explain::discussion::place`.
//!
//! The threads are the forge's and are not trusted: a note's body is drawn as Markdown after `overview::sanitize` has read it (an image is its alt
//! text and address as text, so nothing is fetched; a link that is not `https://` is not a link), and a link that is left opens only through
//! `Rundr::change_open_link`, with its whole address in its tooltip first. Nothing here writes anywhere: no reply, no resolving, no note in
//! `notes.json`, nothing in the export. Coverage is untouched: a thread row is not a line, so reading past it counts for nothing.
//!
//! Threads live on the view of the range (All changes): a commit's view and the uncommitted changes have none of their own.

use super::keys::Act;
use super::rows::{self, Row, ThreadAt};
use super::ChangeView;
use crate::requests::discussion::{Range, Talk};
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::discussion::{Placed, Placement, Why};
use rundr_explain::forge::{Resolution, Side, Thread};
use rundr_explain::model::Forge;
use std::collections::HashSet;

/// Where a placed thread goes in the view's diff, in the kit's numbers: file, hunk, and the line of the hunk it is under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub f: u32,
    pub h: u32,
    pub line: u32,
}

/// One thread as the view has it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub thread: Thread,
    /// Where it stands against this view's range; none until the threads have been placed against it.
    pub placement: Option<Placement>,
    /// Its row's place, when it is on a line of this diff.
    pub at: Option<At>,
}

impl Entry {
    /// The login of whoever started it.
    pub fn author(&self) -> &str {
        self.thread.notes.first().map_or("", |n| n.author.as_str())
    }

    /// The replies: every note after the first.
    pub fn replies(&self) -> usize {
        self.thread.notes.len().saturating_sub(1)
    }

    pub fn is_resolved(&self) -> bool {
        self.thread.resolution == Resolution::Resolved
    }

    pub fn is_unresolved(&self) -> bool {
        self.thread.resolution == Resolution::Unresolved
    }

    /// Why it is not on a row, where it is a thread about a line that is not in this diff any more.
    pub fn outdated(&self) -> Option<Why> {
        match self.placement {
            Some(Placement::Outdated(why)) => Some(why),
            _ => None,
        }
    }

    /// `path:line` as the thread was made (its own numbers, not this diff's): what the Overview names an outdated thread by.
    pub fn place_words(&self) -> Option<String> {
        let p = self.thread.position.as_ref()?;
        Some(match (p.line, p.start) {
            (Some(line), Some(start)) if start < line => format!("{}:{start}-{line}", p.path),
            (Some(line), _) => format!("{}:{line}", p.path),
            (None, _) => p.path.clone(),
        })
    }
}

/// What a view keeps of the request's discussion.
#[derive(Debug, Default)]
pub struct Threads {
    /// Every thread the request has, in the forge's order.
    pub list: Vec<Entry>,
    /// The setting (`change_discussion`): whether the threads are among the rows. The Overview lists them whatever it says.
    pub shown: bool,
    /// The request's host: a link in a note opens by the rule `overview::open_rule` makes of it.
    pub host: String,
    pub forge: Option<Forge>,
    /// The forge has more threads than were read.
    pub truncated: bool,
    /// The version of the cache the list is of (`Talk::stamp`) and the range it was placed for: what the next sync compares.
    stamp: u64,
    range: Option<Range>,
    /// Resolved threads shown whole (they start folded to one line), by id.
    pub unfolded: HashSet<String>,
    /// Threads whose replies are shown (they start as "3 replies"), by id.
    pub replies: HashSet<String>,
    /// Threads whose first note is shown whole (a long one is cut to three lines, with "Show all"), by id.
    pub whole: HashSet<String>,
}

impl Threads {
    /// What goes among the rows: a thread that sits on a line of this diff, under that line.
    pub fn inserts(&self) -> Vec<ThreadAt> {
        if !self.shown {
            return Vec::new();
        }
        self.list.iter().enumerate().filter_map(|(t, e)| e.at.map(|at| ThreadAt { f: at.f, h: at.h, after: at.line, t: t as u32 })).collect()
    }

    /// The thread's words, for search: every note of it, one under the other.
    pub fn text_of(&self, t: usize) -> String {
        self.list.get(t).map(|e| e.thread.notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }

    /// How many threads are waiting for an answer (every one the request has, on a line of this diff or not).
    pub fn unresolved(&self) -> usize {
        self.list.iter().filter(|e| e.is_unresolved()).count()
    }

    /// Whether thread `t` is drawn as the one muted line: resolved, and not unfolded by hand.
    pub fn folded(&self, t: usize) -> bool {
        self.list.get(t).is_some_and(|e| e.is_resolved() && !self.unfolded.contains(&e.thread.id))
    }

    pub fn replies_open(&self, t: usize) -> bool {
        self.list.get(t).is_some_and(|e| self.replies.contains(&e.thread.id))
    }

    /// Whether thread `t`'s first note is shown whole.
    pub fn whole_open(&self, t: usize) -> bool {
        self.list.get(t).is_some_and(|e| self.whole.contains(&e.thread.id))
    }

    /// Shows the whole of thread `t`'s first note, or cuts it to three lines again.
    pub fn toggle_whole(&mut self, t: usize) {
        if let Some(e) = self.list.get(t) {
            let id = e.thread.id.clone();
            if !self.whole.remove(&id) {
                self.whole.insert(id);
            }
        }
    }

    /// Unfolds a folded resolved thread, or folds an unfolded one.
    pub fn toggle_fold(&mut self, t: usize) {
        if let Some(e) = self.list.get(t).filter(|e| e.is_resolved()) {
            let id = e.thread.id.clone();
            if !self.unfolded.remove(&id) {
                self.unfolded.insert(id);
            }
        }
    }

    /// Shows the replies of thread `t`, or hides them again.
    pub fn toggle_replies(&mut self, t: usize) {
        if let Some(e) = self.list.get(t).filter(|e| e.replies() > 0) {
            let id = e.thread.id.clone();
            if !self.replies.remove(&id) {
                self.replies.insert(id);
            }
        }
    }

    /// What `Enter` does on a thread: a folded one unfolds, any other shows or hides its replies.
    pub fn activate(&mut self, t: usize) {
        if self.folded(t) {
            self.toggle_fold(t);
        } else {
            self.toggle_replies(t);
        }
    }

    /// The threads in the order the Overview lists them: the ones that wait for an answer first, then the plain comments, then the resolved ones;
    /// each group in the forge's order. Indices into the list.
    pub fn listed(&self) -> Vec<usize> {
        let rank = |e: &Entry| match e.thread.resolution {
            Resolution::Unresolved => 0,
            Resolution::NotResolvable => 1,
            Resolution::Resolved => 2,
        };
        let mut order: Vec<usize> = (0..self.list.len()).collect();
        order.sort_by_key(|&t| rank(&self.list[t]));
        order
    }

    /// The thread that is on row `at` of the view, if it is one.
    pub fn at_row(&self, row: Option<Row>) -> Option<usize> {
        match row? {
            Row::Thread { t, .. } => Some(t as usize),
            _ => None,
        }
    }
}

// ---- the words -------------------------------------------------------------------------------------------------------------------------

/// `1 reply`, `3 replies`.
pub fn replies_words(n: usize) -> String {
    if n == 1 { "1 reply".to_owned() } else { format!("{n} replies") }
}

/// The one line a resolved thread folds to: `Resolved · bo · 2 replies`.
pub fn fold_words(author: &str, replies: usize) -> String {
    let who = if author.is_empty() { "someone" } else { author };
    if replies == 0 { format!("Resolved \u{b7} {who}") } else { format!("Resolved \u{b7} {who} \u{b7} {}", replies_words(replies)) }
}

/// The header's figure: `4 unresolved`.
pub fn unresolved_words(n: usize) -> String {
    format!("{n} unresolved")
}

/// A note's words with no markup, on one line: what a list row quotes of it (`**bold**` is bold, a fence is its code, a picture its alt text).
pub fn plain_text(source: &str) -> String {
    use pulldown_cmark::{Event, Parser, TagEnd};
    let mut out = String::new();
    for event in Parser::new(source) {
        match event {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::CodeBlock | TagEnd::Heading(_)) => out.push(' '),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What the Overview says of a thread that is not on a row, and why.
pub fn outdated_words(why: Why) -> &'static str {
    match why {
        Why::FileNotInDiff => "Outdated: its file is not in this change",
        Why::LineNotInDiff => "Outdated: its line is not in this change",
        Why::Changed => "Outdated: the line was changed after it was written",
        Why::NotComparable => "Outdated: the commit it was written on could not be compared with this change",
    }
}

// ---- the view's side -------------------------------------------------------------------------------------------------------------------

impl ChangeView {
    /// Where `p` (a place in the range's diff, as `rundr_explain::discussion::place` gives it) is in the kit's numbers.
    fn thread_at(&self, p: &Placed) -> Option<At> {
        let f = self.file_map.iter().position(|m| *m == Some(p.file))?;
        let file = self.diff.files().get(f)?;
        for (h, hunk) in file.hunks.iter().enumerate() {
            for (i, line) in hunk.lines.iter().enumerate() {
                let hit = match p.side {
                    Side::New => line.new == Some(p.line),
                    Side::Old => line.old == Some(p.line),
                };
                if hit {
                    return Some(At { f: f as u32, h: h as u32, line: i as u32 });
                }
            }
        }
        None
    }

    /// The range this view's diff is.
    fn diff_range(&self) -> Option<Range> {
        self.index.as_ref().map(|i| (i.base.clone(), i.head.clone()))
    }

    /// Takes the cache's threads, placed as it has them, where this view does not have this version of them: a new answer, another range, the
    /// setting changed, the request's host known. The rows are laid out again, the cursor where it was. Whether anything changed.
    pub fn discuss_sync(&mut self, talk: &Talk, host: &str, shown: bool) -> bool {
        let range = self.diff_range();
        if self.discuss.stamp == talk.stamp && self.discuss.range == range && self.discuss.shown == shown && self.discuss.host == host {
            return false;
        }
        let Some(d) = talk.discussions.as_ref() else {
            // Nothing is read, or the request has none: the view has none either.
            let had = !self.discuss.list.is_empty();
            self.discuss = Threads { shown, stamp: talk.stamp, range, host: host.to_owned(), ..Threads::default() };
            if had {
                self.rebuild_rows();
            }
            return had;
        };
        let placed = range.is_some() && talk.placed_for == range && talk.placements.len() == d.threads.len();
        let list: Vec<Entry> = d
            .threads
            .iter()
            .enumerate()
            .map(|(n, thread)| {
                let placement = placed.then(|| talk.placements[n].clone());
                let at = match &placement {
                    Some(Placement::Inline(p)) => self.thread_at(p),
                    _ => None,
                };
                Entry { thread: thread.clone(), placement, at }
            })
            .collect();
        let ids: HashSet<&str> = list.iter().map(|e| e.thread.id.as_str()).collect();
        let unfolded = self.discuss.unfolded.iter().filter(|id| ids.contains(id.as_str())).cloned().collect();
        let replies = self.discuss.replies.iter().filter(|id| ids.contains(id.as_str())).cloned().collect();
        let whole = self.discuss.whole.iter().filter(|id| ids.contains(id.as_str())).cloned().collect();
        self.discuss = Threads { list, shown, host: host.to_owned(), forge: Some(d.forge), truncated: d.truncated, stamp: talk.stamp, range, unfolded, replies, whole };
        if self.index.is_some() {
            self.rebuild_rows();
        }
        true
    }

    /// Forgets the placements: the range this view shows changed, so where threads sit is not known until they are placed again.
    pub(super) fn discuss_forget_places(&mut self) {
        for e in &mut self.discuss.list {
            e.placement = None;
            e.at = None;
        }
        self.discuss.range = None;
    }

    /// The setting says whether the threads are among the rows. True when the rows changed.
    pub fn discuss_show(&mut self, on: bool) -> bool {
        if self.discuss.shown == on {
            return false;
        }
        self.discuss.shown = on;
        if !self.discuss.list.is_empty() {
            self.rebuild_rows();
            return true;
        }
        false
    }

    /// `Enter` or a press on a thread's row: a folded thread unfolds, another shows or hides its replies. The rows are laid out again with the cursor
    /// kept on the thread.
    pub fn discuss_activate(&mut self, t: usize) {
        self.discuss.activate(t);
        self.rebuild_rows();
    }

    /// A press on "N replies" or its "Hide replies".
    pub fn discuss_replies(&mut self, t: usize) {
        self.discuss.toggle_replies(t);
        self.rebuild_rows();
    }

    /// A press on "Show all" under a long first note, or its "Show less".
    pub fn discuss_whole(&mut self, t: usize) {
        self.discuss.toggle_whole(t);
        self.rebuild_rows();
    }

    /// A press on a resolved thread's fold button.
    pub fn discuss_fold(&mut self, t: usize) {
        self.discuss.toggle_fold(t);
        self.rebuild_rows();
    }

    /// The thread the cursor's row is, if it is one.
    pub fn discuss_on_thread(&self) -> Option<usize> {
        self.discuss.at_row(self.row(self.cursor))
    }

    /// `] d` and `[ d`: the cursor goes to the next or the previous thread among the rows. Says why when there is none that way.
    pub fn jump_thread(&mut self, forward: bool, tx: &mut Tx) -> Result<(), String> {
        if !self.discuss.shown {
            return Err("The discussion is hidden: space d shows it.".to_owned());
        }
        if !self.rows.iter().any(|r| matches!(r, Row::Thread { .. })) {
            return Err("No discussion on the lines of this change.".to_owned());
        }
        let to = if forward { rows::next_thread(&self.rows, self.cursor) } else { rows::prev_thread(&self.rows, self.cursor) };
        if to == self.cursor {
            return Err(if forward { "No more discussion below." } else { "No more discussion above." }.to_owned());
        }
        self.rail.focus = false;
        self.move_to(to, tx);
        Ok(())
    }

    /// The first thread that waits for an answer and is on a line of this diff: the header's "N unresolved" goes there.
    pub fn first_unresolved(&self) -> Option<usize> {
        self.discuss.list.iter().position(|e| e.is_unresolved() && e.at.is_some())
    }

    /// Puts the cursor on thread `t`'s row, unfolding its file, and says whether it is there.
    pub fn goto_thread(&mut self, t: usize, tx: &mut Tx) -> bool {
        let Some(at) = self.discuss.list.get(t).and_then(|e| e.at) else { return false };
        if !self.discuss.shown {
            return false;
        }
        if !self.goto(at.f as usize, at.h as usize, Some(at.line), tx) {
            return false;
        }
        match self.rows.iter().position(|r| matches!(r, Row::Thread { t: n, .. } if *n as usize == t)) {
            Some(row) => {
                self.move_to(row, tx);
                true
            }
            None => false,
        }
    }

    /// The thread that has a line of the diff under it, for a mark in column A: whether it is resolved.
    pub fn thread_mark(&self, f: usize, h: usize, line: u32) -> Option<bool> {
        if !self.discuss.shown {
            return None;
        }
        let mut found = None;
        for e in &self.discuss.list {
            if e.at.is_some_and(|at| (at.f as usize, at.h as usize, at.line) == (f, h, line)) {
                // One that waits for an answer wins over a resolved one on the same line.
                if !e.is_resolved() {
                    return Some(false);
                }
                found = Some(true);
            }
        }
        found
    }
}

// ---- the window's side -------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// `change.discussion` with `unresolved`: Review goes to the first thread that waits for an answer, on a line of the diff (the Overview's list
    /// when none is); the Overview goes to its Discussion section.
    pub fn change_discussion_jump(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let in_review = self.changes.get(&id).is_some_and(|v| v.mode == super::Mode::Review);
        // Review goes to the thread only where the discussion is among the rows: hidden, the list on the Overview is the way to it.
        let first = self.changes.get(&id).and_then(|v| v.all_ref().first_unresolved().filter(|_| v.all_ref().discuss.shown).map(|t| (t, v.on_range())));
        match first {
            Some((t, true)) if in_review => {
                if let Some(v) = self.changes.get_mut(&id) {
                    v.goto_thread(t, tx);
                }
                self.change_remember(tx);
            }
            _ => {
                self.change_mode(super::Mode::Overview, tx);
                self.overview_goto(&id, super::overview::Section::Discussion, tx);
            }
        }
    }

    /// `Enter` on a thread of the Overview that is on a line of the diff: Review, the cursor on it. One that is not says why.
    pub fn change_goto_thread(&mut self, id: &str, t: usize, tx: &mut Tx) {
        let placed = self.changes.get(id).and_then(|v| v.all_ref().discuss.list.get(t)).is_some_and(|e| e.at.is_some());
        if !placed {
            let words = self.changes.get(id).and_then(|v| v.all_ref().discuss.list.get(t)).and_then(|e| e.outdated().map(outdated_words)).unwrap_or("This thread is not on a line of this change.");
            return self.toast("Discussion", words, false, None);
        }
        self.change_mode(super::Mode::Review, tx);
        // The range's own view: a commit's has none.
        if !self.changes.get(id).is_some_and(ChangeView::on_range)
            && let Err(message) = self.change_pick_source(id, super::commits::Pick::All, tx)
        {
            return self.toast("Discussion", message, false, None);
        }
        if let Some(v) = self.changes.get_mut(id) {
            if !v.discuss.shown {
                self.toast("Discussion", "The discussion is hidden: space d shows it.", false, None);
                return;
            }
            v.goto_thread(t, tx);
        }
        self.change_remember(tx);
    }

    /// `] d` and `[ d` in Review.
    pub(super) fn change_thread_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> Option<String> {
        let v = self.changes.get_mut(id)?;
        v.jump_thread(act == Act::NextThread, tx).err()
    }

    /// A press on "N replies" or "Hide replies" of thread `t` of the front view.
    pub fn change_thread_replies(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_replies(t);
        }
    }

    /// A press on "Show all" or "Show less" under the first note of thread `t` of the front view.
    pub fn change_thread_whole(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_whole(t);
        }
    }

    /// A press on the fold button of resolved thread `t` of the front view.
    pub fn change_thread_fold(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_fold(t);
        }
    }
}
