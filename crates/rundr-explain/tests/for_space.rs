//! `for_space`: the committed work of a space's worktree, `merge-base(upstream, HEAD)..HEAD`.
mod common;

use std::path::Path;

use common::{Temp, commit_all, git, make_repo, temp_dir, write};
use rundr_explain::change::for_space;

/// An "origin" repository with two commits on main, and a clone of it named `work`.
struct Space {
    _origin: Temp,
    parent: Temp,
    c2: String,
}

impl Space {
    fn new() -> Space {
        let origin = make_repo();
        write(&origin.path, "a.txt", "one\n");
        commit_all(&origin.path, "first");
        write(&origin.path, "a.txt", "one\ntwo\n");
        write(&origin.path, "sub/dir/keep.txt", "keep\n");
        let c2 = commit_all(&origin.path, "second");
        let parent = temp_dir();
        git(&parent.path, &["clone", "-q", origin.path.to_str().expect("utf8"), "work"]);
        Space { _origin: origin, parent, c2 }
    }

    fn work(&self) -> std::path::PathBuf {
        self.parent.path.join("work")
    }
}

fn commit_file(repo: &Path, name: &str, subject: &str) -> String {
    write(repo, name, format!("{subject}\n"));
    commit_all(repo, subject)
}

fn subjects(c: &rundr_explain::model::ResolvedChange) -> Vec<&str> {
    c.commits.iter().map(|x| x.subject.as_str()).collect()
}

#[test]
fn a_pushed_branch_is_compared_with_the_default_branch_not_with_its_own_remote_copy() {
    let s = Space::new();
    let w = s.work();
    git(&w, &["checkout", "-q", "-b", "feat"]);
    commit_file(&w, "f1.txt", "feature one");
    git(&w, &["push", "-q", "-u", "origin", "feat"]);
    commit_file(&w, "f2.txt", "feature two");
    let head = commit_file(&w, "f3.txt", "feature three");

    let c = for_space(&w).expect("for_space");
    assert_eq!(c.base, s.c2, "the merge base with origin/main, not the pushed commit");
    assert_eq!(c.head, head);
    assert_eq!(subjects(&c), ["feature one", "feature two", "feature three"]);
    let count: usize = git(&w, &["rev-list", "--count", "origin/main..HEAD"]).parse().expect("count");
    assert_eq!(c.commits.len(), count, "the commit count is what `git rev-list --count <target>..HEAD` says");
    assert_eq!(c.label, "work feat");
    assert_eq!(c.title, "feature one");
    assert_eq!(c.against.as_deref(), Some("origin/main"));
    assert_eq!((c.pr, c.forge), (None, None));
    assert_eq!(c.repo_root, w.to_str().expect("utf8"));
}

#[test]
fn main_tracking_origin_main_diffs_its_unpushed_commits() {
    let s = Space::new();
    let w = s.work();
    commit_file(&w, "m1.txt", "local main");
    let c = for_space(&w).expect("for_space");
    assert_eq!(c.base, s.c2);
    assert_eq!(subjects(&c), ["local main"]);
    assert_eq!(c.label, "work main");
}

#[test]
fn nothing_ahead_is_an_empty_change_not_an_error() {
    let s = Space::new();
    let c = for_space(&s.work()).expect("for_space");
    assert_eq!((c.base.as_str(), c.head.as_str()), (s.c2.as_str(), s.c2.as_str()));
    assert!(c.commits.is_empty());
    assert_eq!(c.title, c.label);
}

#[test]
fn a_branch_without_an_upstream_compares_against_origin_head_then_origin_main_then_main() {
    let s = Space::new();
    let w = s.work();
    // main is one local commit ahead of origin/main; the topic branch starts there and has no upstream.
    let m1 = commit_file(&w, "m1.txt", "local main");
    git(&w, &["checkout", "-q", "-b", "topic"]);
    commit_file(&w, "t1.txt", "topic one");
    assert!(common::try_git(&w, &["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err());

    // origin/HEAD
    let c = for_space(&w).expect("origin/HEAD");
    assert_eq!(c.base, s.c2);
    assert_eq!(subjects(&c), ["local main", "topic one"]);
    assert_eq!(c.label, "work topic");

    // origin/main, once origin/HEAD is gone
    git(&w, &["remote", "set-head", "origin", "-d"]);
    assert!(common::try_git(&w, &["rev-parse", "--verify", "--quiet", "refs/remotes/origin/HEAD"]).is_err());
    assert_eq!(for_space(&w).expect("origin/main").base, s.c2);

    // main, once there is no origin at all
    git(&w, &["remote", "remove", "origin"]);
    let c = for_space(&w).expect("main");
    assert_eq!(c.base, m1);
    assert_eq!(subjects(&c), ["topic one"]);
}

#[test]
fn a_detached_head_is_labelled_with_its_short_id() {
    let s = Space::new();
    let w = s.work();
    commit_file(&w, "m1.txt", "local main");
    git(&w, &["checkout", "-q", "--detach"]);
    let head = commit_file(&w, "d1.txt", "detached work");
    let c = for_space(&w).expect("for_space");
    assert_eq!(c.base, s.c2);
    assert_eq!(c.head, head);
    assert_eq!(subjects(&c), ["local main", "detached work"]);
    assert_eq!(c.label, format!("work {}", &head[..7]));
}

#[test]
fn a_subdirectory_of_the_worktree_gives_the_same_change_as_its_root() {
    let s = Space::new();
    let w = s.work();
    commit_file(&w, "m1.txt", "local main");
    let sub = w.join("sub/dir");
    assert!(sub.is_dir());
    let from_sub = for_space(&sub).expect("from sub");
    let from_root = for_space(&w).expect("from root");
    assert_eq!(from_sub, from_root);
    assert_eq!(from_sub.repo_root, w.to_str().expect("utf8"));
}

#[test]
fn a_linked_worktree_shares_its_repo_key_with_the_main_checkout() {
    let s = Space::new();
    let w = s.work();
    let linked = s.parent.path.join("linked");
    git(&w, &["worktree", "add", "-q", "-b", "wtbranch", linked.to_str().expect("utf8")]);
    commit_file(&linked, "wt.txt", "worktree work");

    let in_linked = for_space(&linked).expect("linked");
    let in_main = for_space(&w).expect("main");
    assert_eq!(in_linked.repo_key, in_main.repo_key);
    assert_eq!(in_linked.repo_root, linked.to_str().expect("utf8"));
    assert_eq!(in_main.repo_root, w.to_str().expect("utf8"));
    assert_eq!(in_linked.label, "work wtbranch", "named after the main checkout's repository, not the worktree folder");
    assert_eq!(in_linked.base, s.c2);
    assert_eq!(subjects(&in_linked), ["worktree work"]);
}

#[test]
fn a_repository_with_nothing_to_compare_against_is_an_error() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "only");
    git(&repo.path, &["branch", "-m", "topic"]);
    let err = for_space(&repo.path).expect_err("no upstream, no origin, no main");
    assert!(err.message().contains("to compare against"), "{err}");
}

#[test]
fn a_repository_without_commits_and_a_plain_directory_are_errors() {
    let empty = make_repo();
    assert!(for_space(&empty.path).expect_err("no commits").message().contains("no commits"));
    let plain = temp_dir();
    assert!(for_space(&plain.path).expect_err("not a repository").message().contains("not inside a git repository"));
    assert!(for_space(&plain.path.join("missing")).is_err());
}
