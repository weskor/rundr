//! The uncommitted changes of a worktree, over real temp repositories: what is shown, what is not, and that reading it writes nothing.
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{commit_all, git, lines, make_repo, write};
use rundr_explain::model::{FileStatus, ResolvedChange};
use rundr_explain::paths::session_dir_in;
use rundr_explain::search::{GrepOptions, grep_worktree};
use rundr_explain::worktree::{self, FILE_CAP};
use sha1::{Digest, Sha1};

/// Every file under `.git` with its length, modified time and a hash of its bytes: the repository's whole state.
fn snapshot(repo: &Path) -> BTreeMap<String, (u64, u128, String)> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, (u64, u128, String)>) {
        for entry in fs::read_dir(dir).expect("read dir").flatten() {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).expect("meta");
            if meta.is_dir() {
                walk(&path, base, out);
            } else if meta.is_file() {
                let bytes = fs::read(&path).expect("read");
                let time = meta.modified().expect("mtime").duration_since(std::time::UNIX_EPOCH).expect("epoch").as_nanos();
                let hash: String = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
                out.insert(path.strip_prefix(base).expect("under base").to_string_lossy().into_owned(), (meta.len(), time, hash));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(&repo.join(".git"), &repo.join(".git"), &mut out);
    out
}

fn status(repo: &Path) -> String {
    git(repo, &["--no-optional-locks", "status", "--porcelain=v2", "--branch", "--untracked-files=all"])
}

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

/// A repository with a commit, and then every kind of thing a worktree can be in the middle of.
struct Messy {
    repo: common::Temp,
    outside: common::Temp,
    head: String,
}

fn messy() -> Messy {
    let repo = make_repo();
    let outside = common::temp_dir();
    let r = &repo.path;
    write(r, ".gitignore", "ignored.log\n");
    write(r, "staged.txt", lines("staged", 10));
    write(r, "both.txt", lines("both", 10));
    write(r, "unstaged.txt", lines("unstaged", 10));
    write(r, "gone.txt", lines("gone", 4));
    write(r, "old_name.txt", lines("moves", 12));
    write(r, "tracked.bin", [0u8, 1, 2, 3]);
    write(r, "src/lib.rs", "fn lib() {}\n");
    // A registered submodule, with something untracked inside its own working tree.
    let sub = outside.path.join("sub");
    fs::create_dir_all(&sub).expect("sub dir");
    git(&sub, &["init", "-q"]);
    write(&sub, "s.txt", "s\n");
    commit_all(&sub, "sub");
    git(r, &["submodule", "add", "-q", sub.to_str().expect("utf8"), "deps/sub"]);
    let head = commit_all(r, "base");
    write(r, "deps/sub/dirty-inside.txt", "inside the submodule\n");

    // Staged, and then unstaged on top of it (one file, two kinds of change).
    write(r, "staged.txt", lines("staged", 10).replace("staged 3\n", "staged three\n"));
    git(r, &["add", "staged.txt"]);
    write(r, "both.txt", lines("both", 10).replace("both 2\n", "both two\n"));
    git(r, &["add", "both.txt"]);
    write(r, "both.txt", lines("both", 10).replace("both 2\n", "both two\n").replace("both 9\n", "both nine\n"));
    write(r, "unstaged.txt", lines("unstaged", 10).replace("unstaged 5\n", "unstaged five\n"));
    // Deleted on disk, not staged; renamed on disk, not staged.
    fs::remove_file(r.join("gone.txt")).expect("remove");
    fs::rename(r.join("old_name.txt"), r.join("new_name.txt")).expect("rename");
    // Untracked: a text, an ignored file, a binary, a file over the cap, one with a name that needs quoting.
    write(r, "fresh.txt", "one\ntwo\nthree");
    write(r, "ignored.log", "never shown\n");
    write(r, "image.bin", [7u8, 0, 0, 9]);
    write(r, "big.txt", "x".repeat(FILE_CAP + 10));
    write(r, "odd \"name\".txt", "odd\n");
    // A symbolic link that points out of the worktree, at a file the diff must never show; and a nested repository.
    write(&outside.path, "secret.txt", "TOP SECRET CONTENT\n");
    std::os::unix::fs::symlink(outside.path.join("secret.txt"), r.join("escape")).expect("symlink");
    std::os::unix::fs::symlink("src/lib.rs", r.join("inside")).expect("symlink");
    fs::create_dir_all(r.join("nested")).expect("nested dir");
    git(&r.join("nested"), &["init", "-q"]);
    write(r, "nested/n.txt", "n\n");
    Messy { repo, outside, head }
}

#[test]
fn staged_unstaged_and_untracked_changes_are_one_diff_against_head_and_ignored_files_are_not_in_it() {
    let m = messy();
    let loaded = worktree::load(&m.repo.path, &m.head).expect("load");
    let by_path: BTreeMap<&str, &rundr_explain::model::DiffFile> = loaded.index.files.iter().map(|f| (f.path.as_str(), f)).collect();
    // Staged and unstaged edits of one file are together: both of its lines are in it.
    let both = by_path["both.txt"];
    assert_eq!((both.additions, both.deletions), (2, 2), "the staged change and the unstaged one");
    assert_eq!((by_path["staged.txt"].additions, by_path["unstaged.txt"].additions), (1, 1));
    assert_eq!(by_path["gone.txt"].status, FileStatus::Deleted, "deleted on disk, not staged");
    // A file renamed on disk with nothing staged is a deleted file and an added one: git has no rename to find.
    assert_eq!(by_path["old_name.txt"].status, FileStatus::Deleted);
    assert_eq!(by_path["new_name.txt"].status, FileStatus::Added);
    assert_eq!(by_path["new_name.txt"].additions, 12);
    let fresh = by_path["fresh.txt"];
    assert_eq!((fresh.status, fresh.additions, fresh.deletions, fresh.hunks.len()), (FileStatus::Added, 3, 0, 1));
    assert!(fresh.hunks[0].lines.last().is_some_and(|l| l.no_eol), "a file with no line break at its end says so");
    assert!(!by_path.contains_key("ignored.log"), "an ignored file is not a change");
    assert!(!by_path.keys().any(|p| p.starts_with("deps/sub/")), "nothing inside a submodule's working tree is looked at");
    assert!(by_path.contains_key("odd \"name\".txt"), "{:?}", by_path.keys().collect::<Vec<_>>());
    // What the kit's parser reads is what the index was made from: every file of the index is in the patch.
    for path in by_path.keys() {
        assert!(loaded.patch.contains(&format!("b/{}", path.replace('"', "\\\""))), "{path} is not in the patch");
    }
}

#[test]
fn a_binary_file_a_large_one_and_a_nested_repository_are_rows_that_say_they_are_not_shown() {
    let m = messy();
    let loaded = worktree::load(&m.repo.path, &m.head).expect("load");
    let why = |path: &str| loaded.notices.iter().find(|n| n.path == path).map(|n| n.why.as_str());
    assert_eq!(why("image.bin"), Some("Binary file not shown"));
    assert_eq!(why("big.txt"), Some("Too large to show (over 2 MB)"));
    assert_eq!(why("nested"), Some("A nested repository: listed, not entered"));
    for path in ["image.bin", "big.txt", "nested"] {
        let file = loaded.index.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} is a row"));
        assert!(file.binary && file.hunks.is_empty() && file.status == FileStatus::Added, "{path}: shown as a file with no lines to read");
    }
    assert!(!loaded.patch.contains("xxxxxxxxxx"), "the large file's text is not read into the patch");
    assert!(!loaded.index.files.iter().any(|f| f.path.starts_with("nested/")), "the nested repository's files are not listed: it is not entered");
}

#[test]
fn a_symbolic_link_is_never_followed_out_of_the_worktree() {
    let m = messy();
    let loaded = worktree::load(&m.repo.path, &m.head).expect("load");
    assert!(!loaded.patch.contains("TOP SECRET"), "the file behind the link was read");
    let escape = loaded.index.files.iter().find(|f| f.path == "escape").expect("the link is a file");
    // As git has it: the file's one line is where the link points.
    assert_eq!(escape.hunks[0].lines[0].text, m.outside.path.join("secret.txt").to_string_lossy());
    assert!(loaded.patch.contains("new file mode 120000"));
    let inside = loaded.index.files.iter().find(|f| f.path == "inside").expect("link inside");
    assert_eq!(inside.hunks[0].lines[0].text, "src/lib.rs", "not the target's own text either");

    // The reader a view uses for the text of one file refuses what leads out: a link, a folder that is one, a path with `..`.
    let root = &m.repo.path;
    assert!(worktree::read_inside(root, "escape", FILE_CAP).is_err());
    assert!(worktree::read_inside(root, "../x", FILE_CAP).is_err());
    assert!(worktree::read_inside(root, "/etc/passwd", FILE_CAP).is_err());
    std::os::unix::fs::symlink(&m.outside.path, root.join("linked-dir")).expect("symlink dir");
    assert!(worktree::read_inside(root, "linked-dir/secret.txt", FILE_CAP).is_err(), "a folder that is a link out");
    assert_eq!(worktree::read_inside(root, "src/lib.rs", FILE_CAP).expect("a file inside"), b"fn lib() {}\n");
}

/// A tracked file with the bytes it has and another modified time: its content is not a change, but the index's record of its time is out of date, so an
/// index that is brought up to date is one that is written.
fn touch_lib(repo: &Path) {
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::OpenOptions::new().write(true).open(repo.join("src/lib.rs")).expect("open").set_modified(hour_ago).expect("set mtime");
}

/// The control for the test below: a worktree whose tracked file was touched with no change of content, which a plain `git diff HEAD` brings the index up to
/// date for by writing it, whatever `--no-optional-locks` says (the reason [`rundr_explain::worktree::load`] gives its `git diff` a copy of the index). If it
/// did not, the test below could not tell a reader that writes from one that does not.
#[test]
fn the_setup_of_the_next_test_is_one_where_an_ordinary_git_diff_does_write_the_index_even_without_optional_locks() {
    let m = messy();
    touch_lib(&m.repo.path);
    let r = &m.repo.path;
    let before = fs::read(r.join(".git/index")).expect("index");
    git(r, &["--no-optional-locks", "diff", "--stat", &m.head]);
    assert_ne!(fs::read(r.join(".git/index")).expect("index"), before, "git diff refreshed the index: the setup is a discriminating one");
}

#[test]
fn loading_probing_listing_and_searching_write_nothing_to_the_repository() {
    let m = messy();
    touch_lib(&m.repo.path);
    let r = &m.repo.path;
    let (before, before_status) = (snapshot(r), status(r));
    let before_head = git(r, &["rev-parse", "HEAD"]);
    for _ in 0..2 {
        worktree::load(r, &m.head).expect("load");
        worktree::probe(r).expect("probe");
        worktree::list_files(r).expect("list");
        grep_worktree(r, "staged", GrepOptions::default()).expect("grep");
        rundr_explain::kinds::generated_by_attrs(r, &["staged.txt"]);
    }
    let after = snapshot(r);
    let changed: Vec<&String> = after.keys().chain(before.keys()).filter(|k| after.get(*k) != before.get(*k)).collect();
    assert!(changed.is_empty(), ".git is the same, byte for byte and time for time (the index included); changed: {changed:?}");
    assert!(!r.join(".git/index.lock").exists());
    assert_eq!(status(r), before_status);
    assert_eq!(git(r, &["rev-parse", "HEAD"]), before_head);
    assert_eq!(git(r, &["--no-optional-locks", "diff", "--cached", "--name-only"]), "both.txt\nstaged.txt", "nothing was staged, nothing intent-to-add");
}

#[test]
fn a_clean_tree_has_no_files_and_a_probe_that_says_so() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "a\n");
    let head = commit_all(&repo.path, "base");
    let loaded = worktree::load(&repo.path, &head).expect("load");
    assert!(loaded.index.files.is_empty() && loaded.notices.is_empty());
    let probe = worktree::probe(&repo.path).expect("probe");
    assert_eq!((probe.files, probe.additions, probe.deletions), (0, 0, 0));
}

#[test]
fn a_probe_counts_the_files_and_lines_and_its_fingerprint_moves_with_the_disk_and_with_head() {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "a.txt", lines("a", 10));
    write(r, "b.txt", lines("b", 4));
    let head = commit_all(r, "base");
    write(r, "a.txt", lines("a", 10).replace("a 1\n", "one\n").replace("a 2\n", "two\n"));
    write(r, "fresh.txt", lines("fresh", 6));
    fs::remove_file(r.join("b.txt")).expect("remove");
    let first = worktree::probe(r).expect("probe");
    assert_eq!((first.files, first.additions, first.deletions), (3, 2 + 6, 2 + 4));
    assert_eq!(worktree::probe(r).expect("again"), first, "a tree nobody touched has the same fingerprint");
    let loaded = worktree::load(r, &head).expect("load");
    let (adds, dels) = loaded.index.files.iter().fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
    assert_eq!((first.files as usize, first.additions, first.deletions), (loaded.index.files.len(), adds, dels), "the probe and the load count the same");

    // A new line in a file that was already changed, a file that is edited in place, and a file that appears in an untracked folder.
    write(r, "a.txt", lines("a", 11).replace("a 1\n", "one\n").replace("a 2\n", "two\n"));
    let second = worktree::probe(r).expect("probe");
    assert_ne!(second.print, first.print);
    write(r, "newdir/deep/x.txt", "x\n");
    let third = worktree::probe(r).expect("probe");
    assert_ne!(third.print, second.print, "a file in a folder that is untracked as a whole is one the status lists, so it is seen");
    assert_eq!(third.files, second.files + 1);
    git(r, &["commit", "-q", "-am", "next"]);
    assert_ne!(worktree::probe(r).expect("probe").print, third.print, "a commit moves it, whatever is on disk");
}

#[test]
fn a_hunk_that_did_not_change_keeps_its_id_across_a_reload_and_one_that_did_does_not() {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "a.txt", lines("a", 30));
    write(r, "b.txt", lines("b", 30));
    let head = commit_all(r, "base");
    write(r, "a.txt", lines("a", 30).replace("a 3\n", "three\n").replace("a 25\n", "twenty-five\n"));
    write(r, "b.txt", lines("b", 30).replace("b 4\n", "four\n"));
    let ids = |loaded: &worktree::Loaded| -> BTreeMap<String, Vec<String>> { loaded.index.files.iter().map(|f| (f.path.clone(), f.hunks.iter().map(|h| h.id.clone()).collect())).collect() };
    let first = ids(&worktree::load(r, &head).expect("load"));
    write(r, "a.txt", lines("a", 30).replace("a 3\n", "three\n").replace("a 25\n", "twenty five!\n"));
    let second = ids(&worktree::load(r, &head).expect("reload"));
    assert_eq!(first["b.txt"], second["b.txt"], "a file nobody touched");
    assert_eq!(first["a.txt"][0], second["a.txt"][0], "the hunk that did not change");
    assert_ne!(first["a.txt"][1], second["a.txt"][1], "the hunk that did");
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

#[test]
fn the_files_to_jump_to_are_the_tracked_and_the_untracked_that_are_not_ignored_and_the_search_reads_the_disk() {
    let m = messy();
    let files = worktree::list_files(&m.repo.path).expect("list");
    assert!(files.iter().any(|f| f == "fresh.txt") && files.iter().any(|f| f == "src/lib.rs"));
    assert!(!files.iter().any(|f| f == "ignored.log"), "ignored");
    let found = grep_worktree(&m.repo.path, "unstaged five", GrepOptions::default()).expect("grep");
    assert_eq!(found.matches.len(), 1, "{found:?}");
    assert_eq!((found.matches[0].path.as_str(), found.matches[0].line), ("unstaged.txt", 5));
    let fresh = grep_worktree(&m.repo.path, "three", GrepOptions::default()).expect("grep");
    assert!(fresh.matches.iter().any(|m| m.path == "fresh.txt"), "an untracked file is searched: {fresh:?}");
    assert!(!fresh.matches.iter().any(|m| m.path == "ignored.log"));
}
