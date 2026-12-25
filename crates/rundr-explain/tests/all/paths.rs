//! Where a session lives.
use crate::common;

use std::path::Path;

use common::{commit_all, make_repo, write};
use rundr_explain::paths::session_dir_in;
use rundr_git::model::ResolvedChange;
use rundr_git::worktree;

fn range_of(repo: &Path, head: &str) -> ResolvedChange {
    ResolvedChange {
        repo_root: repo.to_string_lossy().into_owned(),
        repo_key: "repo-0123456789abcdef".into(),
        base: head.into(),
        head: head.into(),
        title: "t".into(),
        description: String::new(),
        commits: Vec::new(),
        pr: None,
        forge: None,
        label: "repo main".into(),
        against: None,
        branch: Some("main".into()),
        worktree: false,
    }
}

#[test]
fn the_session_of_the_uncommitted_changes_is_the_head_and_the_word_worktree_and_no_pair_of_commits_can_be_it() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "a\n");
    let head = commit_all(&repo.path, "base");
    let change = worktree::change_of(&range_of(&repo.path, &head), &head);
    assert!(change.worktree && change.base == head && change.head == head);
    let home = common::temp_dir();
    let dir = session_dir_in(&home.path, &change).expect("dir");
    assert_eq!(dir, home.path.join("sessions").join("repo-0123456789abcdef").join(format!("{}..worktree", &head[..12])));
    let empty_range = ResolvedChange { worktree: false, ..change.clone() };
    assert_ne!(session_dir_in(&home.path, &empty_range).expect("dir"), dir, "a range that is empty is not the working tree");
    let text = serde_json::to_string(&empty_range).expect("json");
    assert!(!text.contains("worktree"), "every other session is written as it was");
}
