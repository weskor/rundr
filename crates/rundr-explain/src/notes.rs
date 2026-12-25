//! Where a review note sits in the diff: its anchor (`src/app.ts:12`, `src/app.ts:7 (old)`) and the reading order of a list of notes (by file in diff
//! order, then hunk, then line; those whose hunk is gone apart). The notes list in Review and the note sent to an agent use them.

use std::cmp::Ordering;
use std::collections::HashMap;

use rundr_git::model::{DiffFile, DiffIndex, DiffLine, Hunk};
use crate::model::{Note, NoteScope};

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
