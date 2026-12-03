//! `for_space`: the committed work of a space's worktree, `merge-base(upstream, HEAD)..HEAD`.
use crate::common;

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
fn a_repository_without_commits_and_a_plain_directory_are_errors() {
    let empty = make_repo();
    assert!(for_space(&empty.path).expect_err("no commits").message().contains("no commits"));
    let plain = temp_dir();
    assert!(for_space(&plain.path).expect_err("not a repository").message().contains("not inside a git repository"));
    assert!(for_space(&plain.path.join("missing")).is_err());
}
