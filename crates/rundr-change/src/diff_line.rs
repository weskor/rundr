//! The line of the new text a row of the diff is on: where an editor opens for it (Open in).

use rune_kit::diff::{FileDiff, Hunk, LineKind};

/// The lines of `file`'s hunk `h`, the new line number of line `i`: its own, or where the lines after it start (a removed line is between two of the new text).
pub fn new_line(hunk: &Hunk, i: usize) -> u32 {
    hunk.lines.iter().skip(i).find_map(|l| l.new).or_else(|| hunk.lines.iter().take(i).rev().find_map(|l| l.new).map(|n| n + 1)).unwrap_or(hunk.new_start.max(1))
}

/// The line of the first change in `hunk`, in the new text.
pub fn hunk_line(hunk: &Hunk) -> u32 {
    hunk.lines.iter().position(|l| l.kind != LineKind::Context).map_or(hunk.new_start.max(1), |i| new_line(hunk, i))
}

/// The first change of `file`, in the new text.
pub fn file_line(file: &FileDiff) -> Option<u32> {
    file.hunks.first().map(hunk_line)
}

/// A row's key of the diff in the code view (`df3.n12`) as the file's number and what follows it (`.n12`).
pub fn diff_key(key: &str) -> Option<(usize, &str)> {
    let rest = key.strip_prefix("df")?;
    let end = rest.find('.').unwrap_or(rest.len());
    Some((rest[..end].parse().ok()?, &rest[end..]))
}

/// The new line number a line of the old text has, where the lines in between are neither added nor removed: the old number moved by what the hunks before it
/// added and removed.
fn new_of_old(file: &FileDiff, old: u32) -> u32 {
    let mut shift: i64 = 0;
    for hunk in &file.hunks {
        if old < hunk.old_start {
            break;
        }
        if old < hunk.old_start + hunk.old_count {
            return hunk.lines.iter().find(|l| l.old == Some(old)).and_then(|l| l.new).unwrap_or(hunk.new_start.max(1));
        }
        shift = i64::from(hunk.new_start + hunk.new_count) - i64::from(hunk.old_start + hunk.old_count);
    }
    u32::try_from(i64::from(old) + shift).unwrap_or(1).max(1)
}

/// The line in the new text a row of the diff with key `tail` (what follows `df<file>`) is on: a line's own, the first change of a hunk or a bar's hunk, the
/// file's first change for its header.
pub fn line_of(file: &FileDiff, tail: &str) -> Option<u32> {
    let number = |rest: &str| rest.parse::<u32>().ok();
    let hunk = |n: &str| number(n).and_then(|n| file.hunks.get(n as usize)).map(hunk_line);
    if let Some(n) = tail.strip_prefix(".n") {
        return number(n);
    }
    if let Some(n) = tail.strip_prefix(".c") {
        return number(n).map(|old| new_of_old(file, old));
    }
    if let Some(n) = tail.strip_prefix(".o") {
        let old = number(n)?;
        return file.hunks.iter().find_map(|h| h.lines.iter().position(|l| l.kind == LineKind::Removed && l.old == Some(old)).map(|i| new_line(h, i)));
    }
    match tail.get(..2) {
        Some(".g" | ".s" | ".w") => hunk(&tail[2..]).or_else(|| file_line(file)),
        _ => file_line(file),
    }
}
