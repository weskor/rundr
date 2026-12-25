//! A unified diff of two texts, made here and not by git: what [`crate::snapshot`] compares are two states of a working tree, one of which is a copy kept
//! in rundr's own folder, and git has nothing to compare the two with (`git diff --no-index` would name the files by where the copies are, and run a process
//! for each). The text it prints is `git diff --unified=3`'s: hunks of three lines of context that join when the unchanged lines between them are six or fewer,
//! the counts in `@@ -a,b +c,d @@` (a count of one is left out), the function line after it (git's default rule: the last line before the hunk that starts with a letter,
//! `_` or `$`, in the old text) and `\ No newline at end of file`, so [`crate::diff::parse`] reads it as it reads git's.
//!
//! The alignment is the shortest edit script (Myers, after the common start and end are trimmed). Past [`EDIT_MAX`] edits in the middle it gives up looking
//! for one and takes the whole middle as removed and added, which is a correct, longer diff.

/// Lines of context round a change, and the most distance between two changes that still make one hunk (twice the context).
const CONTEXT: usize = 3;
/// The most edits of the middle of two texts the search goes to before it takes the middle as replaced.
const EDIT_MAX: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Keep,
    Del,
    Add,
}

/// The lines of `text`, each with its newline (the last has none when the text does not end in one): two texts that differ in that alone differ in that line.
fn lines_of(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The edit script that turns `a` into `b`, line by line.
fn script(a: &[&str], b: &[&str]) -> Vec<Op> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut ops = vec![Op::Keep; start];
    match myers(am, bm) {
        Some(middle) => ops.extend(middle),
        None => {
            ops.extend(std::iter::repeat_n(Op::Del, am.len()));
            ops.extend(std::iter::repeat_n(Op::Add, bm.len()));
        }
    }
    ops.extend(std::iter::repeat_n(Op::Keep, end));
    ops
}

/// The shortest edit script of two slices with no common start or end, or `None` past [`EDIT_MAX`] edits.
fn myers(a: &[&str], b: &[&str]) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        let mut ops = vec![Op::Del; a.len()];
        ops.extend(std::iter::repeat_n(Op::Add, b.len()));
        return Some(ops);
    }
    let dmax = (n + m).min(EDIT_MAX as isize);
    let off = dmax + 1;
    let at = |k: isize| (k + off) as usize;
    let mut v = vec![0isize; (2 * off + 1) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=dmax {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                return Some(back(&trace, d, n, m, at));
            }
            k += 2;
        }
    }
    None
}

/// The script read back from the trace of the search that ended at `(n, m)` after `last` edits.
fn back(trace: &[Vec<isize>], last: isize, n: isize, m: isize, at: impl Fn(isize) -> usize) -> Vec<Op> {
    let (mut x, mut y) = (n, m);
    let mut ops = Vec::new();
    for d in (0..=last).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let prev_k = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) { k + 1 } else { k - 1 };
        let prev_x = v[at(prev_k)];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Keep);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Add } else { Op::Del });
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    ops
}

/// A hunk header's range: `start` and `count` as git prints them (a count of one is left out; an empty range starts at the line before).
fn range(start0: usize, count: usize) -> String {
    let start = if count == 0 { start0 } else { start0 + 1 };
    if count == 1 { start.to_string() } else { format!("{start},{count}") }
}

/// The function line git's default rule gives for a hunk starting at old line `first0` (0-based): the last line before it that starts with a letter, `_`
/// or `$`, cut at 80 characters and with its end trimmed.
fn function_line(old: &[&str], first0: usize) -> String {
    for line in old[..first0.min(old.len())].iter().rev() {
        if line.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$') {
            return line.trim_end().chars().take(80).collect();
        }
    }
    String::new()
}

fn push_line(out: &mut String, marker: char, line: &str) {
    out.push(marker);
    match line.strip_suffix('\n') {
        Some(text) => {
            out.push_str(text);
            out.push('\n');
        }
        None => {
            out.push_str(line);
            out.push_str("\n\\ No newline at end of file\n");
        }
    }
}

/// The hunks of the diff of `old` to `new` (every `@@` block, none of the file's header lines), or `None` for texts that are the same.
pub fn hunks(old: &str, new: &str) -> Option<String> {
    let (a, b) = (lines_of(old), lines_of(new));
    let ops = script(&a, &b);
    // The position (old index, new index) before each op, and where the changes are.
    let mut at = Vec::with_capacity(ops.len());
    let (mut i, mut j) = (0usize, 0usize);
    for op in &ops {
        at.push((i, j));
        match op {
            Op::Keep => {
                i += 1;
                j += 1;
            }
            Op::Del => i += 1,
            Op::Add => j += 1,
        }
    }
    let changes: Vec<usize> = ops.iter().enumerate().filter(|(_, op)| **op != Op::Keep).map(|(n, _)| n).collect();
    if changes.is_empty() {
        return None;
    }
    // Changes whose gap of kept lines is at most twice the context are one hunk.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &c in &changes {
        match groups.last_mut() {
            Some(g) if c - g.1 - 1 <= 2 * CONTEXT => g.1 = c,
            _ => groups.push((c, c)),
        }
    }
    let mut out = String::new();
    for (first, last) in groups {
        let from = first.saturating_sub(CONTEXT);
        let to = (last + 1 + CONTEXT).min(ops.len());
        // Context before the first change is kept lines only (the ops before `first` that are kept are all of them in the group's reach).
        let (old_at, new_at) = at[from];
        let (mut old_n, mut new_n) = (0usize, 0usize);
        for op in &ops[from..to] {
            match op {
                Op::Keep => {
                    old_n += 1;
                    new_n += 1;
                }
                Op::Del => old_n += 1,
                Op::Add => new_n += 1,
            }
        }
        let section = function_line(&a, old_at);
        out.push_str(&format!("@@ -{} +{} @@", range(old_at, old_n), range(new_at, new_n)));
        if !section.is_empty() {
            out.push(' ');
            out.push_str(&section);
        }
        out.push('\n');
        let (mut i, mut j) = (old_at, new_at);
        for op in &ops[from..to] {
            match op {
                Op::Keep => {
                    push_line(&mut out, ' ', a[i]);
                    i += 1;
                    j += 1;
                }
                Op::Del => {
                    push_line(&mut out, '-', a[i]);
                    i += 1;
                }
                Op::Add => {
                    push_line(&mut out, '+', b[j]);
                    j += 1;
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(n: usize) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn the_same_text_has_no_hunks() {
        assert_eq!(hunks("a\nb\n", "a\nb\n"), None);
        assert_eq!(hunks("", ""), None);
    }

    #[test]
    fn one_changed_line_has_three_lines_of_context_and_the_function_line() {
        let old = format!("fn top() {{\n{}}}\n", (1..=12).map(|i| format!("    l{i};\n")).collect::<String>());
        let new = old.replace("    l7;\n", "    seven;\n");
        let h = hunks(&old, &new).expect("a change");
        assert_eq!(h, "@@ -5,7 +5,7 @@ fn top() {\n     l4;\n     l5;\n     l6;\n-    l7;\n+    seven;\n     l8;\n     l9;\n     l10;\n");
    }

    #[test]
    fn changes_six_lines_apart_are_one_hunk_and_seven_apart_are_two() {
        let old = numbered(30);
        let near = old.replace("line 10\n", "ten\n").replace("line 17\n", "seventeen\n");
        assert_eq!(hunks(&old, &near).expect("a change").matches("@@ -").count(), 1);
        let far = old.replace("line 10\n", "ten\n").replace("line 18\n", "eighteen\n");
        assert_eq!(hunks(&old, &far).expect("a change").matches("@@ -").count(), 2);
    }

    #[test]
    fn a_new_file_and_an_emptied_one_use_the_zero_ranges_git_does() {
        assert_eq!(hunks("", "one\ntwo\n").as_deref(), Some("@@ -0,0 +1,2 @@\n+one\n+two\n"));
        assert_eq!(hunks("one\n", "").as_deref(), Some("@@ -1 +0,0 @@\n-one\n"));
    }

    #[test]
    fn a_missing_final_newline_is_a_change_of_that_line_and_is_marked() {
        let h = hunks("a\nb\n", "a\nb").expect("a change");
        assert_eq!(h, "@@ -1,2 +1,2 @@\n a\n-b\n+b\n\\ No newline at end of file\n");
    }

    /// Applies the hunks of a diff to `old`: what a patch tool does, to prove the diff says how to make `new`.
    fn apply(old: &str, hunks: &str) -> String {
        let a = lines_of(old);
        let mut out: Vec<String> = Vec::new();
        let mut at = 0usize;
        let mut last: Option<char> = None;
        for line in hunks.split_inclusive('\n') {
            if let Some(rest) = line.strip_prefix("@@ -") {
                let start: usize = rest.split([',', ' ']).next().expect("start").parse().expect("number");
                let count_zero = rest.split(' ').next().expect("old range").ends_with(",0");
                let start0 = if count_zero { start } else { start - 1 };
                while at < start0 {
                    out.push(a[at].to_owned());
                    at += 1;
                }
                continue;
            }
            if line.starts_with('\\') {
                if last == Some('+') || last == Some(' ') {
                    let l = out.last_mut().expect("a line before the marker");
                    *l = l.strip_suffix('\n').unwrap_or(l).to_owned();
                }
                continue;
            }
            let (marker, text) = line.split_at(1);
            last = marker.chars().next();
            match marker {
                " " => {
                    out.push(a[at].to_owned());
                    at += 1;
                }
                "-" => at += 1,
                "+" => out.push(text.to_owned()),
                _ => unreachable!("{line:?}"),
            }
        }
        while at < a.len() {
            out.push(a[at].to_owned());
            at += 1;
        }
        out.concat()
    }

    #[test]
    fn what_the_hunks_say_made_into_the_old_text_is_the_new_one() {
        let base = numbered(60);
        let cases = [
            (base.clone(), base.replace("line 3\n", "three\n").replace("line 40\n", "forty\nforty b\n")),
            (base.clone(), base.lines().filter(|l| l.len() % 2 == 0).map(|l| format!("{l}\n")).collect()),
            (base.clone(), format!("top\n{base}bottom\n")),
            (base.clone(), String::new()),
            (String::new(), base.clone()),
            ("x\ny\nz".to_owned(), "x\nq\nz\n".to_owned()),
            ("a\nb\nc\nd\ne\nf\ng\nh\n".to_owned(), "h\ng\nf\ne\nd\nc\nb\na\n".to_owned()),
        ];
        for (old, new) in cases {
            let h = hunks(&old, &new).expect("they differ");
            assert_eq!(apply(&old, &h), new, "hunks:\n{h}");
        }
    }

    #[test]
    fn a_pair_of_texts_with_no_short_script_is_replaced_whole_and_still_correct() {
        let old: String = (0..2000).map(|i| format!("a{i}\n")).collect();
        let new: String = (0..2000).map(|i| format!("b{i}\n")).collect();
        let h = hunks(&old, &new).expect("they differ");
        assert_eq!(h.lines().filter(|l| l.starts_with('-')).count(), 2000);
        assert_eq!(h.lines().filter(|l| l.starts_with('+')).count(), 2000);
        assert_eq!(apply(&old, &h), new);
    }
}
