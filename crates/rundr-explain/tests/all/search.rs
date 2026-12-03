//! Port of `tests/unit/core/search.test.ts`.
use crate::common;

use std::sync::Arc;

use common::{Temp, commit_all, lines, make_repo, write};
use rundr_explain::git::GitErrorCode;
use rundr_explain::find::{GrepMatch, GrepOptions, GrepResult, grep};
use rundr_explain::search::{FileContent, SearchError, list_files, read_at};

struct Fixture {
    repo: Temp,
    base: String,
    head: String,
}

fn fixture() -> Fixture {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "src/a.ts", "const Alpha = 1;\nalpha beta\ncall(x.y)\n");
    write(r, "dir/we:ird.txt", "needle here\n");
    write(r, "removed.txt", "only at base\n");
    write(r, "bin.dat", [1u8, 2, 0, 3, 0, 110, 101, 101, 100, 108, 101]);
    write(r, "many.txt", lines("zqx", 50));
    write(r, "big.txt", "0123456789abcde\n".repeat(160_000));
    let base = commit_all(r, "base");
    std::fs::remove_file(r.join("removed.txt")).expect("remove");
    write(r, "src/b.ts", "export const b = 2;\n");
    let head = commit_all(r, "head");
    // In the working tree only: nothing below may ever find it.
    write(r, "untracked.txt", "needle in the working tree\n");
    Fixture { repo, base, head }
}

fn opts(regex: bool, ignore_case: bool) -> GrepOptions {
    GrepOptions { regex, ignore_case, ..GrepOptions::default() }
}

fn m(path: &str, line: u32, col: u32, text: &str) -> GrepMatch {
    GrepMatch { path: path.into(), line, col, text: text.into(), ..Default::default() }
}

#[test]
fn list_files_lists_every_file_at_the_commit_changed_or_not() {
    let f = fixture();
    let mut head: Vec<String> = list_files(&f.repo.path, &f.head).expect("list").to_vec();
    head.sort();
    assert_eq!(head, ["big.txt", "bin.dat", "dir/we:ird.txt", "many.txt", "src/a.ts", "src/b.ts"]);
    assert!(list_files(&f.repo.path, &f.base).expect("list").contains(&"removed.txt".to_string()));
    assert!(!list_files(&f.repo.path, &f.head).expect("list").contains(&"untracked.txt".to_string()));
}

#[test]
fn list_files_caches_per_repository_and_commit() {
    let f = fixture();
    let first = list_files(&f.repo.path, &f.head).expect("list");
    assert!(Arc::ptr_eq(&first, &list_files(&f.repo.path, &f.head).expect("list")));
    assert!(!Arc::ptr_eq(&first, &list_files(&f.repo.path, &f.base).expect("list")));
}

#[test]
fn list_files_takes_a_full_commit_id_only() {
    let f = fixture();
    assert!(list_files(&f.repo.path, &"HEAD".to_string()).is_err());
    assert!(list_files(&f.repo.path, &"--name-status".to_string()).is_err());
}

#[test]
fn read_at_reads_a_file_at_head_including_a_path_with_a_colon() {
    let f = fixture();
    let got = read_at(&f.repo.path, &f.head, "src/b.ts").expect("read");
    assert_eq!(got, FileContent { text: "export const b = 2;\n".into(), binary: false, truncated: false });
    assert_eq!(read_at(&f.repo.path, &f.head, "dir/we:ird.txt").expect("read").text, "needle here\n");
}

#[test]
fn read_at_reads_a_deleted_file_at_base_and_refuses_it_at_head() {
    let f = fixture();
    assert_eq!(read_at(&f.repo.path, &f.base, "removed.txt").expect("read").text, "only at base\n");
    assert!(matches!(read_at(&f.repo.path, &f.head, "removed.txt"), Err(SearchError::NotAFile(_))));
}

#[test]
fn read_at_refuses_paths_that_are_not_files_of_the_tree() {
    let f = fixture();
    for path in ["../outside.txt", "src/../src/a.ts", "/etc/passwd", "untracked.txt", "src", ""] {
        assert!(read_at(&f.repo.path, &f.head, path).is_err(), "{path:?}");
    }
}

#[test]
fn read_at_refuses_a_revision_that_is_not_a_full_commit_id() {
    let f = fixture();
    assert!(read_at(&f.repo.path, &"HEAD".to_string(), "src/a.ts").is_err());
}

#[test]
fn read_at_reports_a_binary_file_without_its_bytes() {
    let f = fixture();
    assert_eq!(read_at(&f.repo.path, &f.head, "bin.dat").expect("read"), FileContent { text: String::new(), binary: true, truncated: false });
}

#[test]
fn read_at_cuts_a_large_file_at_2_mb_and_says_so() {
    let f = fixture();
    let big = read_at(&f.repo.path, &f.head, "big.txt").expect("read");
    assert!(big.truncated && !big.binary);
    assert_eq!(big.text.len(), 2 * 1024 * 1024);
}

#[test]
fn grep_finds_a_fixed_string_with_line_and_column_in_a_path_that_contains_a_colon() {
    let f = fixture();
    let got = grep(&f.repo.path, &f.head, "needle", opts(false, false)).expect("grep");
    assert_eq!(got, GrepResult { matches: vec![m("dir/we:ird.txt", 1, 1, "needle here")], truncated: false });
}

#[test]
fn grep_takes_a_fixed_string_literally() {
    let f = fixture();
    let fixed = grep(&f.repo.path, &f.head, "call(x.y", opts(false, false)).expect("grep");
    assert_eq!(fixed.matches, vec![m("src/a.ts", 3, 1, "call(x.y)")]);
    assert_eq!(grep(&f.repo.path, &f.head, "x.y", opts(false, false)).expect("grep").matches.len(), 1);
    assert!(grep(&f.repo.path, &f.head, "x?y", opts(false, false)).expect("grep").matches.is_empty());
}

#[test]
fn grep_matches_an_extended_regular_expression() {
    let f = fixture();
    let got = grep(&f.repo.path, &f.head, "Al+pha|b = [0-9]+;$", opts(true, false)).expect("grep");
    let shape: Vec<(&str, u32, u32)> = got.matches.iter().map(|x| (x.path.as_str(), x.line, x.col)).collect();
    assert_eq!(shape, [("src/a.ts", 1, 7), ("src/b.ts", 1, 14)]);
}

#[test]
fn grep_fails_with_gits_message_for_a_pattern_that_is_not_a_regular_expression() {
    let f = fixture();
    match grep(&f.repo.path, &f.head, "(", opts(true, false)) {
        Err(SearchError::Git(e)) => assert!(matches!(e.code, GitErrorCode::Exit(_)), "{e}"),
        other => panic!("expected a git error, got {other:?}"),
    }
}

#[test]
fn grep_is_case_sensitive_unless_told_otherwise() {
    let f = fixture();
    let exact = grep(&f.repo.path, &f.head, "alpha", opts(false, false)).expect("grep");
    assert_eq!(exact.matches.iter().map(|x| (x.line, x.col)).collect::<Vec<_>>(), [(2, 1)]);
    let loose = grep(&f.repo.path, &f.head, "ALPHA", opts(false, true)).expect("grep");
    assert_eq!(loose.matches.iter().map(|x| (x.line, x.col)).collect::<Vec<_>>(), [(1, 7), (2, 1)]);
}

#[test]
fn grep_stops_at_the_cap_and_flags_the_result_as_truncated() {
    let f = fixture();
    let capped = grep(&f.repo.path, &f.head, "zqx", GrepOptions { max: 10, ..opts(false, false) }).expect("grep");
    assert!(capped.truncated);
    assert_eq!(capped.matches.len(), 10);
    assert_eq!(capped.matches[9], m("many.txt", 10, 1, "zqx 10"));
}

#[test]
fn grep_is_not_truncated_when_the_matches_fit_exactly() {
    let f = fixture();
    let all = grep(&f.repo.path, &f.head, "zqx", GrepOptions { max: 50, ..opts(false, false) }).expect("grep");
    assert!(!all.truncated);
    assert_eq!(all.matches.len(), 50);
    let one_short = grep(&f.repo.path, &f.head, "zqx", GrepOptions { max: 49, ..opts(false, false) }).expect("grep");
    assert!(one_short.truncated);
    assert_eq!(one_short.matches.len(), 49);
}

#[test]
fn grep_returns_nothing_for_no_match_an_empty_query_and_never_reads_the_working_tree() {
    let f = fixture();
    assert_eq!(grep(&f.repo.path, &f.head, "no-such-text-anywhere", opts(false, false)).expect("grep"), GrepResult::default());
    assert_eq!(grep(&f.repo.path, &f.head, "", opts(false, false)).expect("grep"), GrepResult::default());
    let needle = grep(&f.repo.path, &f.head, "needle", opts(false, false)).expect("grep");
    assert_eq!(needle.matches.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["dir/we:ird.txt"]);
}

#[test]
fn grep_takes_a_query_that_starts_with_a_dash_as_text_not_as_an_option() {
    let f = fixture();
    assert_eq!(grep(&f.repo.path, &f.head, "--untracked", opts(false, false)).expect("grep"), GrepResult::default());
}

#[test]
fn grep_cuts_a_long_line_at_400_characters() {
    let repo = make_repo();
    write(&repo.path, "long.txt", format!("needle{}\n", "é".repeat(500)));
    let head = commit_all(&repo.path, "long");
    let got = grep(&repo.path, &head, "needle", opts(false, false)).expect("grep");
    let text = &got.matches[0].text;
    assert_eq!(text.chars().count(), 401);
    assert!(text.ends_with('…'));
}

#[test]
fn a_typed_query_is_a_fixed_string_unless_it_starts_with_re_and_smart_case_follows_its_capitals() {
    use rundr_explain::find::parse_query;
    let parsed = |q: &str| parse_query(q).map(|(p, o)| (p, o.regex, o.ignore_case));
    assert_eq!(parsed("needle"), Some(("needle".into(), false, true)), "no capital: case is ignored");
    assert_eq!(parsed("Needle"), Some(("Needle".into(), false, false)), "a capital: exact");
    assert_eq!(parsed("re:fo+"), Some(("fo+".into(), true, true)));
    assert_eq!(parsed("re: fo+"), Some(("fo+".into(), true, true)), "spaces after the prefix are not the pattern's");
    assert_eq!(parsed("re:Fo+"), Some(("Fo+".into(), true, false)));
    assert_eq!(parsed("re:\\S+\\d"), Some(("\\S+\\d".into(), true, true)), "a letter after a backslash is an escape, not a capital");
    assert_eq!(parsed("\\S"), Some(("\\S".into(), false, false)), "in a fixed string a backslash is a character, and S a capital");
    assert_eq!(parsed("re:"), None);
    assert_eq!(parsed("   "), None);
    assert_eq!(parsed(""), None);
    assert_eq!(parsed("a re:b"), Some(("a re:b".into(), false, true)), "the prefix is only a prefix");
    assert_eq!(parsed("fn  main\n"), Some(("fn  main".into(), false, true)), "inner spaces are kept, a line break is not");
}
