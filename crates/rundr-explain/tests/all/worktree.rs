//! The uncommitted changes of a worktree, over real temp repositories: what is shown, what is not, and that reading it writes nothing.
use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::{commit_all, git, lines, make_repo, write};
use rundr_explain::model::{FileStatus, ResolvedChange};
use rundr_explain::paths::session_dir_in;
use rundr_explain::find::{GrepOptions, grep_worktree};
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

/// `path` with the modified time `then`, whatever it was.
fn set_mtime(path: &Path, then: SystemTime) {
    fs::OpenOptions::new().write(true).open(path).expect("open").set_modified(then).expect("set mtime");
}

/// Writes `content` into `path`, in place (the same file, the same inode), and puts its modified time back to `then`: a rewrite whose stat data are the ones the
/// file had before, but for the change time (which no call can set).
fn rewrite_at(path: &Path, content: impl AsRef<[u8]>, then: SystemTime) {
    fs::write(path, content).expect("write");
    set_mtime(path, then);
}

/// A tracked file with the bytes it has and another modified time: its content is not a change, but the index's record of its time is out of date, so an
/// index that is brought up to date is one that is written.
fn touch_lib(repo: &Path) {
    set_mtime(&repo.join("src/lib.rs"), SystemTime::now() - Duration::from_secs(3600));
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

/// The fingerprint is what tells the Changes view that a file the agent just rewrote is another file, so it has to move for a rewrite that leaves every
/// number a `stat` gives as it was: the same length and the modified time put back (the change time moves, but a tick of the clock can hide that, so the
/// bytes are what settle it).
#[test]
fn a_rewrite_of_the_same_length_and_modified_time_still_moves_the_fingerprint_of_a_tracked_and_an_untracked_file() {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "a.txt", lines("a", 10));
    commit_all(r, "base");
    let then = SystemTime::now() - Duration::from_secs(3600);
    let one = lines("a", 10).replace("a 1\n", "one\n").replace("a 2\n", "two\n");
    let other = lines("a", 10).replace("a 5\n", "fiv\n").replace("a 6\n", "six\n");
    assert_eq!((one.len(), one.matches('\n').count()), (other.len(), other.matches('\n').count()));
    rewrite_at(&r.join("a.txt"), &one, then);
    rewrite_at(&r.join("u.txt"), "one\ntwo\n", then);
    let first = worktree::probe(r).expect("probe");
    assert_eq!((first.files, first.additions, first.deletions), (2, 2 + 2, 2));
    assert_eq!(worktree::probe(r).expect("again"), first, "nothing was touched");

    rewrite_at(&r.join("a.txt"), &other, then);
    let tracked = worktree::probe(r).expect("probe");
    assert_ne!(tracked.print, first.print, "a tracked file with other bytes of the same length and the same modified time is another tree");
    assert_eq!((tracked.files, tracked.additions, tracked.deletions), (2, 2 + 2, 2));

    rewrite_at(&r.join("u.txt"), "one two\n", then);
    let untracked = worktree::probe(r).expect("probe");
    assert_ne!(untracked.print, tracked.print, "an untracked file with other bytes of the same length and the same modified time is another tree");
    assert_eq!((untracked.files, untracked.additions, untracked.deletions), (2, 2 + 1, 2), "and its lines are counted again, not the cached ones of its old bytes");
}

/// A symbolic link that points at another place of the same length is one the fingerprint tells apart: the target is the link's content.
#[test]
fn a_symbolic_link_that_is_pointed_somewhere_else_is_another_fingerprint() {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "a.txt", "a\n");
    commit_all(r, "base");
    std::os::unix::fs::symlink("aaaa", r.join("link")).expect("symlink");
    let first = worktree::probe(r).expect("probe");
    assert_eq!(first.files, 1);
    fs::remove_file(r.join("link")).expect("remove");
    std::os::unix::fs::symlink("bbbb", r.join("link")).expect("symlink");
    assert_ne!(worktree::probe(r).expect("probe").print, first.print);
}

/// What git is told about a file by its `stat` alone is not enough when the file was changed in the second the index was written in: git compares the
/// modified time of the INDEX FILE with the file's, and reads the file's bytes for a file that is not older (the racily clean entry). The index that
/// [`worktree::load`] gives its `git diff` is a copy: a copy that has the time it was made at is an index written after the change, which says the file
/// is clean, so a rewrite of the same length within the second of the commit was a file the probe listed and the load did not show.
#[test]
fn a_file_rewritten_in_the_second_the_index_was_written_is_in_the_load_as_it_is_in_the_probe() {
    let repo = make_repo();
    let r = &repo.path;
    // The change time cannot be put back, so git is told to leave it out of what it compares: what is left of the stat data of the rewrite is the recorded one.
    git(r, &["config", "core.trustctime", "false"]);
    let then = SystemTime::now() - Duration::from_secs(3600);
    let original = lines("a", 10);
    rewrite_at(&r.join("a.txt"), &original, then);
    let head = commit_all(r, "base");
    let rewritten = original.replace("a 3\n", "c 3\n").replace("a 4\n", "c 4\n");
    assert_eq!(rewritten.len(), original.len());
    rewrite_at(&r.join("a.txt"), &rewritten, then);
    // The index as git wrote it in the second the file was modified in (the entry is of that second, and it is not smudged: the file was older than the index).
    set_mtime(&r.join(".git/index"), then);
    assert!(status(r).contains(" a.txt"), "git sees the rewrite, by the bytes: {}", status(r));

    let probe = worktree::probe(r).expect("probe");
    assert_eq!((probe.files, probe.additions, probe.deletions), (1, 2, 2));
    let loaded = worktree::load(r, &head).expect("load");
    let seen: Vec<(&str, u32, u32)> = loaded.index.files.iter().map(|f| (f.path.as_str(), f.additions, f.deletions)).collect();
    assert_eq!(seen, [("a.txt", 2, 2)], "the load shows the file the probe counted");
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

#[test]
fn the_status_of_a_folder_has_a_letter_for_each_kind_of_change_and_never_writes_to_the_repository() {
    use rundr_explain::worktree::{Changed, Letter};
    let repo = make_repo();
    write(&repo.path, "keep.txt", "keep\n");
    write(&repo.path, "edit.txt", "one\n");
    write(&repo.path, "gone.txt", "gone\n");
    write(&repo.path, "old-name.txt", "a body long enough to be seen as the same file after a move\n");
    write(&repo.path, "sub/inner.txt", "inner\n");
    write(&repo.path, ".gitignore", "*.log\n");
    commit_all(&repo.path, "base");
    write(&repo.path, "edit.txt", "two\n");
    fs::remove_file(repo.path.join("gone.txt")).expect("remove");
    git(&repo.path, &["mv", "old-name.txt", "new-name.txt"]);
    write(&repo.path, "staged.txt", "staged\n");
    git(&repo.path, &["add", "staged.txt"]);
    write(&repo.path, "fresh.txt", "fresh\n");
    write(&repo.path, "dir/one.txt", "1\n");
    write(&repo.path, "dir/two.txt", "2\n");
    write(&repo.path, "ignored.log", "x\n");
    write(&repo.path, "sub/inner.txt", "inner, edited\n");
    let before = snapshot(&repo.path);
    let found = worktree::status(&repo.path).expect("status");
    let of = |p: &str| found.iter().find(|c| c.path == p).map(|c| c.letter);
    assert_eq!(of("edit.txt"), Some(Letter::Modified));
    assert_eq!(of("gone.txt"), Some(Letter::Deleted));
    assert_eq!(of("new-name.txt"), Some(Letter::Renamed), "{found:?}");
    assert_eq!(of("staged.txt"), Some(Letter::Added));
    assert_eq!(of("fresh.txt"), Some(Letter::Untracked));
    assert_eq!(of("dir/"), Some(Letter::Untracked), "a folder of untracked files is one entry: {found:?}");
    assert_eq!(of("sub/inner.txt"), Some(Letter::Modified));
    assert_eq!(of("keep.txt"), None, "unchanged");
    assert_eq!(of("ignored.log"), None, "ignored");
    assert_eq!(snapshot(&repo.path), before, "a status writes nothing under .git");
    // From a folder of the repository: its own paths, relative to it, and nothing outside it.
    let inside = worktree::status(&repo.path.join("sub")).expect("status in sub");
    assert_eq!(inside, vec![Changed { path: "inner.txt".into(), letter: Letter::Modified }]);
    // Not a repository: an error, which a caller takes as "no status".
    let plain = common::temp_dir();
    assert!(worktree::status(&plain.path).is_err());
}
