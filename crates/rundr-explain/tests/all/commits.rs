//! The commit list of a change, without git: the parser of `git log --numstat` output and the change of one commit.
use crate::common;

use common::hunks::sha;
use rundr_explain::change::EMPTY_TREE;
use rundr_explain::commits::{CommitInfo, PICKER_MAX, change_of, parse_log};
use rundr_explain::model::{Commit, Forge, ResolvedChange};

/// One record as `git log --format=%x1e%H%x1f%P%x1f%ct%x1f%s --numstat` prints it: the header line, a blank line, the numstat lines.
fn record(sha: &str, parents: &[&str], time: i64, subject: &str, stats: &[&str]) -> String {
    let stats: String = stats.iter().map(|s| format!("{s}\n")).collect();
    format!("\x1e{sha}\x1f{}\x1f{time}\x1f{subject}\n\n{stats}", parents.join(" "))
}

#[test]
fn reads_sha_first_parent_time_subject_and_the_sums_of_the_numstat_lines() {
    let text = record(&sha('b'), &[&sha('a')], 1_700_000_200, "Second", &["3\t1\tsrc/a.rs", "10\t0\tsrc/b.rs"])
        + &record(&sha('a'), &[&sha('9')], 1_700_000_100, "First", &["1\t1\tREADME.md"]);
    let commits = parse_log(&text, 10);
    assert_eq!(
        commits,
        vec![
            CommitInfo { sha: sha('b'), parent: Some(sha('a')), merge: false, subject: "Second".into(), time: 1_700_000_200, additions: 13, deletions: 1 },
            CommitInfo { sha: sha('a'), parent: Some(sha('9')), merge: false, subject: "First".into(), time: 1_700_000_100, additions: 1, deletions: 1 },
        ],
        "newest first, as given"
    );
}

#[test]
fn a_merge_has_its_first_parent_and_is_counted_as_the_numstat_says() {
    // `--diff-merges=first-parent` prints the merge's numstat against its first parent.
    let text = record(&sha('c'), &[&sha('a'), &sha('b')], 5, "Merge branch 'feature'", &["4\t0\tfeat.txt", "1\t0\tmore.txt"]);
    let commits = parse_log(&text, 10);
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].parent, Some(sha('a')));
    assert!(commits[0].merge);
    assert_eq!((commits[0].additions, commits[0].deletions), (5, 0));
}

#[test]
fn a_root_commit_has_no_parent_and_is_not_a_merge() {
    let text = record(&sha('a'), &[], 1, "Initial commit", &["2\t0\ta.txt"]);
    let commits = parse_log(&text, 10);
    assert_eq!(commits[0].parent, None);
    assert!(!commits[0].merge);
    assert_eq!(commits[0].additions, 2);
}

#[test]
fn a_binary_file_adds_nothing_and_a_commit_with_no_files_is_zero() {
    let text = record(&sha('b'), &[&sha('a')], 2, "Logo", &["-\t-\tlogo.png", "2\t5\tnotes.txt"])
        + &record(&sha('a'), &[&sha('9')], 1, "Empty", &[]);
    let commits = parse_log(&text, 10);
    assert_eq!((commits[0].additions, commits[0].deletions), (2, 5));
    assert_eq!((commits[1].additions, commits[1].deletions), (0, 0));
}

#[test]
fn renames_and_paths_with_tabs_are_numstat_lines_like_any_other() {
    let text = record(&sha('a'), &[&sha('9')], 1, "Move", &["1\t2\tsrc/{old => new}/mod.rs", "0\t0\told.txt => new.txt", "7\t0\tdir/with\ttab.txt"]);
    let commits = parse_log(&text, 10);
    assert_eq!((commits[0].additions, commits[0].deletions), (8, 2));
}

#[test]
fn subjects_keep_odd_characters_whole() {
    let subjects = [
        "Fix: \"quotes\" and 'apostrophes' | pipes",
        "Zażółć gęślą jaźń 🚀 日本語",
        "  leading and trailing spaces  ",
        "tab\tinside",
        "",
        "unit\u{1f}separator inside",
        "record\u{1e}separator inside",
        "back\\slash %s %H",
    ];
    let text: String = subjects.iter().enumerate().map(|(i, s)| record(&sha('a'), &[&sha('9')], i as i64, s, &["1\t0\tf"])).collect();
    let commits = parse_log(&text, 20);
    assert_eq!(commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), subjects);
    assert_eq!(commits.iter().map(|c| c.time).collect::<Vec<_>>(), (0..subjects.len() as i64).collect::<Vec<_>>());
    assert!(commits.iter().all(|c| c.additions == 1), "the numstat line of each record stays with it");
}

#[test]
fn stops_at_the_cap_and_keeps_the_newest() {
    let text: String = (0..150).map(|i| record(&format!("{i:040x}"), &[&format!("{:040x}", i + 1)], 1000 - i, &format!("commit {i}"), &["1\t1\tf"])).collect();
    let commits = parse_log(&text, PICKER_MAX);
    assert_eq!(commits.len(), 100);
    assert_eq!(commits[0].subject, "commit 0");
    assert_eq!(commits[99].subject, "commit 99");
    assert_eq!(parse_log(&text, 0), vec![]);
    assert_eq!(parse_log(&text, 3).len(), 3);
    assert_eq!(parse_log(&text, 1000).len(), 150);
}

#[test]
fn skips_what_is_not_a_record() {
    assert_eq!(parse_log("", 10), vec![]);
    assert_eq!(parse_log("warning: something\n", 10), vec![]);
    let text = format!("noise\n{}\x1enot a sha\x1f\x1f1\x1fx\n", record(&sha('a'), &[], 1, "kept", &[]));
    let commits = parse_log(&text, 10);
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, "kept");
}

fn range() -> ResolvedChange {
    ResolvedChange {
        repo_root: "/repo".into(),
        repo_key: "repo-12345678".into(),
        base: sha('1'),
        head: sha('2'),
        title: "The whole change".into(),
        description: "Why.".into(),
        commits: vec![],
        pr: Some(7),
        forge: Some(Forge::Github),
        label: "repo #7".into(),
        against: Some("origin/main".into()),
        branch: None,
        worktree: false,
    }
}

fn info(parents: &[&str]) -> CommitInfo {
    CommitInfo {
        sha: sha('c'),
        parent: parents.first().map(|p| p.to_string()),
        merge: parents.len() > 1,
        subject: "Do the thing".into(),
        time: 9,
        additions: 4,
        deletions: 2,
    }
}

#[test]
fn the_change_of_a_commit_is_its_diff_against_its_first_parent() {
    let change = change_of(&range(), &info(&[&sha('a'), &sha('b')]));
    assert_eq!(
        change,
        ResolvedChange {
            repo_root: "/repo".into(),
            repo_key: "repo-12345678".into(),
            base: sha('a'),
            head: sha('c'),
            title: "Do the thing".into(),
            description: String::new(),
            commits: vec![Commit { sha: sha('c'), subject: "Do the thing".into(), body: String::new() }],
            pr: None,
            forge: None,
            label: "repo #7".into(),
            against: None,
            branch: None,
            worktree: false,
        }
    );
}

#[test]
fn the_change_of_a_root_commit_is_against_the_empty_tree() {
    let change = change_of(&range(), &info(&[]));
    assert_eq!(change.base, EMPTY_TREE);
    assert_eq!(change.head, sha('c'));
}
