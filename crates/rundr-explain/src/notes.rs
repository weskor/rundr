//! Review notes as markdown, pure. `:export` writes this text to `notes.md` and to the clipboard. Port of
//! `tools/explain-mr/src/shared/notesExport.ts`; the output is identical.
//!
//! Shape of the output:
//!
//! ````text
//! # Review notes: <label>: <title>
//!
//! - Range: `<base7>..<head7>`
//! - Notes: <count>
//!
//! ## Look closely                  only when the walkthrough has such steps: "N of M read.", then one line each:
//!                                   `- [x] **<step title>** (`<path>:<lines>`, one per excerpt, read): <reason>`, and under it one line per
//!                                   lettered note of the step: `  - **A** `<path>:<line>`: <title>: <body>`
//!
//! ## `<path>`                      one section per file, in diff order
//!
//! ### `<path>:<line>`              a line note: new-side number; a deleted line is
//! ### `<path>:<line>` (old)        written with its old number and "(old)"
//! ### `<path>:<start>-<end>`       a hunk note: the hunk's new-side range; a note on a selection of lines:
//!                                   the new-side numbers of the selection (its old-side ones, with "(old)", when it
//!                                   holds only removed lines), and the diff quotes every line of it
//!
//! ```diff
//! <the diff line, or the hunk header>
//! ```
//!
//! <body>
//!
//! ## By commit                     notes written while reading one commit that cannot sit on the range's diff (see
//!                                   `notes_to_markdown_with_commits`), as stored; the others are in their file's section
//!                                   with ` (commit <sha7>)` after the anchor
//!
//! ## Unanchored                    notes whose hunk is no longer in the diff
//! ````
//!
//! The same ordering and anchors are used by the notes list in Review.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::coverage::LookEntry;
use crate::credit::CommitNote;
use crate::model::{DiffFile, DiffIndex, DiffLine, Hunk, Note, NoteScope, NotesFile, ResolvedChange};

/// Where a note points. `old` marks a line or range numbered on the old side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub reference: String,
    pub old: bool,
}

/// A note together with the file and hunk it belongs to in the diff.
#[derive(Clone, Copy, Debug)]
pub struct PlacedNote<'a> {
    pub note: &'a Note,
    pub file: &'a DiffFile,
    pub file_idx: usize,
    pub hunk: &'a Hunk,
    pub hunk_idx: usize,
}

#[derive(Debug)]
pub struct OrderedNotes<'a> {
    pub placed: Vec<PlacedNote<'a>>,
    pub unanchored: Vec<&'a Note>,
}

fn span(start: u32, count: u32) -> String {
    if count > 1 { format!("{start}-{}", start + count - 1) } else { start.to_string() }
}

/// The `path:line` anchor of a note. With the hunk at hand the numbers come from the diff itself; without it (an
/// unanchored note) from what the note stored when it was written.
pub fn note_anchor(note: &Note, hunk: Option<&Hunk>) -> Anchor {
    let plain = |reference: String, old: bool| Anchor { reference, old };
    if note.scope == NoteScope::Hunk {
        let Some(hunk) = hunk else { return plain(note.path.clone(), false) };
        if hunk.new_lines > 0 {
            return plain(format!("{}:{}", note.path, span(hunk.new_start, hunk.new_lines)), false);
        }
        return plain(format!("{}:{}", note.path, span(hunk.old_start, hunk.old_lines)), true);
    }
    if let Some(lines) = selected_lines(note, hunk) {
        let numbers = |pick: fn(&DiffLine) -> Option<u32>| {
            let all: Vec<u32> = lines.iter().filter_map(pick).collect();
            all.iter().min().copied().zip(all.iter().max().copied())
        };
        let reference = |(a, b): (u32, u32)| format!("{}:{}", note.path, if a == b { a.to_string() } else { format!("{a}-{b}") });
        if let Some(range) = numbers(|l| l.new_no) {
            return plain(reference(range), false);
        }
        if let Some(range) = numbers(|l| l.old_no) {
            return plain(reference(range), true);
        }
    }
    let line = hunk.zip(note.line_idx).and_then(|(h, i)| h.lines.get(i as usize));
    let (new_no, old_no) = match line {
        Some(l) => (l.new_no, l.old_no),
        None => (note.new_no, note.old_no),
    };
    if let Some(n) = new_no {
        return plain(format!("{}:{n}", note.path), false);
    }
    if let Some(n) = old_no {
        return plain(format!("{}:{n}", note.path), true);
    }
    plain(note.path.clone(), false)
}

/// The lines of a note on a selection (`line_end` after `line_idx`), when its hunk is at hand; the end is held to the
/// hunk's last line. `None` for a note on one line, and for one whose hunk changed under it.
fn selected_lines<'a>(note: &Note, hunk: Option<&'a Hunk>) -> Option<&'a [DiffLine]> {
    if note.scope != NoteScope::Line {
        return None;
    }
    let (start, end) = (note.line_idx? as usize, note.line_end? as usize);
    let lines = &hunk?.lines;
    if end <= start || start >= lines.len() {
        return None;
    }
    Some(&lines[start..=end.min(lines.len() - 1)])
}

/// The anchor as plain text: `src/app.ts:12`, `src/app.ts:7 (old)`.
pub fn anchor_text(anchor: &Anchor) -> String {
    if anchor.old { format!("{} (old)", anchor.reference) } else { anchor.reference.clone() }
}

/// What the note quotes: its diff line (marker and text; every line of a selection), or the hunk header for a hunk note.
pub fn note_quote(note: &Note, hunk: Option<&Hunk>) -> Option<String> {
    if note.scope == NoteScope::Hunk {
        return hunk.map(|h| h.header.clone()).or_else(|| note.quote.clone());
    }
    if let Some(lines) = selected_lines(note, hunk) {
        let quoted: Vec<String> = lines.iter().map(|l| format!("{}{}", l.marker.as_char(), l.text.strip_suffix('\r').unwrap_or(&l.text))).collect();
        return Some(quoted.join("\n"));
    }
    let line = hunk.zip(note.line_idx).and_then(|(h, i)| h.lines.get(i as usize));
    match line {
        Some(l) => Some(format!("{}{}", l.marker.as_char(), l.text)),
        None => note.quote.clone(),
    }
}

fn by_age(a: &Note, b: &Note) -> Ordering {
    a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id))
}

/// Notes in reading order: by file in diff order, then by hunk, then by line (a hunk note comes before the notes on
/// that hunk's lines), then by creation time. Notes whose hunk is not in the diff are returned apart, sorted by path
/// and stored line.
pub fn order_notes<'a>(diff: &'a DiffIndex, notes: &'a [Note]) -> OrderedNotes<'a> {
    let mut where_: HashMap<&str, (usize, &DiffFile, usize, &Hunk)> = HashMap::new();
    for (file_idx, file) in diff.files.iter().enumerate() {
        for (hunk_idx, hunk) in file.hunks.iter().enumerate() {
            where_.insert(hunk.id.as_str(), (file_idx, file, hunk_idx, hunk));
        }
    }
    let mut placed = Vec::new();
    let mut unanchored = Vec::new();
    for note in notes {
        match where_.get(note.hunk_id.as_str()) {
            Some(&(file_idx, file, hunk_idx, hunk)) => placed.push(PlacedNote { note, file, file_idx, hunk, hunk_idx }),
            None => unanchored.push(note),
        }
    }
    let line_of = |n: &Note| -> i64 {
        match (n.scope, n.line_idx) {
            (NoteScope::Line, Some(i)) => i64::from(i),
            _ => -1,
        }
    };
    placed.sort_by(|a, b| {
        a.file_idx
            .cmp(&b.file_idx)
            .then(a.hunk_idx.cmp(&b.hunk_idx))
            .then(line_of(a.note).cmp(&line_of(b.note)))
            .then_with(|| by_age(a.note, b.note))
    });
    let stored_line = |n: &Note| n.new_no.or(n.old_no).unwrap_or(0);
    unanchored.sort_by(|a, b| {
        a.path.cmp(&b.path).then(stored_line(a).cmp(&stored_line(b))).then_with(|| by_age(a, b))
    });
    OrderedNotes { placed, unanchored }
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// Inline code that survives backticks in its text.
pub(crate) fn code_span(text: &str) -> String {
    if !text.contains('`') {
        return format!("`{text}`");
    }
    let ticks = "`".repeat(longest_backtick_run(text) + 1);
    format!("{ticks} {text} {ticks}")
}

/// A `diff` fence longer than any run of backticks inside it.
fn diff_fence(text: &str) -> String {
    let ticks = "`".repeat(longest_backtick_run(text).max(2) + 1);
    format!("{ticks}diff\n{text}\n{ticks}")
}

/// The blocks of one note. `commit` is the commit a note written in the view of one commit of the change comes from (7 hex): its
/// heading ends with ` (commit <sha7>)`.
fn note_blocks(note: &Note, hunk: Option<&Hunk>, commit: Option<&str>) -> Vec<String> {
    let anchor = note_anchor(note, hunk);
    let from = commit.map(|sha| format!(" (commit {})", short(sha))).unwrap_or_default();
    let mut blocks = vec![format!("### {}{}{from}", code_span(&anchor.reference), if anchor.old { " (old)" } else { "" })];
    if let Some(quote) = note_quote(note, hunk) {
        blocks.push(diff_fence(quote.strip_suffix('\r').unwrap_or(&quote)));
    }
    let body = note.body.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.trim();
    if !body.is_empty() {
        blocks.push(body.to_string());
    }
    blocks
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// A model's one-line text (a step's title, a reason) as one line of markdown: runs of whitespace, newlines included, become one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The "Look closely" section: the steps the walkthrough marked as needing a reviewer's judgement, each with where its lines are, why, and
/// whether the step is done, in walkthrough order. `None` when there are none.
fn look_blocks(looks: &[LookEntry]) -> Option<Vec<String>> {
    if looks.is_empty() {
        return None;
    }
    let done = looks.iter().filter(|l| l.done).count();
    let rows: Vec<String> = looks
        .iter()
        .map(|l| {
            let places = l.places.iter().map(|p| code_span(p)).collect::<Vec<_>>().join(", ");
            let mut row = format!("- [{}] **{}** ({}, {}): {}", if l.done { "x" } else { " " }, one_line(&l.title), places, if l.done { "done" } else { "not done" }, one_line(&l.reason));
            for note in &l.notes {
                row.push_str(&format!("\n  - **{}** {}: {}: {}", note.letter, code_span(&note.place), one_line(&note.title), one_line(&note.body)));
            }
            row
        })
        .collect();
    Some(vec!["## Look closely".to_string(), format!("{done} of {} done.", looks.len()), rows.join("\n")])
}

/// The notes of a change as one markdown document ([`notes_to_markdown_with_looks`] with no look-closely steps, which is what a change
/// with no walkthrough has).
pub fn notes_to_markdown(change: &ResolvedChange, diff: &DiffIndex, notes: &NotesFile) -> String {
    notes_to_markdown_with_looks(change, diff, notes, &[])
}

/// The notes of a change as one markdown document, with the walkthrough's look-closely steps (`looks`, see
/// [`crate::coverage::look_entries`]) listed under the header ([`notes_to_markdown_with_commits`] with no notes from commits).
/// Deterministic: the same notes always give the same text, whatever order they were stored in. Ends with one newline.
pub fn notes_to_markdown_with_looks(change: &ResolvedChange, diff: &DiffIndex, notes: &NotesFile, looks: &[LookEntry]) -> String {
    notes_to_markdown_with_commits(change, diff, notes, looks, &[])
}

/// Where an unmapped note of a commit sorts inside its commit: by path, then by the line it stored, then by age.
fn by_stored_place(a: &Note, b: &Note) -> Ordering {
    let stored_line = |n: &Note| n.new_no.or(n.old_no).unwrap_or(0);
    a.path.cmp(&b.path).then(stored_line(a).cmp(&stored_line(b))).then_with(|| by_age(a, b))
}

/// [`notes_to_markdown_with_looks`] with the notes that were written while reading one commit of the change (`from_commits`, see
/// [`crate::credit::map_notes`]). The count line counts them with the change's own notes. A note that was moved to the range's diff
/// (`mapped`) sits in its file's section among the others, in the same order, and its heading ends with ` (commit <sha7>)`. The
/// others are listed apart in `## By commit`, before `## Unanchored`: commits in the order they first appear in `from_commits`,
/// and in each the notes by path, line and age, as stored on the commit's own diff, with the same heading ending.
pub fn notes_to_markdown_with_commits(
    change: &ResolvedChange,
    diff: &DiffIndex,
    notes: &NotesFile,
    looks: &[LookEntry],
    from_commits: &[CommitNote],
) -> String {
    notes_to_markdown_with_walkthrough(change, diff, notes, looks, from_commits, None)
}

/// [`notes_to_markdown_with_commits`] for a walkthrough that was carried from an earlier range (`stale`, the words [`crate::lineage::stale_note`] gives):
/// the header says so in one more line, `- Walkthrough written for abc1234; 3 excerpts outdated`, under the range and the count of notes.
pub fn notes_to_markdown_with_walkthrough(
    change: &ResolvedChange,
    diff: &DiffIndex,
    notes: &NotesFile,
    looks: &[LookEntry],
    from_commits: &[CommitNote],
    stale: Option<&str>,
) -> String {
    // Own notes first, then the mapped ones: `origin[i]` is the commit of `all[i]` (`None` for an own note).
    let mut all: Vec<Note> = notes.notes.clone();
    let mut origin: Vec<Option<&str>> = vec![None; all.len()];
    for c in from_commits.iter().filter(|c| c.mapped) {
        all.push(c.note.clone());
        origin.push(Some(c.commit.as_str()));
    }
    let OrderedNotes { placed, unanchored } = order_notes(diff, &all);
    let commit_of = |note: &Note| all.iter().position(|n| std::ptr::eq(n, note)).and_then(|i| origin[i]);
    let total = notes.notes.len() + from_commits.len();
    let title = change.title.trim();
    let mut blocks = vec![
        format!("# Review notes: {}{}", change.label, if title.is_empty() { String::new() } else { format!(": {title}") }),
        format!("- Range: `{}..{}`\n- Notes: {total}{}", short(&diff.base), short(&diff.head), stale.map(|words| format!("\n- {words}")).unwrap_or_default()),
    ];
    blocks.extend(look_blocks(looks).into_iter().flatten());
    if total == 0 {
        blocks.push("No notes.".to_string());
    }
    let mut current_file: Option<usize> = None;
    for p in &placed {
        if current_file != Some(p.file_idx) {
            current_file = Some(p.file_idx);
            blocks.push(format!("## {}", code_span(&p.file.path)));
        }
        blocks.extend(note_blocks(p.note, Some(p.hunk), commit_of(p.note)));
    }
    let mut commit_order: Vec<&str> = Vec::new();
    for c in from_commits.iter().filter(|c| !c.mapped) {
        if !commit_order.contains(&c.commit.as_str()) {
            commit_order.push(c.commit.as_str());
        }
    }
    if !commit_order.is_empty() {
        blocks.push("## By commit".to_string());
        for sha in commit_order {
            let mut of_commit: Vec<&Note> = from_commits.iter().filter(|c| !c.mapped && c.commit == sha).map(|c| &c.note).collect();
            of_commit.sort_by(|a, b| by_stored_place(a, b));
            for note in of_commit {
                blocks.extend(note_blocks(note, None, Some(sha)));
            }
        }
    }
    if !unanchored.is_empty() {
        blocks.push("## Unanchored".to_string());
        for note in unanchored {
            blocks.extend(note_blocks(note, None, commit_of(note)));
        }
    }
    format!("{}\n", blocks.join("\n\n"))
}
