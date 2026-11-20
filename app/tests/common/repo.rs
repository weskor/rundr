//! A real throwaway git worktree for the tests that need the app's loader and the generator to read a repository: a linked worktree on a
//! branch three commits ahead of `origin/main`, in a temp folder, with no network (the origin is a bare repository beside it).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn numbered(n: u32) -> String {
    (1..=n).map(|i| format!("fn line_{i}() {{}}\n")).collect()
}

/// `(root, worktree)`: the worktree is `root/wt`, on branch `feature` tracking `origin/main`, three commits ahead (`a.rs` changed in two
/// places, `b.rs` added and then extended).
pub fn worktree(name: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("rundr-test-repo-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (origin, main, wt) = (root.join("origin.git"), root.join("main"), root.join("wt"));
    git(&root, &["init", "--bare", "-b", "main", origin.to_str().unwrap()]);
    git(&root, &["clone", origin.to_str().unwrap(), main.to_str().unwrap()]);
    std::fs::write(main.join("a.rs"), numbered(120)).unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-m", "start"]);
    git(&main, &["push", "origin", "HEAD:main"]);
    git(&main, &["fetch", "origin"]);
    git(&main, &["worktree", "add", "--track", "-b", "feature", wt.to_str().unwrap(), "origin/main"]);
    let a = numbered(120);
    std::fs::write(wt.join("a.rs"), a.replace("line_10()", "line_ten()")).unwrap();
    git(&wt, &["commit", "-am", "one"]);
    std::fs::write(wt.join("a.rs"), a.replace("line_10()", "line_ten()").replace("line_90()", "line_ninety()")).unwrap();
    std::fs::write(wt.join("b.rs"), "fn b() {}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "two"]);
    std::fs::write(wt.join("b.rs"), "fn b() {}\nfn c() {}\n").unwrap();
    git(&wt, &["commit", "-am", "three"]);
    (root, wt)
}

/// `sha256sum` of `path`, or `None` when there is no such file.
pub fn sha256(path: &Path) -> Option<String> {
    let out = std::process::Command::new("sha256sum").arg(path).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).split_whitespace().next()?.to_owned())
}
