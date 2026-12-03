//! Hand-built diffs for the pure tests of commits, blame origins and credit: hunks whose ids and first line numbers the test picks.
#![allow(dead_code)]

use rundr_explain::model::*;

/// A hunk from rows of marker + text (` context`, `+added`, `-removed`), numbered from `start` on both sides.
pub fn hunk_at(id: &str, start: u32, rows: &[&str]) -> Hunk {
    let (mut old_no, mut new_no) = (start, start);
    let lines: Vec<DiffLine> = rows
        .iter()
        .map(|row| {
            let marker = match row.chars().next() {
                Some('+') => Marker::Add,
                Some('-') => Marker::Del,
                _ => Marker::Context,
            };
            let line = DiffLine {
                marker,
                text: row.chars().skip(1).collect(),
                old_no: (marker != Marker::Add).then_some(old_no),
                new_no: (marker != Marker::Del).then_some(new_no),
                no_eol: false,
            };
            if marker != Marker::Add {
                old_no += 1;
            }
            if marker != Marker::Del {
                new_no += 1;
            }
            line
        })
        .collect();
    let old_lines = lines.iter().filter(|l| l.marker != Marker::Add).count() as u32;
    let new_lines = lines.iter().filter(|l| l.marker != Marker::Del).count() as u32;
    Hunk {
        id: id.to_string(),
        ref_: id.to_uppercase(),
        header: format!("@@ -{start},{old_lines} +{start},{new_lines} @@"),
        old_start: start,
        old_lines,
        new_start: start,
        new_lines,
        section: String::new(),
        lines,
    }
}

pub fn file_at(path: &str, hunks: Vec<Hunk>) -> DiffFile {
    let count = |m: Marker| hunks.iter().flat_map(|h| &h.lines).filter(|l| l.marker == m).count() as u32;
    DiffFile {
        path: path.to_string(),
        old_path: None,
        status: FileStatus::Modified,
        binary: false,
        is_lock: false,
        typechange: false,
        additions: count(Marker::Add),
        deletions: count(Marker::Del),
        hunks,
    }
}

pub fn index_of(files: Vec<DiffFile>) -> DiffIndex {
    DiffIndex { base: "a".repeat(40), head: "b".repeat(40), files }
}

/// A full commit id made of one hex digit.
pub fn sha(digit: char) -> String {
    digit.to_string().repeat(40)
}
