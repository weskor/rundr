//! `change::target_facts`: where HEAD is, what it merges into, how far behind it is and whether tracked files differ, from the repository alone (no fetch, no network).
use crate::common;

use common::{commit_all, git, make_repo, write};
use rundr_explain::change::target_facts;

#[test]
fn a_branch_behind_its_default_branch_and_with_a_changed_file() {
    let repo = make_repo();
    let p = &repo.path;
    git(p, &["checkout", "-q", "-b", "main"]);
    write(p, "a.txt", "one\n");
    let base = commit_all(p, "base");
    git(p, &["checkout", "-q", "-b", "feat"]);
    write(p, "b.txt", "feature\n");
    let head = commit_all(p, "feature");
    git(p, &["checkout", "-q", "main"]);
    write(p, "c.txt", "later\n");
    commit_all(p, "later 1");
    write(p, "d.txt", "later\n");
    let main = commit_all(p, "later 2");
    git(p, &["checkout", "-q", "feat"]);

    let facts = target_facts(p).expect("facts");
    assert_eq!(facts.head, head);
    assert_eq!(facts.branch, "feat");
    assert_eq!(facts.target.as_deref(), Some("main"));
    assert_eq!(facts.target_sha.as_deref(), Some(main.as_str()));
    assert_eq!(facts.behind, Some(2));
    assert_eq!(facts.dirty, 0);
    assert_ne!(base, head);

    write(p, "b.txt", "changed\n");
    write(p, "untracked.txt", "not counted\n");
    assert_eq!(target_facts(p).expect("facts").dirty, 1, "tracked changes only");
}

#[test]
fn the_default_branch_with_no_upstream_has_no_target() {
    let repo = make_repo();
    let p = &repo.path;
    git(p, &["checkout", "-q", "-b", "main"]);
    write(p, "a.txt", "one\n");
    commit_all(p, "base");
    let facts = target_facts(p).expect("facts");
    assert_eq!(facts.target, None);
    assert_eq!(facts.behind, None);
}

#[test]
fn a_folder_with_no_commit_says_so() {
    let repo = make_repo();
    let err = target_facts(&repo.path).expect_err("no commits");
    assert!(err.to_string().contains("no commits"), "{err}");
}
