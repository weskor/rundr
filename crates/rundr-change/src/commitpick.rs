//! The rows of the source picker, as data: "All changes", the uncommitted changes, the two "Since" snapshots and the range's commits, newest first, each with what the list says of it (its figure, its age, whether every
//! line of it that counts has been seen). The popover that lists them, its filter and its keys are the window's (`app/src/change/commitpick.rs`).

use crate::commits::{Tick, short};
use crate::{Change, Views};


/// What the first row of the list, and the header's control without a commit, call the whole range.
pub const ALL: &str = "All changes";

/// What the footer of the popover says about removed lines: credit between a commit and the range goes by added lines.
pub const FOOTER: &str = "Removed lines count in All changes only";

/// The id of the "All changes" row; a commit's row is its full id.
pub const ALL_ID: &str = "all";

/// The id of the uncommitted changes' row.
pub const WORKTREE_ID: &str = "worktree";

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `all`, or the commit's full id.
    pub id: String,
    pub short: String,
    pub subject: String,
    pub age: String,
    pub adds: u32,
    pub dels: u32,
    pub merge: bool,
    /// Every line of the commit that counts has been seen.
    pub done: bool,
    /// Every added line that counts is seen in All changes, and the commit removed lines (they count in its own view only).
    pub half: bool,
    /// What the view shows now.
    pub current: bool,
    /// The row's second line of words for "All changes": the commits and the figure.
    pub detail: String,
    /// The row cannot be chosen: the working tree is clean.
    pub disabled: bool,
}

/// The rows, "All changes" first and then the commits, newest first. `now_ms` is the wall clock the ages are counted from.
pub fn entries<V: Views>(v: &Change<V>, now_ms: u64, clock: &dyn Fn(u64) -> String) -> Vec<Entry> {
    let all = v.all_ref();
    let current = v.commit().map(|c| c.sha.as_str());
    let t = all.total();
    let figure = if t.lines_total > 0 { format!(" \u{b7} {} of {} lines seen", t.lines_seen, t.lines_total) } else { String::new() };
    let commits = all.subject.commits.total.max(all.subject.commits.list.len());
    let mut out = vec![Entry {
        id: ALL_ID.to_owned(),
        short: String::new(),
        subject: ALL.to_owned(),
        age: String::new(),
        adds: 0,
        dels: 0,
        merge: false,
        done: false,
        half: false,
        current: v.on_range(),
        detail: format!("{commits} {}{figure}", if commits == 1 { "commit" } else { "commits" }),
        disabled: false,
    }];
    // The uncommitted changes, after All changes and before the commits: pickable while the tree is dirty (or while they are shown), "Working tree clean" and
    // disabled while the last look found it clean. Before the first look there is no row.
    let tree = all.subject.worktree.probe;
    if v.is_worktree() || tree.is_some() {
        let dirty = tree.filter(|p| p.files > 0);
        let shown = v.is_worktree();
        let (adds, dels, files) = dirty.map_or((0, 0, 0), |p| (p.additions, p.deletions, p.files));
        out.push(Entry {
            id: WORKTREE_ID.to_owned(),
            short: String::new(),
            subject: if dirty.is_some() || shown { crate::uncommitted::TITLE.to_owned() } else { crate::uncommitted::CLEAN.to_owned() },
            age: String::new(),
            adds,
            dels,
            merge: false,
            done: false,
            half: false,
            current: shown,
            detail: crate::uncommitted::files_count(files),
            disabled: dirty.is_none() && !shown,
        });
    }
    // "Since the agent last stopped" and "Since my last look", after the uncommitted changes and before the commits: pickable once a snapshot is recorded (or
    // while shown), "Not recorded yet" and disabled before.
    for kind in rundr_explain::snapshot::Kind::ALL {
        let brief = all.subject.worktree.since.brief(kind);
        let shown = v.subject.source == crate::commits::Source::Since(kind);
        // "Since your note 14:02" is there once a note's status offered it: the person's own send is not a snapshot every space has.
        if kind == rundr_explain::snapshot::Kind::Send && brief.is_none() && !shown {
            continue;
        }
        out.push(Entry {
            id: crate::since::id_of(kind).to_owned(),
            short: String::new(),
            subject: match (kind, brief) {
                (rundr_explain::snapshot::Kind::Send, Some(b)) => format!("{} {}", crate::since::title(kind), clock(b.taken_at)),
                _ => crate::since::title(kind).to_owned(),
            },
            age: String::new(),
            adds: 0,
            dels: 0,
            merge: false,
            done: false,
            half: false,
            current: shown,
            detail: brief.map_or_else(|| crate::since::NOT_RECORDED.to_owned(), |b| crate::since::when_text(kind, &clock(b.taken_at))),
            disabled: brief.is_none() && !shown && all.subject.worktree.since.fixed.is_none(),
        });
    }
    let ticks = all.subject.index.as_ref().map(|range| all.subject.commits.ticks(range, &all.reading.cover.file(), &all.reading.cover.excluded())).unwrap_or_default();
    for c in &all.subject.commits.list {
        out.push(Entry {
            id: c.sha.clone(),
            short: short(&c.sha).to_owned(),
            subject: c.subject.clone(),
            age: format!("{} ago", rundr_core::model::duration(now_ms.saturating_sub((c.time.max(0) as u64) * 1000))),
            adds: c.additions,
            dels: c.deletions,
            merge: c.merge,
            done: ticks.get(&c.sha) == Some(&Tick::Done),
            half: ticks.get(&c.sha) == Some(&Tick::Half),
            current: current == Some(c.sha.as_str()),
            detail: String::new(),
            disabled: false,
        });
    }
    out
}
