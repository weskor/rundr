//! What `for_space` compares a worktree against (`merge-base(target, HEAD)..HEAD`), on throwaway repositories with a bare remote: the
//! target is the branch the work will merge into, never the branch's own remote copy.
use crate::common;

use std::path::{Path, PathBuf};

use common::{Temp, commit_all, git, temp_dir, try_git, write};
use rundr_explain::change::{commits_ahead, for_space};
use rundr_explain::model::ResolvedChange;

/// A work repository on `default`, one commit, pushed to a bare remote that is named `remote` and has its HEAD set.
struct Repos {
    tmp: Temp,
    work: PathBuf,
    c1: String,
}

impl Repos {
    fn new(default: &str, remote: &str) -> Repos {
        let tmp = temp_dir();
        let bare = tmp.path.join("remote.git");
        let work = tmp.path.join("work");
        std::fs::create_dir_all(&work).expect("work dir");
        git(&tmp.path, &["init", "-q", "--bare", "--initial-branch", default, bare.to_str().expect("utf8")]);
        git(&work, &["init", "-q", "--initial-branch", default]);
        write(&work, "a.txt", "one\n");
        let c1 = commit_all(&work, "first");
        git(&work, &["remote", "add", remote, bare.to_str().expect("utf8")]);
        git(&work, &["push", "-q", "-u", remote, default]);
        git(&work, &["remote", "set-head", remote, default]);
        Repos { tmp, work, c1 }
    }

    /// Another bare remote called `name`, with the work repository's current branch pushed to `branch` there and its HEAD set.
    fn add_remote(&self, name: &str, branch: &str) {
        let bare = self.tmp.path.join(format!("{name}.git"));
        git(&self.tmp.path, &["init", "-q", "--bare", "--initial-branch", branch, bare.to_str().expect("utf8")]);
        git(&self.work, &["remote", "add", name, bare.to_str().expect("utf8")]);
        git(&self.work, &["push", "-q", name, &format!("HEAD:refs/heads/{branch}")]);
        git(&self.work, &["remote", "set-head", name, branch]);
    }
}

fn commit(repo: &Path, name: &str) -> String {
    write(repo, name, format!("{name}\n"));
    commit_all(repo, name)
}

fn subjects(c: &ResolvedChange) -> Vec<&str> {
    c.commits.iter().map(|x| x.subject.as_str()).collect()
}

/// The change of `folder`, held to `git rev-list --count <target>..HEAD` and to the cheap count the sidebar probes with. Returns the
/// change and whether its diff has anything in it.
fn change(folder: &Path, target: &str) -> (ResolvedChange, bool) {
    let c = for_space(folder).expect("for_space");
    let count: usize = git(folder, &["rev-list", "--count", &format!("{target}..HEAD")]).parse().expect("count");
    assert_eq!(c.commits.len(), count, "the commit count is `git rev-list --count {target}..HEAD`");
    assert_eq!(commits_ahead(folder), Some(count as u32), "the probe counts the same commits");
    let (patch, _) = rundr_explain::diff::load(Path::new(&c.repo_root), &c.base, &c.head).expect("diff");
    (c, !patch.trim().is_empty())
}

#[test]
fn base_a_pushed_feature_branch_with_its_upstream_set_shows_its_commits_and_diff_against_origin_main() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "feature/login"]);
    commit(w, "f1.txt");
    let head = commit(w, "f2.txt");
    git(w, &["push", "-q", "-u", "origin", "feature/login"]);
    // The reported case: the branch equals its own remote copy.
    assert_eq!(git(w, &["rev-list", "--count", "@{upstream}..HEAD"]), "0");

    let (c, has_diff) = change(w, "origin/main");
    assert_eq!(c.commits.len(), 2);
    assert_eq!((c.base.as_str(), c.head.as_str()), (r.c1.as_str(), head.as_str()));
    assert!(has_diff, "the diff is not empty");
    assert_eq!(c.against.as_deref(), Some("origin/main"));
    assert_eq!(c.label, "work feature/login");
}

#[test]
fn base_an_unpushed_feature_branch_is_compared_with_origin_main() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "topic"]);
    commit(w, "t1.txt");
    assert!(try_git(w, &["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err());
    let (c, has_diff) = change(w, "origin/main");
    assert_eq!(subjects(&c), ["t1.txt"]);
    assert!(has_diff);
    assert_eq!((c.base.as_str(), c.against.as_deref()), (r.c1.as_str(), Some("origin/main")));
}

#[test]
fn base_a_push_changes_neither_the_range_nor_the_target() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "topic"]);
    commit(w, "t1.txt");
    let before = for_space(w).expect("before");
    git(w, &["push", "-q", "-u", "origin", "topic"]);
    let after = for_space(w).expect("after");
    assert_eq!((&before.base, &before.head, &before.against), (&after.base, &after.head, &after.against));
    assert_eq!(subjects(&before), subjects(&after));
    // A new commit, and a target that moved, do change it.
    let head = commit(w, "t2.txt");
    assert_eq!(for_space(w).expect("committed").head, head);
    git(w, &["checkout", "-q", "main"]);
    let moved = commit(w, "m1.txt");
    git(w, &["push", "-q", "origin", "main"]);
    git(w, &["checkout", "-q", "topic"]);
    git(w, &["rebase", "-q", "main"]);
    let rebased = for_space(w).expect("rebased");
    assert_eq!(rebased.base, moved, "the merge base moved with the target");
    assert_ne!(rebased.base, before.base);
}

#[test]
fn base_without_origin_head_origin_main_is_the_target() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "topic"]);
    commit(w, "t1.txt");
    git(w, &["remote", "set-head", "origin", "-d"]);
    assert!(try_git(w, &["rev-parse", "--verify", "--quiet", "refs/remotes/origin/HEAD"]).is_err());
    let (c, _) = change(w, "origin/main");
    assert_eq!((c.base.as_str(), c.against.as_deref()), (r.c1.as_str(), Some("origin/main")));
}

#[test]
fn base_origin_head_decides_when_it_names_another_branch_than_main() {
    let r = Repos::new("trunk", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "topic"]);
    commit(w, "t1.txt");
    let (c, _) = change(w, "origin/trunk");
    assert_eq!(c.against.as_deref(), Some("origin/trunk"));
}

#[test]
fn base_a_master_only_repository_compares_with_origin_master_and_then_local_master() {
    let r = Repos::new("master", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "topic"]);
    commit(w, "t1.txt");
    git(w, &["remote", "set-head", "origin", "-d"]);
    let (c, has_diff) = change(w, "origin/master");
    assert_eq!((c.base.as_str(), c.against.as_deref(), has_diff), (r.c1.as_str(), Some("origin/master"), true));

    git(w, &["remote", "remove", "origin"]);
    let (c, _) = change(w, "master");
    assert_eq!((c.base.as_str(), c.against.as_deref()), (r.c1.as_str(), Some("master")));
}

#[test]
fn base_a_branch_tracking_origin_develop_is_compared_with_develop() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "develop"]);
    let dev = commit(w, "d1.txt");
    git(w, &["push", "-q", "-u", "origin", "develop"]);
    git(w, &["checkout", "-q", "-b", "feat", "--track", "origin/develop"]);
    commit(w, "f1.txt");
    git(w, &["push", "-q", "origin", "feat"]);

    let (c, has_diff) = change(w, "origin/develop");
    assert_eq!(subjects(&c), ["f1.txt"], "develop's own commit is not this branch's work");
    assert_eq!((c.base.as_str(), c.against.as_deref(), has_diff), (dev.as_str(), Some("origin/develop"), true));
}

#[test]
fn base_a_branch_stacked_on_a_local_branch_is_compared_with_it() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "parent"]);
    let p = commit(w, "p1.txt");
    git(w, &["checkout", "-q", "-b", "child", "--track", "parent"]);
    commit(w, "c1.txt");
    let (c, _) = change(w, "parent");
    assert_eq!((c.base.as_str(), c.against.as_deref(), c.commits.len()), (p.as_str(), Some("parent"), 1));
}

#[test]
fn base_on_main_with_unpushed_commits_compares_with_its_upstream() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    commit(w, "m1.txt");
    commit(w, "m2.txt");
    let (c, has_diff) = change(w, "origin/main");
    assert_eq!((c.base.as_str(), c.against.as_deref(), has_diff), (r.c1.as_str(), Some("origin/main"), true));
    assert_eq!(c.commits.len(), 2);
}

#[test]
fn base_on_main_fully_pushed_is_an_empty_change_not_an_error() {
    let r = Repos::new("main", "origin");
    let (c, has_diff) = change(&r.work, "origin/main");
    assert!(c.commits.is_empty() && !has_diff);
    assert_eq!((c.base.as_str(), c.head.as_str()), (r.c1.as_str(), r.c1.as_str()));
    assert_eq!(c.against.as_deref(), Some("origin/main"));
}

#[test]
fn base_on_main_without_an_upstream_is_empty() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["branch", "--unset-upstream"]);
    commit(w, "m1.txt");
    let c = for_space(w).expect("for_space");
    assert!(c.commits.is_empty());
    assert_eq!(c.base, c.head);
    assert_eq!(c.against, None);
    assert_eq!(commits_ahead(w), Some(0));
}

#[test]
fn base_a_detached_head_is_compared_with_the_default_branch() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    git(w, &["checkout", "-q", "--detach"]);
    let head = commit(w, "d1.txt");
    let (c, has_diff) = change(w, "origin/main");
    assert_eq!((c.base.as_str(), c.head.as_str(), c.against.as_deref(), has_diff), (r.c1.as_str(), head.as_str(), Some("origin/main"), true));
    assert_eq!(c.label, format!("work {}", &head[..7]));
}

#[test]
fn base_a_remote_named_upstream_instead_of_origin_is_the_target() {
    let r = Repos::new("main", "upstream");
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "feat"]);
    commit(w, "f1.txt");
    git(w, &["push", "-q", "-u", "upstream", "feat"]);
    let (c, has_diff) = change(w, "upstream/main");
    assert_eq!((c.base.as_str(), c.against.as_deref(), has_diff), (r.c1.as_str(), Some("upstream/main"), true));
}

#[test]
fn base_the_remote_of_the_branch_s_upstream_comes_before_origin() {
    // `origin` is a fork whose main is behind; `upstream` is where the branch is pushed and merged.
    let r = Repos::new("main", "origin");
    let w = &r.work;
    r.add_remote("upstream", "main");
    let newer = commit(w, "m1.txt");
    git(w, &["push", "-q", "upstream", "main"]);
    git(w, &["checkout", "-q", "-b", "feat"]);
    commit(w, "f1.txt");
    git(w, &["push", "-q", "-u", "upstream", "feat"]);
    let (c, _) = change(w, "upstream/main");
    assert_eq!((c.base.as_str(), c.against.as_deref(), c.commits.len()), (newer.as_str(), Some("upstream/main"), 1));
    // Without that upstream, origin is looked at.
    git(w, &["branch", "--unset-upstream"]);
    let (c, _) = change(w, "origin/main");
    assert_eq!((c.base.as_str(), c.against.as_deref(), c.commits.len()), (r.c1.as_str(), Some("origin/main"), 2));
}

#[test]
fn base_a_linked_worktree_of_a_pushed_branch_is_compared_with_origin_main() {
    let r = Repos::new("main", "origin");
    let w = &r.work;
    let linked = r.tmp.path.join("linked");
    git(w, &["worktree", "add", "-q", "-b", "wt", linked.to_str().expect("utf8")]);
    commit(&linked, "w1.txt");
    git(&linked, &["push", "-q", "-u", "origin", "wt"]);

    let (c, has_diff) = change(&linked, "origin/main");
    assert_eq!((c.base.as_str(), c.against.as_deref(), c.commits.len(), has_diff), (r.c1.as_str(), Some("origin/main"), 1, true));
    assert_eq!(c.repo_root, linked.to_str().expect("utf8"));
    assert_eq!(c.repo_key, for_space(w).expect("main checkout").repo_key);
}

#[test]
fn base_nothing_to_compare_against_is_an_error_that_names_what_was_looked_for() {
    let repo = common::make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "only");
    git(&repo.path, &["branch", "-m", "topic"]);
    let message = for_space(&repo.path).expect_err("no target").message().to_owned();
    for looked in ["refs/remotes/origin/HEAD", "refs/remotes/origin/main", "refs/remotes/origin/master", "refs/heads/main", "refs/heads/master", "upstream"] {
        assert!(message.contains(looked), "{looked} in {message}");
    }
    assert_eq!(commits_ahead(&repo.path), None);
}

#[test]
fn base_a_session_saved_without_against_still_loads() {
    let change = common::fixtures::change_of();
    let mut json = serde_json::to_value(&change).expect("serialise");
    assert!(json.get("against").is_none(), "an unset target is not written");
    let back: ResolvedChange = serde_json::from_value(json.clone()).expect("an old file");
    assert_eq!(back, change);
    json["against"] = "origin/main".into();
    assert_eq!(serde_json::from_value::<ResolvedChange>(json).expect("a new file").against.as_deref(), Some("origin/main"));
}
