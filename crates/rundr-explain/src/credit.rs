//! Reading that adds up between the whole range and its commits. An added line of the range was introduced by one commit of it
//! ([`rundr_git::blame`]): that is its origin, and the same line shows in that commit's own diff. A line read in either view counts as
//! read in the other, and only that: a line a later commit rewrote has the later commit as its origin, so what an earlier commit's
//! reader saw of it gives the range nothing. Removed and context lines are never credited, and text is never compared.
//!
//! Credits are computed from the own coverage of each view (what the person read there, never a credit), so they cannot feed each
//! other; they are not stored; and they are recomputed from [`Links`], which are built from the diffs and blame as they are now. A
//! commit that is not given to [`link`] (it left the range, after a rebase) gives nothing and gets nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rundr_git::blame::OriginTable;
use crate::model::{CoverageFile, Note, NoteScope};
use rundr_git::model::{DiffFile, DiffIndex, Hunk, HunkId, Marker, Sha};

/// Lines credited to a view, per hunk of that view: indices into `hunk.lines`, of added lines.
pub type Credits = BTreeMap<HunkId, BTreeSet<u32>>;

/// One added line of the range and the same line in the diff of the commit that introduced it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Link {
    range_hunk: HunkId,
    range_idx: u32,
    commit: Sha,
    commit_hunk: HunkId,
    commit_idx: u32,
}

/// The lines of the range paired with their lines in the diffs of the commits that introduced them.
#[derive(Clone, Debug, Default)]
pub struct Links {
    entries: Vec<Link>,
}

impl Links {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The commit that introduced added line `idx` of the range's hunk `hunk` (the one a credit for it comes from), when it is a linked line.
    pub fn commit_of(&self, hunk: &str, idx: u32) -> Option<&Sha> {
        self.entries.iter().find(|l| l.range_idx == idx && l.range_hunk == hunk).map(|l| &l.commit)
    }
}

/// Pairs each added line of `range` whose origin is one of `commits` with that commit's added line: the line of the commit's
/// diff in the file `origin.path`, numbered `origin.line` on the new side. A range line without an origin (before the range, or
/// not blamed), with an origin outside `commits`, or whose origin line is not an added line of that commit's diff (blame and the
/// diff disagree on what a commit added) has no link.
pub fn link(range: &DiffIndex, table: &OriginTable, commits: &[(Sha, &DiffIndex)]) -> Links {
    /// (path, new-side number) -> (hunk id, index in the hunk) for the added lines of a diff.
    type AddedLines<'a> = HashMap<(&'a str, u32), (&'a str, u32)>;
    let by_commit: HashMap<&str, AddedLines<'_>> = commits
        .iter()
        .map(|(sha, diff)| {
            let mut added = AddedLines::new();
            for file in &diff.files {
                for hunk in &file.hunks {
                    for (i, line) in hunk.lines.iter().enumerate() {
                        if let (Marker::Add, Some(n)) = (line.marker, line.new_no) {
                            added.insert((file.path.as_str(), n), (hunk.id.as_str(), i as u32));
                        }
                    }
                }
            }
            (sha.as_str(), added)
        })
        .collect();
    let mut entries = Vec::new();
    for file in &range.files {
        for hunk in &file.hunks {
            for (i, line) in hunk.lines.iter().enumerate() {
                let (Marker::Add, Some(n)) = (line.marker, line.new_no) else { continue };
                let Some(origin) = table.origin(&file.path, n) else { continue };
                let Some(&(commit_hunk, commit_idx)) =
                    by_commit.get(origin.commit.as_str()).and_then(|added| added.get(&(origin.path.as_str(), origin.line)))
                else {
                    continue;
                };
                entries.push(Link {
                    range_hunk: hunk.id.clone(),
                    range_idx: i as u32,
                    commit: origin.commit.clone(),
                    commit_hunk: commit_hunk.to_string(),
                    commit_idx,
                });
            }
        }
    }
    Links { entries }
}

/// What each view gets from what was read in the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credited {
    /// Lines of the range's hunks that were read in the commit that introduced them.
    pub range: Credits,
    /// For each commit, lines of its hunks that were read in the range.
    pub commits: BTreeMap<Sha, Credits>,
}

/// Whether line `idx` of the hunk was read in `cov`: its hunk is marked, or the line is in `seen`.
fn is_seen(cov: &CoverageFile, hunk: &str, idx: u32) -> bool {
    cov.hunks.get(hunk).is_some_and(|e| e.marked || e.seen.contains(&idx))
}

/// Both directions. `range_cov` and `commit_covs` are the own coverage of each view, without credits; a commit with no entry in
/// `commit_covs` has read nothing (it still gets credits from the range).
pub fn credits(links: &Links, range_cov: &CoverageFile, commit_covs: &BTreeMap<Sha, &CoverageFile>) -> Credited {
    let mut out = Credited::default();
    for link in &links.entries {
        if commit_covs.get(&link.commit).is_some_and(|cov| is_seen(cov, &link.commit_hunk, link.commit_idx)) {
            out.range.entry(link.range_hunk.clone()).or_default().insert(link.range_idx);
        }
        if is_seen(range_cov, &link.range_hunk, link.range_idx) {
            out.commits.entry(link.commit.clone()).or_default().entry(link.commit_hunk.clone()).or_default().insert(link.commit_idx);
        }
    }
    out
}

/// The coverage a view shows: `cov` and the credited lines as seen. Every hunk that gained a line gets `via.commit`. A marked
/// hunk has everything seen already and is left as it is, like `marked` and `files` always are.
pub fn with_credits(cov: &CoverageFile, credits: &Credits) -> CoverageFile {
    let mut out = cov.clone();
    for (hunk, lines) in credits {
        let current = cov.hunks.get(hunk);
        if current.is_some_and(|e| e.marked) {
            continue;
        }
        let mut seen: BTreeSet<u32> = current.map(|e| e.seen.iter().copied().collect()).unwrap_or_default();
        let before = seen.len();
        seen.extend(lines);
        if seen.len() == before {
            continue;
        }
        let entry = out.hunks.entry(hunk.clone()).or_default();
        entry.seen = seen.into_iter().collect();
        entry.via.commit = true;
    }
    out
}

/// A note written in the view of one commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitNote {
    pub commit: Sha,
    /// `note` is now anchored in the range's diff. When false it is as stored, on the commit's diff.
    pub mapped: bool,
    pub note: Note,
}

fn quote_of(hunk: &Hunk, idx: u32) -> Option<(Option<u32>, String)> {
    let line = hunk.lines.get(idx as usize)?;
    Some((line.new_no, format!("{}{}", line.marker.as_char(), line.text)))
}

/// The note `note` of `commit` on the range's diff, when it can sit there: a line note on an added line that has a link, or on a
/// selection whose first and last lines both have one and land in one hunk of the range, in order. Id, body and times stay.
fn remap(
    note: &Note,
    to_range: &HashMap<(&str, u32), (&str, u32)>,
    hunks: &HashMap<&str, (&DiffFile, &Hunk)>,
) -> Option<Note> {
    if note.scope != NoteScope::Line {
        return None;
    }
    let first = *to_range.get(&(note.hunk_id.as_str(), note.line_idx?))?;
    // Like the rest of the crate, an end that is not after the start is not a selection.
    let last = match note.line_end.filter(|end| Some(*end) > note.line_idx) {
        Some(end) => {
            let last = *to_range.get(&(note.hunk_id.as_str(), end))?;
            if last.0 != first.0 || last.1 <= first.1 {
                return None;
            }
            Some(last.1)
        }
        None => None,
    };
    let &(file, hunk) = hunks.get(first.0)?;
    let (new_no, quote) = quote_of(hunk, first.1)?;
    Some(Note {
        hunk_id: hunk.id.clone(),
        path: file.path.clone(),
        line_idx: Some(first.1),
        line_end: last,
        old_no: None,
        new_no,
        quote: Some(quote),
        ..note.clone()
    })
}

/// The notes of `commit`, in the order given, each either moved to the range's diff (`mapped`) or as stored. A note is moved when
/// it is on one added line, or on a selection whose two end lines are added lines, that the range carries (see [`link`]); a hunk
/// note, a note on a removed or context line, on a line a later commit rewrote and on a line of a hunk that is no longer in the
/// commit's diff stay as stored.
pub fn map_notes(links: &Links, commit: &Sha, notes: &[Note], range: &DiffIndex) -> Vec<CommitNote> {
    let to_range: HashMap<(&str, u32), (&str, u32)> = links
        .entries
        .iter()
        .filter(|l| l.commit == *commit)
        .map(|l| ((l.commit_hunk.as_str(), l.commit_idx), (l.range_hunk.as_str(), l.range_idx)))
        .collect();
    let hunks: HashMap<&str, (&DiffFile, &Hunk)> =
        range.files.iter().flat_map(|f| f.hunks.iter().map(move |h| (h.id.as_str(), (f, h)))).collect();
    notes
        .iter()
        .map(|note| match remap(note, &to_range, &hunks) {
            Some(moved) => CommitNote { commit: commit.clone(), mapped: true, note: moved },
            None => CommitNote { commit: commit.clone(), mapped: false, note: note.clone() },
        })
        .collect()
}
