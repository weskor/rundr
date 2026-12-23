//! A request's checkout against real git, with a folder standing for the forge: what is made, and above all what is left as it was.

use crate::checkout::{Ready, prepare};
use crate::scenes::request;
use rundr_explain::forge::open_requests::OpenRequest;
use rundr_testkit::tmp::Tmp;
use std::process::Command;

struct World {
    tmp: Tmp,
}

impl World {
    /// `forge` (bare) with `main` and a branch `fix`, cloned to `repo`.
    fn new(name: &str) -> World {
        let w = World { tmp: Tmp::new(&format!("repositories-{name}")) };
        w.git(".", &["init", "-q", "-b", "main", "seed"]);
        w.commit("seed", "one");
        w.git("seed", &["checkout", "-q", "-b", "fix"]);
        w.commit("seed", "two");
        w.git(".", &["clone", "-q", "--bare", "seed", "forge"]);
        w.git(".", &["clone", "-q", "-b", "main", "forge", "repo"]);
        w
    }

    fn at(&self, dir: &str) -> String {
        self.tmp.join(dir).to_string_lossy().into_owned()
    }

    fn git(&self, dir: &str, args: &[&str]) -> String {
        let out = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]).arg("-C").arg(self.tmp.join(dir)).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn commit(&self, dir: &str, text: &str) {
        std::fs::write(self.tmp.join(dir).join("a.txt"), text).unwrap();
        self.git(dir, &["add", "a.txt"]);
        self.git(dir, &["commit", "-q", "-m", text]);
    }

    /// A commit more on `fix`, on the forge.
    fn push(&self, text: &str) -> String {
        self.commit("seed", text);
        self.git("seed", &["push", "-q", "../forge", "fix"]);
        self.git("seed", &["rev-parse", "HEAD"])
    }

    fn prepare(&self, q: &OpenRequest) -> Result<Ready, String> {
        prepare(&self.at("repo"), q, &self.at("trees"), &self.at("."))
    }

    fn head(&self, folder: &str) -> String {
        self.git(folder, &["rev-parse", "HEAD"])
    }
}

fn fix(fork: bool) -> OpenRequest {
    OpenRequest { branch: "fix".into(), fork, ..request(12, "Fix it", "sam") }
}

#[test]
fn a_branch_only_the_forge_has_is_a_worktree_at_its_newest_commit_and_the_checkout_does_not_move() {
    let w = World::new("new");
    let newest = w.push("three");
    std::fs::write(w.tmp.join("repo/a.txt"), "not committed").unwrap();
    let before = w.head("repo");
    let ready = w.prepare(&fix(false)).unwrap();
    assert_eq!((ready.folder.as_str(), ready.note), (w.at("trees/repo/fix").as_str(), None));
    assert_eq!(w.head("trees/repo/fix"), newest, "what was pushed after the clone is what is read");
    assert_eq!(ready.info.unwrap().branch.as_deref(), Some("fix"));
    assert_eq!((w.head("repo"), w.git("repo", &["branch", "--show-current"])), (before, "main".into()));
    assert_eq!(std::fs::read_to_string(w.tmp.join("repo/a.txt")).unwrap(), "not committed");
}

#[test]
fn a_checkout_already_on_the_branch_is_used_and_nothing_in_it_moves() {
    let w = World::new("there");
    let ready = w.prepare(&fix(false)).unwrap();
    let before = w.head("trees/repo/fix");
    w.push("three");
    let again = w.prepare(&fix(false)).unwrap();
    assert_eq!((again.folder, again.info), (ready.folder, None));
    assert_eq!(w.head("trees/repo/fix"), before);
}

#[test]
fn a_local_branch_that_is_behind_comes_forward_and_one_with_its_own_commits_stays() {
    let w = World::new("behind");
    w.git("repo", &["branch", "-q", "fix", "origin/fix"]);
    let newest = w.push("three");
    assert_eq!(w.prepare(&fix(false)).unwrap().note, None);
    assert_eq!(w.head("trees/repo/fix"), newest, "an old copy is not read as if it were the request");

    let w = World::new("own");
    w.git("repo", &["checkout", "-q", "fix"]);
    w.commit("repo", "mine");
    let mine = w.head("repo");
    w.git("repo", &["checkout", "-q", "main"]);
    w.push("three");
    let note = w.prepare(&fix(false)).unwrap().note.expect("it is said");
    assert!(note.contains("left as it is"), "{note}");
    assert_eq!(w.head("trees/repo/fix"), mine);
}

#[test]
fn a_forks_request_never_takes_a_branch_of_yours_with_the_same_name() {
    let w = World::new("fork");
    w.git("forge", &["update-ref", "refs/pull/12/head", "refs/heads/fix"]);
    w.git("repo", &["branch", "-q", "fix", "main"]);
    let mine = w.git("repo", &["rev-parse", "fix"]);
    let ready = w.prepare(&fix(true)).unwrap();
    assert_eq!(ready.info.unwrap().branch.as_deref(), Some("pr-12"));
    assert_eq!(w.head("trees/repo/pr-12"), w.git("forge", &["rev-parse", "fix"]));
    assert_eq!(w.git("repo", &["rev-parse", "fix"]), mine);
}

#[test]
fn a_folder_that_is_taken_is_not_touched_and_a_branch_that_is_an_option_is_refused() {
    let w = World::new("taken");
    std::fs::create_dir_all(w.tmp.join("trees/repo/fix")).unwrap();
    std::fs::write(w.tmp.join("trees/repo/fix/notes"), "keep").unwrap();
    assert_eq!(w.prepare(&fix(false)).unwrap().folder, w.at("trees/repo/fix-12"));
    assert_eq!(std::fs::read_to_string(w.tmp.join("trees/repo/fix/notes")).unwrap(), "keep");
    assert!(w.prepare(&OpenRequest { branch: "--upload-pack=x".into(), ..fix(false) }).is_err());
}
