//! The places over the real git, in folders a test made: two worktrees of one repository, a base that is a local branch ahead of its remote's, and the harm a read must never do to a worktree
//! (rewrite the index, leave a lock, run a program the repository's config names).

use std::collections::BTreeSet;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, SystemTime};

use rundr_testkit::tmp::Tmp;

use super::compute::Real;
use super::tests::{place, run, want};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main", "-C"])
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("run git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

fn files(p: &rundr_board::Place) -> (u32, u32, u32, u32) {
    (p.files, p.insertions, p.deletions, p.uncommitted)
}

#[test]
fn two_real_worktrees_of_one_repository() {
    let tmp = Tmp::new("places-real");
    let repo = tmp.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    for (name, text) in [("a.txt", "1\n2\n3\n"), ("b.txt", "x\n"), ("c.txt", "one\ntwo\nthree\nfour\n"), (".gitignore", "*.log\n")] {
        write(&repo, name, text);
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let (w1, w2) = (tmp.join("w1"), tmp.join("w2"));
    git(&repo, &["worktree", "add", "-q", "-b", "one", w1.to_str().unwrap()]);
    git(&repo, &["worktree", "add", "-q", "-b", "two", w2.to_str().unwrap()]);
    let sub = w1.join("sub");
    std::fs::create_dir(&sub).unwrap();
    // One: edits a.txt and commits it, renames c.txt (staged), adds untracked files (one with a line break in its name, one binary, one ignored).
    write(&w1, "a.txt", "1\n2\n3\n4\n");
    git(&w1, &["commit", "-q", "-am", "a"]);
    git(&w1, &["mv", "c.txt", "d.txt"]);
    write(&w1, "line\nbreak.txt", "p\nq");
    write(&w1, "two words.txt", "z\n");
    std::fs::write(w1.join("blob.bin"), [0u8, 1, 2]).unwrap();
    write(&w1, "debug.log", "ignored\n");
    // Two: edits a.txt (not staged) and c.txt under its old name, and the same two untracked names.
    write(&w2, "a.txt", "1\n2\n");
    write(&w2, "c.txt", "one\ntwo\nthree\nfour\nfive\n");
    write(&w2, "line\nbreak.txt", "p\n");
    write(&w2, "two words.txt", "z\n");

    let wants = [want("1", w1.to_str().unwrap()), want("2", sub.to_str().unwrap()), want("3", w2.to_str().unwrap())];
    let read = run(&Real, &wants);
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    let one = place(&read.places, "1");
    // Files: a.txt (committed, +1), the staged rename (one file), the three untracked, the ignored one not. Lines are the commit's only; the rest is `uncommitted`.
    assert_eq!((one.base.as_str(), files(one)), ("main", (5, 1, 0, 4)), "{one:?}");
    assert_eq!(place(&read.places, "2").files, 5, "a subfolder of the checkout is the checkout");
    assert!(place(&read.places, "2").overlaps.iter().all(|o| o.task != "1") && one.overlaps.iter().all(|o| o.task != "2"), "one folder is shared, not an overlap");
    let two = place(&read.places, "3");
    assert_eq!(files(two), (4, 0, 0, 4), "nothing committed: no lines, four files changed");
    let common = ["a.txt".to_owned(), "c.txt".to_owned(), "line\nbreak.txt".to_owned(), "two words.txt".to_owned()];
    let overlap = |p: &rundr_board::Place, task: &str| p.overlaps.iter().find(|o| o.task == task).map(|o| (o.files.clone(), o.more)).unwrap();
    assert_eq!(overlap(one, "3"), (common.to_vec(), 0));
    assert_eq!(overlap(two, "1"), (common.to_vec(), 0));
    assert_eq!(git(&w1, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 3);
}

#[test]
fn a_local_main_ahead_of_a_stale_origin_main_is_the_base() {
    let tmp = Tmp::new("places-base");
    let repo = tmp.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    write(&repo, "f.txt", "1\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    for n in 2..5 {
        write(&repo, &format!("main{n}.txt"), "m\n");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "main"]);
    }
    let w1 = tmp.join("w1");
    git(&repo, &["worktree", "add", "-q", "-b", "one", w1.to_str().unwrap(), "main"]);
    write(&w1, "mine.txt", "x\n");
    let read = run(&Real, &[want("1", w1.to_str().unwrap())]);
    let one = place(&read.places, "1");
    assert_eq!((one.base.as_str(), one.files, one.uncommitted), ("main", 1, 1), "main's own newer files are not this task's: {one:?}");
}

/// Stat data of the index: what a rewrite or a refresh would change.
fn index_stat(repo: &Path) -> (u64, u64, i64, i64) {
    let meta = std::fs::metadata(repo.join(".git/index")).unwrap();
    (meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec())
}

/// Puts a `.git` back to a mode a folder can be removed in, whatever the test did.
struct Unlock<'a>(&'a Path);

impl Drop for Unlock<'_> {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// A repository whose every program the config can name creates a marker file, with files a refresh would have to hash to be sure: a tracked file whose stat matches the index but whose time is not
/// older than the index's ("racily clean": git compares its content, and a filter would run), and a tracked file that differs from the index by its stat.
struct Trap {
    repo: std::path::PathBuf,
    markers: std::path::PathBuf,
}

impl Trap {
    fn new(tmp: &Path) -> Trap {
        let (repo, markers) = (tmp.join("repo"), tmp.join("markers"));
        std::fs::create_dir(&repo).unwrap();
        std::fs::create_dir(&markers).unwrap();
        git(&repo, &["init", "-q"]);
        let later = |hours: u64| SystemTime::now() + Duration::from_secs(3600 * hours);
        let set_time = |name: &str, at: SystemTime| std::fs::File::options().write(true).open(repo.join(name)).unwrap().set_modified(at).unwrap();
        // b.txt's time is later than the index's: its entry is "racily clean" (the stat matches, so only its content can say), the case in which git hashes a file. a.txt is changed after.
        write(&repo, "a.txt", "one\n");
        write(&repo, "b.txt", "x\n");
        set_time("b.txt", later(1));
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        // The same size, another time: different by stat only.
        write(&repo, "a.txt", "two\n");
        set_time("a.txt", later(2));
        write(&repo, "untracked.txt", "u\n");
        git(&repo, &["update-index", "--untracked-cache"]);
        git(&repo, &["config", "core.untrackedCache", "true"]);
        let marker = |name: &str| format!("touch {}/{name}; cat", markers.display());
        for (key, name) in [("filter.x.clean", "clean"), ("filter.x.smudge", "smudge"), ("diff.x.textconv", "textconv"), ("diff.external", "external"), ("core.fsmonitor", "fsmonitor")] {
            git(&repo, &["config", key, &marker(name)]);
        }
        // A filter named by the worktree's own attributes and by the repository's private ones.
        write(&repo, ".gitattributes", "* filter=x diff=x\n");
        std::fs::write(repo.join(".git/info/attributes"), "* filter=x diff=x\n").unwrap();
        Trap { repo, markers }
    }

    fn markers(&self) -> BTreeSet<String> {
        std::fs::read_dir(&self.markers).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()
    }
}

#[test]
fn a_refresh_leaves_the_agents_worktree_as_it_found_it_and_runs_nothing_the_repository_names() {
    let tmp = Tmp::new("places-harm");
    let trap = Trap::new(&tmp);
    let folder = trap.repo.to_str().unwrap();
    // The trap works: git's own diff of these files runs the filter. (If a git stops doing that, this test no longer proves anything.)
    git(&trap.repo, &["-c", "core.fsmonitor=false", "diff-files", "--name-status"]);
    assert!(trap.markers().contains("clean"), "the filter did not run in the unguarded diff: {:?}", trap.markers());
    for marker in std::fs::read_dir(&trap.markers).unwrap() {
        std::fs::remove_file(marker.unwrap().path()).unwrap();
    }
    // A `.git` nothing can be created in: a lock, a rewritten index (a new file renamed over the old) would fail where git tried it.
    let dot_git = trap.repo.join(".git");
    let _unlock = Unlock(&dot_git);
    std::fs::set_permissions(&dot_git, std::fs::Permissions::from_mode(0o555)).unwrap();
    let before = index_stat(&trap.repo);
    let read = run(&Real, &[want("1", folder)]);
    assert!(read.skipped.is_empty(), "the read must succeed on a read-only .git: {:?}", read.skipped);
    let one = place(&read.places, "1");
    // a.txt differs by stat, untracked.txt and .gitattributes are untracked: three files, none committed.
    assert_eq!(files(one), (3, 0, 0, 3), "{one:?}");
    assert_eq!(index_stat(&trap.repo), before, "the index was rewritten or touched");
    assert!(!dot_git.join("index.lock").exists());
    assert_eq!(trap.markers(), BTreeSet::new(), "a program the repository's config names ran");
}
