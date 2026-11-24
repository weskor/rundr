//! "Hide whitespace changes", pure: which changed lines of a hunk differ only in whitespace. Such lines are left out
//! of coverage while the option is on. Nothing here reads or writes coverage.

use crate::model::{Hunk, Marker};

/// What a changed line is under "hide whitespace changes".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ws {
    No,
    /// The index (into the same line slice) of the line it is paired with.
    Pair(u32),
    /// A pure blank line that was added or removed.
    Blank,
}

/// Equal once every whitespace character (leading, trailing, inner runs, tabs, `\r`) is removed.
pub fn same_ignoring_whitespace(a: &str, b: &str) -> bool {
    a.chars().filter(|c| !c.is_whitespace()).eq(b.chars().filter(|c| !c.is_whitespace()))
}

/// Nothing but whitespace (empty counts).
pub fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

/// One entry per input line. Context lines are `No`. Within each run of removed lines immediately followed by a run of
/// added lines, lines are paired greedily in order: the removed lines are walked in order with a cursor `j` into the
/// added lines; a removed line pairs with the first added line at or after `j` that is equal ignoring whitespace, and
/// the cursor moves past it; a removed line with no such partner stays unpaired and the cursor stays. Pairing in order
/// keeps a reindented block 1:1 and never pairs a moved line (removed in one run, added in another). A run without
/// its counterpart has no pairs. Afterwards an unpaired blank line is `Blank`; everything else is `No`.
pub fn classify(lines: &[(Marker, &str)]) -> Vec<Ws> {
    let mut out = vec![Ws::No; lines.len()];
    let run_end = |from: usize, marker: Marker| {
        let mut end = from;
        while end < lines.len() && lines[end].0 == marker {
            end += 1;
        }
        end
    };
    let mut i = 0;
    while i < lines.len() {
        if lines[i].0 != Marker::Del {
            i += 1;
            continue;
        }
        let del_end = run_end(i, Marker::Del);
        let add_end = run_end(del_end, Marker::Add);
        let mut cursor = del_end;
        for d in i..del_end {
            if let Some(k) = (cursor..add_end).find(|&k| same_ignoring_whitespace(lines[d].1, lines[k].1)) {
                out[d] = Ws::Pair(k as u32);
                out[k] = Ws::Pair(d as u32);
                cursor = k + 1;
            }
        }
        i = add_end.max(del_end);
    }
    for (slot, (marker, text)) in out.iter_mut().zip(lines) {
        if *slot == Ws::No && *marker != Marker::Context && is_blank(text) {
            *slot = Ws::Blank;
        }
    }
    out
}

pub fn classify_hunk(hunk: &Hunk) -> Vec<Ws> {
    let lines: Vec<(Marker, &str)> = hunk.lines.iter().map(|l| (l.marker, l.text.as_str())).collect();
    classify(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spec: &[(char, &str)]) -> Vec<Ws> {
        let lines: Vec<(Marker, &str)> = spec
            .iter()
            .map(|(c, t)| {
                let m = match c {
                    '+' => Marker::Add,
                    '-' => Marker::Del,
                    _ => Marker::Context,
                };
                (m, *t)
            })
            .collect();
        classify(&lines)
    }

    #[test]
    fn a_reindented_block_pairs_one_to_one_in_order() {
        let ws = run(&[('-', "a();"), ('-', "b();"), ('-', "c();"), ('+', "    a();"), ('+', "    b();"), ('+', "    c();")]);
        assert_eq!(ws, vec![Ws::Pair(3), Ws::Pair(4), Ws::Pair(5), Ws::Pair(0), Ws::Pair(1), Ws::Pair(2)]);
    }

    #[test]
    fn trailing_space_tabs_inner_runs_and_crlf_pair() {
        assert_eq!(run(&[('-', "x = 1;  "), ('+', "x = 1;")]), vec![Ws::Pair(1), Ws::Pair(0)]);
        assert_eq!(run(&[('-', "\tfoo"), ('+', "    foo")]), vec![Ws::Pair(1), Ws::Pair(0)]);
        assert_eq!(run(&[('-', "a  =  b"), ('+', "a = b")]), vec![Ws::Pair(1), Ws::Pair(0)]);
        assert_eq!(run(&[('-', "foo\r"), ('+', "foo")]), vec![Ws::Pair(1), Ws::Pair(0)]);
    }

    #[test]
    fn a_changed_word_is_not_a_pair() {
        assert_eq!(run(&[('-', "let a = 1;"), ('+', "let b = 1;")]), vec![Ws::No, Ws::No]);
    }

    #[test]
    fn a_moved_line_is_never_a_pair() {
        let ws = run(&[('-', "moved();"), (' ', "keep"), ('+', "  moved();")]);
        assert_eq!(ws, vec![Ws::No, Ws::No, Ws::No]);
        let ws = run(&[('-', "moved();"), ('-', "other"), (' ', "keep"), ('+', "x"), ('+', " moved();")]);
        assert_eq!(ws, vec![Ws::No; 5]);
    }

    #[test]
    fn blank_lines_are_blank_unless_paired() {
        assert_eq!(run(&[(' ', "a"), ('+', ""), (' ', "b")]), vec![Ws::No, Ws::Blank, Ws::No]);
        assert_eq!(run(&[(' ', "a"), ('-', "   "), (' ', "b")]), vec![Ws::No, Ws::Blank, Ws::No]);
        assert_eq!(run(&[('-', "  "), ('+', "")]), vec![Ws::Pair(1), Ws::Pair(0)]);
        assert_eq!(run(&[('-', "x"), ('+', "y"), ('+', "")]), vec![Ws::No, Ws::No, Ws::Blank]);
    }

    #[test]
    fn pairing_is_greedy_in_order() {
        // Removed [A, B], added [X, A', B']: X stays unpaired.
        let ws = run(&[('-', "A"), ('-', "B"), ('+', "X"), ('+', " A"), ('+', " B")]);
        assert_eq!(ws, vec![Ws::Pair(3), Ws::Pair(4), Ws::No, Ws::Pair(0), Ws::Pair(1)]);
        // Removed [A, B], added [B', A']: A pairs with A' (the cursor then passes B'), B stays unpaired.
        let ws = run(&[('-', "A"), ('-', "B"), ('+', " B"), ('+', " A")]);
        assert_eq!(ws, vec![Ws::Pair(3), Ws::No, Ws::No, Ws::Pair(0)]);
    }

    #[test]
    fn a_run_without_its_counterpart_has_no_pairs() {
        assert_eq!(run(&[('-', "a"), (' ', "ctx"), ('+', " a")]), vec![Ws::No; 3]);
        assert_eq!(run(&[('+', " a"), ('-', "a")]), vec![Ws::No; 2], "an added run before a removed one is no pair");
        assert_eq!(run(&[('-', "a"), ('-', "b")]), vec![Ws::No; 2]);
    }

    #[test]
    fn context_is_untouched_and_runs_are_independent() {
        let ws = run(&[(' ', ""), ('-', "a"), ('+', " a"), (' ', " "), ('-', "b"), ('+', "c")]);
        assert_eq!(ws, vec![Ws::No, Ws::Pair(2), Ws::Pair(1), Ws::No, Ws::No, Ws::No]);
    }

    #[test]
    fn helpers() {
        assert!(same_ignoring_whitespace(" a\tb ", "ab"));
        assert!(!same_ignoring_whitespace("ab", "a b c"));
        assert!(is_blank("") && is_blank(" \t\r") && !is_blank(" x"));
    }
}
