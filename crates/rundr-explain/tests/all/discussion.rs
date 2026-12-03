//! `discussion`: where a thread stands against the diff being read. `place` is pure, so its tests build small diffs by `diff::parse` from patch text
//! (the numbers are real git's) and answer the drift question by hand; `place_in_repo` is run once over a real throwaway repository.
use crate::common;

use std::cell::RefCell;

use common::hunks::sha;
use common::{commit_all, git, make_repo, write};
use rundr_explain::diff;
use rundr_explain::discussion::{MOST_PAIRS, PathDrift, Placed, Placement, Why, place, place_all, place_in_repo};
use rundr_explain::forge::{Note, Position, Resolution, Side, Thread};
use rundr_explain::model::DiffIndex;

/// One file of a diff: its raw status letter (`M`, `A`, `D`, `R`), path (the new one), the old path of a rename and the text of its hunks.
struct F<'a> {
    status: char,
    path: &'a str,
    old: Option<&'a str>,
    hunks: &'a str,
}

fn f<'a>(path: &'a str, hunks: &'a str) -> F<'a> {
    F { status: 'M', path, old: None, hunks }
}

/// The diff `1111…..2222…` of `files`, built from the patch and raw listing git would print.
fn index(files: &[F]) -> DiffIndex {
    let mut patch = String::new();
    let mut raw: Vec<u8> = Vec::new();
    for file in files {
        let old = file.old.unwrap_or(file.path);
        patch += &format!("diff --git a/{old} b/{}\nindex 1111111..2222222 100644\n--- a/{old}\n+++ b/{}\n{}", file.path, file.path, file.hunks);
        if file.status == 'R' {
            raw.extend(format!(":100644 100644 1111111 2222222 R100\0{old}\0{}\0", file.path).bytes());
        } else {
            raw.extend(format!(":100644 100644 1111111 2222222 {}\0{}\0", file.status, file.path).bytes());
        }
    }
    diff::parse(&patch, &raw, &sha('1'), &sha('2'))
}

/// `src/lib.rs` as the range changes it: old lines 10-13 are `a b c d`, new lines 10-14 are `a b NEW c D`.
const RANGE: &str = "@@ -10,4 +10,5 @@\n a\n b\n+NEW\n c\n-d\n+D\n";

fn range() -> DiffIndex {
    index(&[f("src/lib.rs", RANGE)])
}

fn drift_of(hunks: &str) -> PathDrift {
    PathDrift::of_file(&index(&[f("src/lib.rs", hunks)]).files[0]).expect("a drift")
}

fn position(path: &str, side: Side, line: Option<u32>, start: Option<u32>, head: Option<&str>, base: Option<&str>) -> Position {
    Position { path: path.to_string(), old_path: None, side, line, start, base_sha: base.map(String::from), start_sha: None, head_sha: head.map(String::from) }
}

fn thread(position: Option<Position>) -> Thread {
    Thread { id: "t".to_string(), resolution: Resolution::Unresolved, notes: vec![Note { id: "n".into(), author: "a".into(), created_at: None, body: "x".into(), body_cut: false }], position }
}

/// A drift question that must not be asked.
fn never(from: &str, to: &str, path: &str) -> Option<PathDrift> {
    panic!("drift asked: {from} {to} {path}")
}

fn inline(file: usize, side: Side, line: u32, start: Option<u32>) -> Placement {
    Placement::Inline(Placed { file, side, line, start })
}

fn at_head(path: &str, line: u32) -> Thread {
    thread(Some(position(path, Side::New, Some(line), None, Some(&sha('2')), None)))
}

// ---- exact -------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_thread_made_at_the_range_s_head_is_on_the_row_of_its_line() {
    let diff = range();
    assert_eq!(place(&at_head("src/lib.rs", 12), &diff, &never), inline(0, Side::New, 12, None), "an added line");
    assert_eq!(place(&at_head("src/lib.rs", 10), &diff, &never), inline(0, Side::New, 10, None), "an unchanged line of the hunk");
    assert_eq!(place(&at_head("src/lib.rs", 13), &diff, &never), inline(0, Side::New, 13, None));
    assert_eq!(place(&at_head("src/lib.rs", 14), &diff, &never), inline(0, Side::New, 14, None));
}

#[test]
fn a_range_keeps_its_first_line() {
    let t = thread(Some(position("src/lib.rs", Side::New, Some(12), Some(10), Some(&sha('2')), None)));
    assert_eq!(place(&t, &range(), &never), inline(0, Side::New, 12, Some(10)));
}

#[test]
fn a_line_outside_every_hunk_or_a_file_outside_the_diff_is_not_on_a_row() {
    let diff = index(&[f("src/other.rs", "@@ -1,1 +1,1 @@\n-x\n+y\n"), f("src/lib.rs", RANGE)]);
    assert_eq!(place(&at_head("src/lib.rs", 50), &diff, &never), Placement::Outdated(Why::LineNotInDiff));
    assert_eq!(place(&at_head("src/lib.rs", 9), &diff, &never), Placement::Outdated(Why::LineNotInDiff));
    assert_eq!(place(&at_head("src/missing.rs", 12), &diff, &never), Placement::Outdated(Why::FileNotInDiff));
    assert_eq!(place(&at_head("src/lib.rs", 12), &diff, &never), inline(1, Side::New, 12, None), "the file's index in the diff");
}

#[test]
fn the_old_side_is_the_removed_and_unchanged_lines_numbered_at_the_base() {
    let diff = range();
    let old = |line: u32| thread(Some(position("src/lib.rs", Side::Old, Some(line), None, Some(&sha('2')), Some(&sha('1')))));
    assert_eq!(place(&old(13), &diff, &never), inline(0, Side::Old, 13, None), "the removed line");
    assert_eq!(place(&old(12), &diff, &never), inline(0, Side::Old, 12, None), "an unchanged line");
    assert_eq!(place(&old(14), &diff, &never), Placement::Outdated(Why::LineNotInDiff));
    // An added line has no old number; line 12 on the old side is `c`, not `NEW`.
    let new_only = index(&[f("a.rs", "@@ -1,0 +2,1 @@\n+x\n")]);
    let t = thread(Some(position("a.rs", Side::Old, Some(2), None, None, Some(&sha('1')))));
    assert_eq!(place(&t, &new_only, &never), Placement::Outdated(Why::LineNotInDiff));
}

#[test]
fn an_old_side_thread_that_does_not_say_its_base_is_exact_only_at_the_head() {
    let diff = range();
    let old = |head: Option<&str>| thread(Some(position("src/lib.rs", Side::Old, Some(13), None, head, None)));
    assert_eq!(place(&old(Some(&sha('2'))), &diff, &never), inline(0, Side::Old, 13, None));
    assert_eq!(place(&old(Some(&sha('a'))), &diff, &never), Placement::Outdated(Why::NotComparable));
    assert_eq!(place(&old(None), &diff, &never), Placement::Outdated(Why::NotComparable));
}

#[test]
fn a_thread_with_no_commit_at_all_is_not_comparable_and_nothing_is_asked() {
    let t = thread(Some(position("src/lib.rs", Side::New, Some(12), None, None, None)));
    assert_eq!(place(&t, &range(), &never), Placement::Outdated(Why::NotComparable));
}

#[test]
fn a_commit_id_matches_by_a_prefix_of_seven_either_way_and_not_by_a_shorter_one() {
    let diff = range();
    let short = &sha('2')[..7];
    assert_eq!(place(&thread(Some(position("src/lib.rs", Side::New, Some(12), None, Some(short), None))), &diff, &never), inline(0, Side::New, 12, None));

    let mut shortened = range();
    shortened.head = sha('2')[..9].to_string();
    assert_eq!(place(&at_head("src/lib.rs", 12), &shortened, &never), inline(0, Side::New, 12, None), "the range's id may be the short one");

    let asked = RefCell::new(Vec::new());
    let ask = |from: &str, to: &str, path: &str| {
        asked.borrow_mut().push((from.to_string(), to.to_string(), path.to_string()));
        None
    };
    let six = &sha('2')[..6];
    assert_eq!(place(&thread(Some(position("src/lib.rs", Side::New, Some(12), None, Some(six), None))), &diff, &ask), Placement::Outdated(Why::NotComparable));
    assert_eq!(asked.borrow().len(), 1, "six characters are not the same commit");
    let different = format!("{}{}", &sha('2')[..7], "f".repeat(33));
    assert_eq!(place(&thread(Some(position("src/lib.rs", Side::New, Some(12), None, Some(&different), None))), &diff, &ask), Placement::Outdated(Why::NotComparable));
    assert_eq!(asked.borrow().len(), 2);
}

// ---- through the drift -----------------------------------------------------------------------------------------------------------

fn made_at(line: u32, start: Option<u32>) -> Thread {
    thread(Some(position("src/lib.rs", Side::New, Some(line), start, Some(&sha('a')), None)))
}

#[test]
fn a_line_that_is_unchanged_since_the_thread_was_made_is_placed_where_it_is_now() {
    let diff = range();
    // Nothing happened to the file between the two commits.
    let identity = |_: &str, _: &str, path: &str| Some(PathDrift::identity(path));
    assert_eq!(place(&made_at(10, None), &diff, &identity), inline(0, Side::New, 10, None));
    assert_eq!(place(&made_at(2, None), &diff, &identity), Placement::Outdated(Why::LineNotInDiff), "unchanged, and not in the range's diff");

    // Two lines were added above it: it is two lines further down now, which is where the range's diff has it.
    let shifted = drift_of("@@ -3,0 +4,2 @@\n+x\n+y\n");
    let asked = RefCell::new(Vec::new());
    let ask = |from: &str, to: &str, path: &str| {
        asked.borrow_mut().push((from.to_string(), to.to_string(), path.to_string()));
        Some(shifted.clone())
    };
    assert_eq!(place(&made_at(10, None), &diff, &ask), inline(0, Side::New, 12, None));
    assert_eq!(place(&made_at(8, None), &diff, &ask), inline(0, Side::New, 10, None));
    assert_eq!(asked.borrow()[0], (sha('a'), sha('2'), "src/lib.rs".to_string()), "from the commit it was made at, to the range's head, by the path it had");
}

#[test]
fn a_line_that_was_changed_or_removed_since_is_outdated_as_changed() {
    let diff = range();
    let with = |hunks: &str| {
        let drift = drift_of(hunks);
        move |_: &str, _: &str, _: &str| Some(drift.clone())
    };
    assert_eq!(place(&made_at(11, None), &diff, &with("@@ -11,1 +11,1 @@\n-b\n+B\n")), Placement::Outdated(Why::Changed));
    assert_eq!(place(&made_at(11, None), &diff, &with("@@ -11,1 +10,0 @@\n-b\n")), Placement::Outdated(Why::Changed));
    assert_eq!(place(&made_at(10, None), &diff, &with("@@ -11,1 +11,1 @@\n-b\n+B\n")), inline(0, Side::New, 10, None), "its neighbour changed, it did not");
}

#[test]
fn a_range_loses_its_first_line_where_that_one_changed_and_keeps_the_last() {
    let diff = range();
    let shifted = drift_of("@@ -3,0 +4,2 @@\n+x\n+y\n");
    let both = |_: &str, _: &str, _: &str| Some(shifted.clone());
    assert_eq!(place(&made_at(10, Some(8)), &diff, &both), inline(0, Side::New, 12, Some(10)));
    let edited_start = drift_of("@@ -3,0 +4,2 @@\n+x\n+y\n@@ -8,1 +10,1 @@\n-h\n+H\n");
    let first_changed = |_: &str, _: &str, _: &str| Some(edited_start.clone());
    assert_eq!(place(&made_at(10, Some(8)), &diff, &first_changed), inline(0, Side::New, 12, None));
}

#[test]
fn a_drift_that_cannot_be_told_is_not_comparable() {
    let none = |_: &str, _: &str, _: &str| None;
    assert_eq!(place(&made_at(10, None), &range(), &none), Placement::Outdated(Why::NotComparable));
}

#[test]
fn a_file_renamed_since_the_thread_was_made_is_found_by_the_drift_s_path() {
    let diff = range();
    let renamed = PathDrift::of_file(&index(&[F { status: 'R', path: "src/lib.rs", old: Some("src/old.rs"), hunks: "" }]).files[0]).expect("a drift");
    assert_eq!(renamed.path, "src/lib.rs");
    let asked = RefCell::new(Vec::new());
    let ask = |from: &str, to: &str, path: &str| {
        asked.borrow_mut().push((from.to_string(), to.to_string(), path.to_string()));
        Some(renamed.clone())
    };
    let t = thread(Some(position("src/old.rs", Side::New, Some(10), None, Some(&sha('a')), None)));
    assert_eq!(place(&t, &diff, &ask), inline(0, Side::New, 10, None));
    assert_eq!(asked.borrow()[0].2, "src/old.rs", "the path at the commit it was made at");
}

#[test]
fn a_file_renamed_within_the_range_is_found_by_its_new_path_and_by_its_old_one_on_the_old_side() {
    let diff = index(&[F { status: 'R', path: "src/new.rs", old: Some("src/old.rs"), hunks: RANGE }]);
    assert_eq!(place(&at_head("src/new.rs", 12), &diff, &never), inline(0, Side::New, 12, None));
    assert_eq!(place(&at_head("src/old.rs", 12), &diff, &never), Placement::Outdated(Why::FileNotInDiff), "the new side is named by the new path");

    let mut on_old = position("src/new.rs", Side::Old, Some(13), None, Some(&sha('2')), Some(&sha('1')));
    on_old.old_path = Some("src/old.rs".to_string());
    assert_eq!(place(&thread(Some(on_old)), &diff, &never), inline(0, Side::Old, 13, None));
    let mut by_new_name = position("src/new.rs", Side::Old, Some(13), None, Some(&sha('2')), Some(&sha('1')));
    by_new_name.old_path = None;
    assert_eq!(place(&thread(Some(by_new_name)), &diff, &never), Placement::Outdated(Why::FileNotInDiff), "no old path: the old side's file is the one that was called that at the base");
}

#[test]
fn an_old_side_thread_made_at_another_base_asks_about_the_base() {
    let diff = range();
    let asked = RefCell::new(Vec::new());
    let ask = |from: &str, to: &str, path: &str| {
        asked.borrow_mut().push((from.to_string(), to.to_string(), path.to_string()));
        Some(PathDrift::identity(path))
    };
    let mut p = position("src/lib.rs", Side::Old, Some(13), None, Some(&sha('9')), Some(&sha('c')));
    p.old_path = Some("src/lib.rs".to_string());
    assert_eq!(place(&thread(Some(p)), &diff, &ask), inline(0, Side::Old, 13, None));
    assert_eq!(asked.borrow()[0], (sha('c'), sha('1'), "src/lib.rs".to_string()), "the base it was made at to the range's base");
}

// ---- no line ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_thread_on_a_file_is_on_the_file_where_the_diff_has_it_and_on_the_request_where_it_has_no_position() {
    let diff = index(&[f("src/other.rs", "@@ -1,1 +1,1 @@\n-x\n+y\n"), F { status: 'R', path: "src/new.rs", old: Some("src/old.rs"), hunks: "@@ -1,1 +1,1 @@\n-x\n+y\n" }]);
    let file = |path: &str| thread(Some(position(path, Side::New, None, None, None, None)));
    assert_eq!(place(&file("src/other.rs"), &diff, &never), Placement::File(0));
    assert_eq!(place(&file("src/new.rs"), &diff, &never), Placement::File(1));
    assert_eq!(place(&file("src/old.rs"), &diff, &never), Placement::File(1), "by the name it had before");
    assert_eq!(place(&file("src/none.rs"), &diff, &never), Placement::Outdated(Why::FileNotInDiff));
    assert_eq!(place(&thread(None), &diff, &never), Placement::General);
}

#[test]
fn place_all_is_place_for_each_in_order() {
    let threads = vec![at_head("src/lib.rs", 12), thread(None), at_head("src/lib.rs", 99)];
    assert_eq!(place_all(&threads, &range(), &never), [inline(0, Side::New, 12, None), Placement::General, Placement::Outdated(Why::LineNotInDiff)]);
}

// ---- PathDrift ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_file_with_no_hunks_has_every_line_where_it_was() {
    let drift = PathDrift::identity("a.rs");
    assert_eq!((drift.path.as_str(), drift.map(1), drift.map(500)), ("a.rs", Some(1), Some(500)));
}

#[test]
fn context_lines_stay_removed_lines_go_and_the_ones_outside_the_hunks_stay_or_shift() {
    let drift = drift_of("@@ -5,3 +5,3 @@\n a\n-b\n+B\n c\n");
    assert_eq!([4, 5, 6, 7, 8].map(|n| drift.map(n)), [Some(4), Some(5), None, Some(7), Some(8)]);

    let longer = drift_of("@@ -5,2 +5,3 @@\n a\n+n\n b\n");
    assert_eq!([4, 5, 6, 7, 100].map(|n| longer.map(n)), [Some(4), Some(5), Some(7), Some(8), Some(101)]);
}

#[test]
fn a_pure_insertion_s_old_start_is_the_line_before_it() {
    let drift = drift_of("@@ -3,0 +4,2 @@\n+x\n+y\n");
    assert_eq!([1, 2, 3, 4, 5].map(|n| drift.map(n)), [Some(1), Some(2), Some(3), Some(6), Some(7)]);
    let at_top = drift_of("@@ -0,0 +1,1 @@\n+top\n");
    assert_eq!([1, 2].map(|n| at_top.map(n)), [Some(2), Some(3)]);
}

#[test]
fn a_pure_deletion_takes_its_lines_and_pulls_the_rest_up() {
    let drift = drift_of("@@ -7,2 +6,0 @@\n-p\n-q\n");
    assert_eq!([5, 6, 7, 8, 9, 10].map(|n| drift.map(n)), [Some(5), Some(6), None, None, Some(7), Some(8)]);
}

#[test]
fn hunks_add_up_in_order() {
    let drift = drift_of("@@ -0,0 +1,1 @@\n+top\n@@ -4,1 +4,0 @@\n-gone\n@@ -9,1 +9,2 @@\n x\n+more\n");
    assert_eq!([1, 3, 4, 5, 8, 9, 10].map(|n| drift.map(n)), [Some(2), Some(4), None, Some(5), Some(8), Some(9), Some(11)]);
}

#[test]
fn a_deleted_binary_or_retyped_file_has_no_drift_and_a_renamed_one_has_its_new_path() {
    let deleted = index(&[F { status: 'D', path: "gone.rs", old: None, hunks: "@@ -1,2 +0,0 @@\n-a\n-b\n" }]);
    assert_eq!(PathDrift::of_file(&deleted.files[0]), None);
    let binary = index(&[f("logo.png", "Binary files a/logo.png and b/logo.png differ\n")]);
    assert!(binary.files[0].binary);
    assert_eq!(PathDrift::of_file(&binary.files[0]), None);
    let mut retyped = index(&[f("link", "@@ -1,1 +1,1 @@\n-a\n+b\n")]).files.remove(0);
    retyped.typechange = true;
    assert_eq!(PathDrift::of_file(&retyped), None);
    let renamed = index(&[F { status: 'R', path: "new.rs", old: Some("old.rs"), hunks: "@@ -1,1 +1,2 @@\n a\n+b\n" }]);
    let drift = PathDrift::of_file(&renamed.files[0]).expect("a drift");
    assert_eq!((drift.path.as_str(), drift.map(1), drift.map(2)), ("new.rs", Some(1), Some(3)));
}

// ---- a real repository -------------------------------------------------------------------------------------------------------------

fn numbered(replace: &[(usize, &str)], top: Option<&str>) -> String {
    let mut lines: Vec<String> = (1..=10).map(|i| format!("line{i}")).collect();
    for (n, text) in replace {
        lines[n - 1] = text.to_string();
    }
    if let Some(top) = top {
        lines.insert(0, top.to_string());
    }
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn load(root: &std::path::Path, base: &str, head: &str) -> DiffIndex {
    diff::load(root, &base.to_string(), &head.to_string()).expect("the diff").1
}

#[test]
fn threads_made_at_a_middle_commit_are_placed_by_the_diffs_git_makes() {
    let repo = make_repo();
    let root = &repo.path;
    write(root, "a.txt", numbered(&[], None));
    let base = commit_all(root, "base");
    // The middle commit, where the threads were made: line 2 is edited.
    write(root, "a.txt", numbered(&[(2, "two")], None));
    let middle = commit_all(root, "middle");
    // The head: a line is inserted at the top, and line 8 is edited.
    write(root, "a.txt", numbered(&[(2, "two"), (8, "eight")], Some("new")));
    let head = commit_all(root, "head");
    let diff = load(root, &base, &head);

    let at = |sha: &str, line: u32| thread(Some(position("a.txt", Side::New, Some(line), None, Some(sha), None)));
    let threads = vec![
        // Unchanged since, moved down by the insertion.
        at(&middle, 4),
        // The same, inside the second hunk's context.
        at(&middle, 5),
        // The line the middle commit itself changed: unchanged since, now line 3.
        at(&middle, 2),
        // Edited by the head commit.
        at(&middle, 8),
        // Made at the head: the inserted line.
        at(&head, 1),
        // A commit this repository does not have, and an id that is not a full one.
        at("0123456789abcdef0123456789abcdef01234567", 4),
        at("0123456", 4),
        // A range.
        thread(Some(position("a.txt", Side::New, Some(5), Some(4), Some(&middle), None))),
    ];
    let placed = place_in_repo(root, &threads, &diff);
    assert_eq!(placed[0], inline(0, Side::New, 5, None));
    assert_eq!(placed[1], inline(0, Side::New, 6, None));
    assert_eq!(placed[2], inline(0, Side::New, 3, None));
    assert_eq!(placed[3], Placement::Outdated(Why::Changed));
    assert_eq!(placed[4], inline(0, Side::New, 1, None));
    assert_eq!(placed[5], Placement::Outdated(Why::NotComparable));
    assert_eq!(placed[6], Placement::Outdated(Why::NotComparable));
    assert_eq!(placed[7], inline(0, Side::New, 6, Some(5)));
}

#[test]
fn a_file_the_commits_between_did_not_touch_is_where_it_was_and_a_deleted_one_is_changed() {
    let repo = make_repo();
    let root = &repo.path;
    write(root, "a.txt", numbered(&[], None));
    write(root, "b.txt", numbered(&[], None));
    let base = commit_all(root, "base");
    write(root, "a.txt", numbered(&[(4, "four")], None));
    write(root, "b.txt", numbered(&[(4, "four")], None));
    let middle = commit_all(root, "middle");
    // `a.txt` is not touched after the middle commit; `b.txt` is deleted.
    git(root, &["rm", "-q", "b.txt"]);
    write(root, "c.txt", "c\n");
    let head = commit_all(root, "head");
    let diff = load(root, &base, &head);
    assert_eq!(diff.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.txt", "b.txt", "c.txt"]);

    let at = |path: &str, line: u32| thread(Some(position(path, Side::New, Some(line), None, Some(&middle), None)));
    let placed = place_in_repo(root, &[at("a.txt", 5), at("b.txt", 5)], &diff);
    assert_eq!(placed[0], inline(0, Side::New, 5, None));
    assert_eq!(placed[1], Placement::Outdated(Why::Changed));
}

#[test]
fn at_most_most_pairs_pairs_of_commits_are_compared_and_a_pair_is_compared_once() {
    let repo = make_repo();
    let root = &repo.path;
    write(root, "a.txt", numbered(&[], None));
    let base = commit_all(root, "base");
    // A chain of commits, each a different one the threads were made at; the first changes line 4 so that line 5 is in the range's diff.
    let mut commits = Vec::new();
    for i in 0..MOST_PAIRS + 2 {
        write(root, "a.txt", numbered(&[(4, "four")], None));
        write(root, "b.txt", format!("{i}\n"));
        commits.push(commit_all(root, &format!("step {i}")));
    }
    let head = commits.last().expect("a head").clone();
    let diff = load(root, &base, &head);

    let at = |sha: &str| thread(Some(position("a.txt", Side::New, Some(5), None, Some(sha), None)));
    // One thread for each of the first MOST_PAIRS + 1 commits, then another at the first commit again.
    let mut threads: Vec<Thread> = commits[..=MOST_PAIRS].iter().map(|c| at(c)).collect();
    threads.push(at(&commits[0]));
    let placed = place_in_repo(root, &threads, &diff);
    for (i, p) in placed.iter().enumerate().take(MOST_PAIRS) {
        assert_eq!(*p, inline(0, Side::New, 5, None), "pair {i}");
    }
    assert_eq!(placed[MOST_PAIRS], Placement::Outdated(Why::NotComparable), "the pair past the cap");
    assert_eq!(placed[MOST_PAIRS + 1], inline(0, Side::New, 5, None), "a pair already compared is not counted again");
}
