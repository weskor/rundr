use crate::rows::Row;
use rundr_explain::discussion::{Placed, Placement};
use rundr_explain::forge::Side;
use crate::request::Fetch;
use rundr_explain::forge::Discussions;
use std::time::Instant;
use crate::{Change, Views};
use crate::rows::{ThreadAt};
use rundr_explain::discussion::{Why};
use rundr_explain::forge::{Resolution, Thread};
use rundr_explain::model::Forge;
use std::cell::OnceCell;
use std::collections::HashSet;

/// The range a diff is: what the threads were placed against.
pub type Range = (String, String);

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
    pub stamp: u64,
    pub range: Option<Range>,
    /// Resolved threads shown whole (they start folded to one line), by id.
    pub unfolded: HashSet<String>,
    /// Threads whose replies are shown (they start as "3 replies"), by id.
    pub replies: HashSet<String>,
    /// Threads whose first note is shown whole (a long one is cut to three lines, with "Show all"), by id.
    pub whole: HashSet<String>,
    /// [`Threads::listed`], worked out the first time it is asked and kept: a list is replaced whole (`discuss_sync` makes a new `Threads`), and the order reads nothing that changes in
    /// place (the placements do, the resolutions do not).
    order: OnceCell<Vec<usize>>,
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
    pub fn listed(&self) -> &[usize] {
        self.order.get_or_init(|| {
            let rank = |e: &Entry| match e.thread.resolution {
                Resolution::Unresolved => 0,
                Resolution::NotResolvable => 1,
                Resolution::Resolved => 2,
            };
            let mut order: Vec<usize> = (0..self.list.len()).collect();
            order.sort_by_key(|&t| rank(&self.list[t]));
            order
        })
    }

    /// The thread that is on row `at` of the view, if it is one.
    pub fn at_row(&self, row: Option<Row>) -> Option<usize> {
        match row? {
            Row::Thread { t, .. } => Some(t as usize),
            _ => None,
        }
    }
}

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

impl<V: Views> Change<V> {
    /// Where `p` (a place in the range's diff, as `rundr_explain::discussion::place` gives it) is in the kit's numbers.
    pub fn thread_at(&self, p: &Placed) -> Option<At> {
        let f = self.body.file_map.iter().position(|m| *m == Some(p.file))?;
        let file = self.body.diff.files().get(f)?;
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
    pub fn diff_range(&self) -> Option<Range> {
        self.subject.index.as_ref().map(|i| (i.base.clone(), i.head.clone()))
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
        self.discuss = Threads { list, shown, host: host.to_owned(), forge: Some(d.forge), truncated: d.truncated, stamp: talk.stamp, range, unfolded, replies, whole, order: OnceCell::new() };
        if self.subject.index.is_some() {
            self.rebuild_rows();
        }
        true
    }
    /// Forgets the placements: the range this view shows changed, so where threads sit is not known until they are placed again.
    pub fn discuss_forget_places(&mut self) {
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
        self.discuss.at_row(self.row(self.nav.cursor))
    }
    /// The first thread that waits for an answer and is on a line of this diff: the header's "N unresolved" goes there.
    pub fn first_unresolved(&self) -> Option<usize> {
        self.discuss.list.iter().position(|e| e.is_unresolved() && e.at.is_some())
    }
}

/// What the threads were read for: when the watcher's look of the request differs from it, they are read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TalkKey {
    pub number: u64,
    pub head: Option<String>,
    /// The fingerprint's count of comments, reviews and review threads and the last edit (`forge::watch::Fingerprint::remarks`): none where the
    /// forge's cheap read does not give it.
    pub remarks: Option<String>,
}

/// Where a space's threads stand.
#[derive(Debug, Default)]
pub struct Talk {
    /// What was read last (kept while it is read again, and after a failure).
    pub discussions: Option<Discussions>,
    /// Where each thread sits against the range it was placed for: the same length as the threads.
    pub placements: Vec<Placement>,
    /// The range (base and head) `placements` are for; none: they were not placed (no diff was there to place against).
    pub placed_for: Option<Range>,
    pub fetch: Fetch,
    /// Counts what the view should take again: bumped by every answer.
    pub stamp: u64,
    /// Review or the Overview has been shown: until then nothing is read.
    pub wanted: bool,
    pub forced: bool,
    pub running: bool,
    pub failures: u32,
    pub next: Option<Instant>,
    pub have: Option<TalkKey>,
    pub asked: Option<TalkKey>,
}

impl Talk {
    /// A space's threads as they stand: scenes and tests make them so (a scene never calls a forge). Review has been shown.
    pub fn new(discussions: Discussions, placements: Vec<Placement>, placed_for: Option<Range>) -> Talk {
        Talk { discussions: Some(discussions), placements, placed_for, fetch: Fetch::Ready, stamp: 1, wanted: true, ..Talk::default() }
    }

    /// The request changed under the space (another branch): what was read is of another request.
    pub fn forget(&mut self) {
        *self = Talk { wanted: self.wanted, running: self.running, stamp: self.stamp + 1, ..Talk::default() };
    }

    /// An explicit refresh: read now, whatever the setting, the back-off and a forge that was given up on say.
    pub fn force(&mut self) {
        self.forced = true;
        self.next = None;
        self.failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(e: &Entry) -> u8 {
        match e.thread.resolution {
            Resolution::Unresolved => 0,
            Resolution::NotResolvable => 1,
            Resolution::Resolved => 2,
        }
    }

    /// The Overview's order is kept with the list it is the order of: a sync that brings another list (a thread resolved since) lists by that one, never by the order that was kept for
    /// the list it replaced (row n would then be another thread than the one a press on it opens).
    #[test]
    fn the_overviews_thread_order_is_that_of_the_list_a_sync_brought_not_of_the_one_it_replaced() {
        let mut v = Change::<()>::new(1);
        let mut talk = Talk::new(crate::fixture_discuss::discussions(0), Vec::new(), None);
        assert!(v.discuss_sync(&talk, "gitlab.com", true));
        let from_scratch = |v: &Change<()>| {
            let mut order: Vec<usize> = (0..v.discuss.list.len()).collect();
            order.sort_by_key(|&t| rank(&v.discuss.list[t]));
            order
        };
        let first = v.discuss.listed().to_vec();
        assert_eq!(first, from_scratch(&v), "the waiting threads first, then the plain comments, then the resolved ones, each in the forge's order");
        assert_eq!(first.len(), 7);
        // The forge says thread 0, which waited, is resolved now.
        talk.discussions.as_mut().expect("read").threads[0].resolution = Resolution::Resolved;
        talk.stamp += 1;
        assert!(v.discuss_sync(&talk, "gitlab.com", true));
        let after = v.discuss.listed().to_vec();
        assert_ne!(after, first, "a thread that is resolved now is listed after the ones that wait");
        assert_eq!(after, from_scratch(&v));
    }
}
