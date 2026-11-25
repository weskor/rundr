//! The origin of each added line, without git: the `--line-porcelain` parser and the table of origins.
mod common;

use std::collections::BTreeMap;

use common::hunks::{file_at, hunk_at, index_of, sha};
use rundr_explain::blame::{BlameLine, Origin, OriginCounts, OriginTable, parse_porcelain};
use rundr_explain::model::FileStatus;

/// One record as `git blame --line-porcelain` prints it.
struct Rec<'a> {
    sha: String,
    orig: u32,
    fin: u32,
    group: Option<u32>,
    boundary: bool,
    previous: Option<(String, &'a str)>,
    filename: &'a str,
    content: &'a [u8],
}

fn rec<'a>(sha: &str, orig: u32, fin: u32, filename: &'a str, content: &'a [u8]) -> Rec<'a> {
    Rec { sha: sha.to_string(), orig, fin, group: None, boundary: false, previous: None, filename, content }
}

fn render(records: &[Rec<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for r in records {
        let group = r.group.map(|g| format!(" {g}")).unwrap_or_default();
        out.extend(format!("{} {} {}{group}\n", r.sha, r.orig, r.fin).bytes());
        out.extend(b"author A U Thor\nauthor-mail <a@example.invalid>\nauthor-time 1767225600\nauthor-tz +0000\n");
        out.extend(b"committer C Ommitter\ncommitter-mail <c@example.invalid>\ncommitter-time 1767225600\ncommitter-tz +0000\n");
        out.extend(b"summary filename is not a key here\n");
        if r.boundary {
            out.extend(b"boundary\n");
        }
        if let Some((prev, path)) = &r.previous {
            out.extend(format!("previous {prev} {path}\n").bytes());
        }
        out.extend(format!("filename {}\n", r.filename).bytes());
        out.push(b'\t');
        out.extend(r.content);
        out.push(b'\n');
    }
    out
}

fn line(commit: &str, orig_line: u32, path: &str, boundary: bool) -> BlameLine {
    BlameLine { commit: commit.to_string(), orig_line, path: path.to_string(), boundary }
}

#[test]
fn reads_the_commit_the_line_number_there_and_the_path_there_of_every_line_in_order() {
    let mut first = rec(&sha('a'), 4, 1, "src/lib.rs", b"fn main() {}");
    first.group = Some(2);
    let second = rec(&sha('a'), 5, 2, "src/lib.rs", b"");
    let third = rec(&sha('b'), 1, 3, "src/lib.rs", b"    indented");
    let lines = parse_porcelain(&render(&[first, second, third]));
    assert_eq!(lines, vec![line(&sha('a'), 4, "src/lib.rs", false), line(&sha('a'), 5, "src/lib.rs", false), line(&sha('b'), 1, "src/lib.rs", false)]);
}

#[test]
fn a_boundary_line_is_flagged_and_the_others_are_not() {
    let mut old = rec(&sha('9'), 7, 1, "a.txt", b"from before the range");
    old.boundary = true;
    let new = rec(&sha('c'), 2, 2, "a.txt", b"new");
    let lines = parse_porcelain(&render(&[old, new]));
    assert_eq!(lines, vec![line(&sha('9'), 7, "a.txt", true), line(&sha('c'), 2, "a.txt", false)]);
}

#[test]
fn a_rename_is_followed_through_the_filename_header_not_the_previous_one() {
    let mut moved = rec(&sha('a'), 3, 1, "old/name.rs", b"written before the move");
    moved.previous = Some((sha('7'), "older/name.rs"));
    let mut edited = rec(&sha('b'), 9, 2, "new/name.rs", b"written after it");
    edited.previous = Some((sha('a'), "old/name.rs"));
    let lines = parse_porcelain(&render(&[moved, edited]));
    assert_eq!(lines, vec![line(&sha('a'), 3, "old/name.rs", false), line(&sha('b'), 9, "new/name.rs", false)]);
}

#[test]
fn a_crlf_files_lines_keep_their_carriage_return_out_of_the_way() {
    let a = rec(&sha('a'), 1, 1, "win.txt", b"one\r");
    let b = rec(&sha('a'), 2, 2, "win.txt", b"\r");
    let c = rec(&sha('b'), 1, 3, "win.txt", b"three\r");
    let lines = parse_porcelain(&render(&[a, b, c]));
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[2], line(&sha('b'), 1, "win.txt", false));
}

#[test]
fn file_content_that_looks_like_porcelain_is_never_read_for_keys() {
    let tricky: [&[u8]; 6] = [
        b"filename /etc/passwd",
        b"boundary",
        b"\t",
        b"1111111111111111111111111111111111111111 9 9 1",
        &[0xff, 0xfe, b'x', 0x00, b'y'],
        b"previous 2222222222222222222222222222222222222222 evil",
    ];
    let records: Vec<Rec<'_>> = tricky.iter().enumerate().map(|(i, c)| rec(&sha('a'), i as u32 + 1, i as u32 + 1, "f.txt", c)).collect();
    let lines = parse_porcelain(&render(&records));
    assert_eq!(lines.len(), 6);
    assert!(lines.iter().all(|l| l.path == "f.txt" && !l.boundary && l.commit == sha('a')));
    assert_eq!(lines.iter().map(|l| l.orig_line).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_quoted_filename_is_unquoted() {
    // git quotes a name with a tab, newline, quote or backslash, and writes other bytes as octal.
    let cases = [
        (r#""dir/a \"quoted\" name.txt""#, "dir/a \"quoted\" name.txt"),
        (r#""tab\there\nnewline\\back""#, "tab\there\nnewline\\back"),
        (r#""caf\303\251.txt""#, "café.txt"),
        ("plain name with spaces.txt", "plain name with spaces.txt"),
        (r#""\a\b\f\r\v\101""#, "\u{7}\u{8}\u{c}\r\u{b}A"),
    ];
    for (written, path) in cases {
        let lines = parse_porcelain(&render(&[rec(&sha('a'), 1, 1, written, b"x")]));
        assert_eq!(lines, vec![line(&sha('a'), 1, path, false)], "{written}");
    }
}

#[test]
fn a_header_with_a_group_size_and_one_without_are_both_records() {
    let mut grouped = rec(&sha('a'), 1, 1, "f", b"x");
    grouped.group = Some(3);
    let plain = rec(&sha('a'), 2, 2, "f", b"y");
    assert_eq!(parse_porcelain(&render(&[grouped, plain])).len(), 2);
}

#[test]
fn text_that_is_not_a_record_is_skipped_and_a_cut_record_is_dropped() {
    assert_eq!(parse_porcelain(b""), vec![]);
    assert_eq!(parse_porcelain(b"fatal: no such path\n"), vec![]);
    let mut text = b"warning: noise\n".to_vec();
    text.extend(render(&[rec(&sha('a'), 1, 1, "f", b"kept")]));
    text.extend(format!("{} 2 2\nauthor Cut Off\nfilename f\n", sha('a')).bytes());
    let lines = parse_porcelain(&text);
    assert_eq!(lines, vec![line(&sha('a'), 1, "f", false)]);
}

fn origin(digit: char, path: &str, line: u32) -> Origin {
    Origin { commit: sha(digit), path: path.to_string(), line }
}

/// `a.rs` has lines 1, 2 (added) 3 (context) 4 (added); `b.rs` is new with lines 1, 2; `gone.rs` is deleted; `lock.lock` is a lockfile.
fn range() -> rundr_explain::model::DiffIndex {
    let mut gone = file_at("gone.rs", vec![hunk_at("g", 1, &["-x", "-y"])]);
    gone.status = FileStatus::Deleted;
    let mut lock = file_at("lock.lock", vec![hunk_at("l", 1, &["+z"])]);
    lock.is_lock = true;
    let mut bin = file_at("img.png", vec![]);
    bin.binary = true;
    index_of(vec![
        file_at("a.rs", vec![hunk_at("a1", 1, &["+one", "+two", " three", "-gone", "+four"])]),
        file_at("b.rs", vec![hunk_at("b1", 1, &["+uno", "+dos"])]),
        gone,
        lock,
        bin,
    ])
}

fn table() -> OriginTable {
    OriginTable::from_files(BTreeMap::from([
        ("a.rs".to_string(), vec![Some(origin('c', "a.rs", 10)), None, Some(origin('c', "a.rs", 12)), Some(origin('d', "old_a.rs", 1))]),
        ("b.rs".to_string(), vec![Some(origin('c', "b.rs", 1))]),
    ]))
}

#[test]
fn looks_an_origin_up_by_path_and_new_side_line() {
    let t = table();
    assert_eq!(t.origin("a.rs", 1), Some(&origin('c', "a.rs", 10)));
    assert_eq!(t.origin("a.rs", 4), Some(&origin('d', "old_a.rs", 1)));
    assert_eq!(t.origin("a.rs", 2), None, "a boundary line has none");
    assert_eq!(t.origin("a.rs", 0), None, "lines are numbered from 1");
    assert_eq!(t.origin("a.rs", 5), None);
    assert_eq!(t.origin("b.rs", 2), None);
    assert_eq!(t.origin("nope.rs", 1), None);
    assert!(t.has_file("a.rs") && t.has_file("b.rs"));
    assert!(!t.has_file("nope.rs"));
    assert!(!OriginTable::default().has_file("a.rs"));
}

#[test]
fn counts_sort_every_added_line_of_a_countable_file_into_exactly_one_bucket() {
    let counts = table().counts(&range());
    // a.rs: lines 1 (c), 2 (boundary), 4 (d). b.rs: line 1 (c), line 2 has no blame entry. gone, lock and binary files are not counted.
    assert_eq!(
        counts,
        OriginCounts { by_commit: BTreeMap::from([(sha('c'), 2), (sha('d'), 1)]), boundary: 1, unmapped: 1 }
    );
    let added: u32 = range().files.iter().filter(|f| f.path == "a.rs" || f.path == "b.rs").map(|f| f.additions).sum();
    assert_eq!(counts.by_commit.values().sum::<u32>() + counts.boundary + counts.unmapped, added);
}

#[test]
fn a_file_with_no_blame_data_is_all_unmapped() {
    let counts = OriginTable::default().counts(&range());
    assert_eq!(counts, OriginCounts { by_commit: BTreeMap::new(), boundary: 0, unmapped: 5 });
}

#[test]
fn counts_of_an_empty_diff_are_empty() {
    assert_eq!(table().counts(&index_of(vec![])), OriginCounts::default());
}
