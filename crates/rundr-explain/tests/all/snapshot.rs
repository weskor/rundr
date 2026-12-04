//! Snapshots of a working tree and what changed since, over real temp repositories: that taking and reading them writes nothing to the repository, what the
//! diff "snapshot to now" holds, and what the caps leave out.
use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::{commit_all, git, lines, make_repo, temp_dir, write};
use rundr_explain::model::FileStatus;
use rundr_explain::snapshot::{self, Form, Kind, KEEP_FILE_MAX, KEPT, KEPT_SEND};
use sha1::{Digest, Sha1};

/// Every file under `dir` with its length, modified time and a hash of its bytes (the repository's whole state when `dir` is `.git`).
fn state(dir: &Path) -> BTreeMap<String, (u64, u128, String)> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, (u64, u128, String)>) {
        for entry in fs::read_dir(dir).expect("read dir").flatten() {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).expect("meta");
            if meta.is_dir() {
                walk(&path, base, out);
            } else {
                let bytes = if meta.is_file() { fs::read(&path).expect("read") } else { Vec::new() };
                let time = meta.modified().expect("mtime").duration_since(std::time::UNIX_EPOCH).expect("epoch").as_nanos();
                let hash: String = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
                out.insert(path.strip_prefix(base).expect("under base").to_string_lossy().into_owned(), (meta.len(), time, hash));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn set_mtime(path: &Path, then: SystemTime) {
    fs::OpenOptions::new().write(true).open(path).expect("open").set_modified(then).expect("set mtime");
}

/// A repository with a commit, and an agent's work in the middle of it: edits, an added file, a deleted one, a binary.
struct Work {
    repo: common::Temp,
    home: common::Temp,
    head: String,
}

fn work() -> Work {
    let repo = make_repo();
    let home = temp_dir();
    let r = &repo.path;
    write(r, ".gitignore", "ignored.log\n");
    write(r, "a.txt", lines("a", 20));
    write(r, "b.txt", lines("b", 20));
    write(r, "gone.txt", lines("gone", 5));
    write(r, "src/lib.rs", "pub fn lib() {}\n");
    let head = commit_all(r, "base");
    write(r, "a.txt", lines("a", 20).replace("a 5\n", "a five\n"));
    write(r, "fresh.txt", "one\ntwo\nthree\n");
    write(r, "ignored.log", "never kept\n");
    write(r, "image.bin", [1u8, 0, 0, 2]);
    fs::remove_file(r.join("gone.txt")).expect("remove");
    Work { repo, home, head }
}

fn dir_of(w: &Work) -> std::path::PathBuf {
    snapshot::dir_for(&w.home.path, "repo-0123456789abcdef", &w.repo.path.to_string_lossy()).expect("a folder")
}

fn rows(since: &snapshot::Since) -> BTreeMap<String, (FileStatus, u32, u32)> {
    since.index.files.iter().map(|f| (f.path.clone(), (f.status, f.additions, f.deletions))).collect()
}

#[test]
fn taking_and_reading_snapshots_writes_nothing_to_the_repository_or_its_working_tree() {
    let w = work();
    let r = &w.repo.path;
    // A tracked file touched with no change of content: the case in which an ordinary `git diff` or `git status` rewrites the index.
    set_mtime(&r.join("b.txt"), SystemTime::now() + Duration::from_secs(5));
    let (before_git, before_tree) = (state(&r.join(".git")), {
        let mut tree = state(r);
        tree.retain(|k, _| !k.starts_with(".git/"));
        tree
    });
    let before_status = git(r, &["--no-optional-locks", "status", "--porcelain=v2", "--branch", "--untracked-files=all"]);
    let dir = dir_of(&w);
    for n in 0..2 {
        let m = snapshot::take(r, &dir, Kind::Stopped, 1_000 + n).expect("take");
        snapshot::take(r, &dir, Kind::Look, 2_000 + n).expect("take");
        let sent = snapshot::take_for_send(r, &dir, 3_000 + n).expect("take for a send");
        snapshot::load(r, &dir, &sent).expect("load a send's");
        snapshot::load(r, &dir, &m).expect("load");
        snapshot::briefs(&dir);
    }
    let after_git = state(&r.join(".git"));
    let changed: Vec<&String> = after_git.keys().chain(before_git.keys()).filter(|k| after_git.get(*k) != before_git.get(*k)).collect();
    assert!(changed.is_empty(), ".git is the same, byte for byte and time for time (the index included); changed: {changed:?}");
    let mut after_tree = state(r);
    after_tree.retain(|k, _| !k.starts_with(".git/"));
    assert_eq!(after_tree, before_tree, "no file of the working tree was made, changed or touched");
    assert_eq!(git(r, &["--no-optional-locks", "status", "--porcelain=v2", "--branch", "--untracked-files=all"]), before_status);
    assert!(!r.join(".git/index.lock").exists());
    assert!(dir.starts_with(&w.home.path), "what was written is under rundr's own folder");
    assert!(!state(&w.home.path).is_empty());
}

#[test]
fn the_control_of_the_test_above_is_a_setup_where_git_status_does_rewrite_the_index() {
    let w = work();
    let r = &w.repo.path;
    set_mtime(&r.join("b.txt"), SystemTime::now() + Duration::from_secs(5));
    let before = fs::read(r.join(".git/index")).expect("index");
    git(r, &["status", "--porcelain=v2"]);
    assert_ne!(fs::read(r.join(".git/index")).expect("index"), before, "a plain git status refreshed the index: the setup can tell a reader that writes from one that does not");
}

#[test]
fn a_snapshot_records_what_differed_from_head_and_nothing_ignored() {
    let w = work();
    let m = snapshot::take(&w.repo.path, &dir_of(&w), Kind::Stopped, 5_000).expect("take");
    let forms: BTreeMap<String, Form> = m.entries.iter().map(|e| (e.path.clone(), e.form)).collect();
    assert_eq!(
        forms,
        BTreeMap::from([("a.txt".to_owned(), Form::File), ("fresh.txt".to_owned(), Form::File), ("gone.txt".to_owned(), Form::Gone), ("image.bin".to_owned(), Form::File)])
    );
    assert_eq!(m.head, w.head);
    assert!(!m.capped.any());
    let fresh = m.entries.iter().find(|e| e.path == "fresh.txt").expect("entry");
    assert_eq!(fresh.blob.as_deref(), Some(git(&w.repo.path, &["hash-object", "fresh.txt"]).as_str()), "the blob id is the one git gives (made without git)");
    assert!(fresh.kept && dir_of(&w).join("blobs").join(fresh.blob.as_deref().expect("blob")).is_file());
}

#[test]
fn what_changed_since_is_the_edits_made_after_the_snapshot_and_not_the_work_it_holds() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
    let none = snapshot::load(r, &dir, &m).expect("load");
    assert!(none.index.files.is_empty(), "nothing changed since: {:?}", rows(&none));
    // The agent works on: another edit of a file it had edited, an edit of one it had not, the added file grows, the deleted one is back, a new file.
    write(r, "a.txt", lines("a", 20).replace("a 5\n", "a five\n").replace("a 15\n", "a fifteen\n"));
    write(r, "b.txt", lines("b", 20).replace("b 2\n", "b two\n"));
    write(r, "fresh.txt", "one\ntwo\nthree\nfour\n");
    write(r, "gone.txt", lines("gone", 5));
    write(r, "newer.txt", "n\n");
    let since = snapshot::load(r, &dir, &m).expect("load");
    assert_eq!(
        rows(&since),
        BTreeMap::from([
            ("a.txt".to_owned(), (FileStatus::Modified, 1, 1)),
            ("b.txt".to_owned(), (FileStatus::Modified, 1, 1)),
            ("fresh.txt".to_owned(), (FileStatus::Modified, 1, 0)),
            ("gone.txt".to_owned(), (FileStatus::Added, 5, 0)),
            ("newer.txt".to_owned(), (FileStatus::Added, 1, 0)),
        ]),
        "the first edit of a.txt is in the snapshot, so only the second is a change"
    );
    let a = since.index.files.iter().find(|f| f.path == "a.txt").expect("a.txt");
    assert!(a.hunks[0].lines.iter().any(|l| l.text == "a fifteen"), "{:?}", a.hunks[0].lines);
    assert_eq!(a.hunks[0].section, "a 11", "git's default function line: the last line before the hunk that starts with a letter (every line of this text does)");
    // Undoing the agent's edit of a file is a change since too: a.txt back to what HEAD has.
    write(r, "a.txt", lines("a", 20));
    let undone = snapshot::load(r, &dir, &m).expect("load");
    let a = undone.index.files.iter().find(|f| f.path == "a.txt").expect("a.txt");
    assert_eq!((a.additions, a.deletions), (1, 1), "the snapshot had `a five`; HEAD's `a 5` is what it is now");
    assert!(a.hunks[0].lines.iter().any(|l| l.text == "a 5" && l.new_no.is_some()));
}

#[test]
fn a_commit_made_since_changes_nothing_the_disk_does_not_and_moves_the_old_side_for_nothing() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
    write(r, "b.txt", lines("b", 20).replace("b 2\n", "b two\n"));
    commit_all(r, "the agent commits everything");
    let since = snapshot::load(r, &dir, &m).expect("load");
    assert_eq!(rows(&since), BTreeMap::from([("b.txt".to_owned(), (FileStatus::Modified, 1, 1))]), "what was already in the snapshot is not a change just because it was committed");
    assert_ne!(since.head, m.head);
}

#[test]
fn a_symbolic_link_is_its_target_and_is_never_followed() {
    let w = work();
    let r = &w.repo.path;
    let outside = temp_dir();
    write(&outside.path, "secret.txt", "TOP SECRET\n");
    std::os::unix::fs::symlink(outside.path.join("secret.txt"), r.join("escape")).expect("symlink");
    let dir = dir_of(&w);
    let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
    fs::remove_file(r.join("escape")).expect("remove");
    std::os::unix::fs::symlink("a.txt", r.join("escape")).expect("symlink");
    let since = snapshot::load(r, &dir, &m).expect("load");
    assert!(!since.patch.contains("TOP SECRET"), "the file behind the link was read");
    assert!(fs::read_dir(dir.join("blobs")).expect("blobs").flatten().all(|b| !String::from_utf8_lossy(&fs::read(b.path()).expect("read")).contains("TOP SECRET")), "no copy holds what a link points at");
    assert!(since.patch.contains("-") && since.patch.contains("+a.txt"), "{}", since.patch);
}

#[test]
fn a_file_over_the_copy_cap_is_a_row_that_says_so_when_it_changed_and_no_row_when_it_did_not() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    write(r, "wide.txt", "w".repeat(KEEP_FILE_MAX + 10));
    write(r, "huge.txt", "h".repeat(2 * 1024 * 1024 + 10));
    let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
    assert_eq!(m.capped.unkept, 2, "{:?}", m.capped);
    assert!(m.capped.any());
    let wide = m.entries.iter().find(|e| e.path == "wide.txt").expect("entry");
    let huge = m.entries.iter().find(|e| e.path == "huge.txt").expect("entry");
    assert!(!wide.kept && wide.blob.is_some(), "hashed, not copied");
    assert!(!huge.kept && huge.blob.is_none(), "over 2 MB: not even hashed");
    let same = snapshot::load(r, &dir, &m).expect("load");
    assert!(same.index.files.is_empty(), "unchanged files are no rows even when their copies were not kept: {:?}", rows(&same));
    write(r, "wide.txt", "v".repeat(KEEP_FILE_MAX + 10));
    write(r, "huge.txt", "g".repeat(2 * 1024 * 1024 + 10));
    let changed = snapshot::load(r, &dir, &m).expect("load");
    assert_eq!(rows(&changed).keys().map(String::as_str).collect::<Vec<_>>(), ["huge.txt", "wide.txt"]);
    let why = |p: &str| changed.notices.iter().find(|n| n.path == p).map(|n| n.why.clone()).unwrap_or_default();
    assert!(why("wide.txt").starts_with("Changed since the snapshot. Over 512 KB"), "{}", why("wide.txt"));
    assert!(why("huge.txt").contains("no copy was kept") || why("huge.txt").contains("Too large"), "{}", why("huge.txt"));
    assert!(changed.index.files.iter().all(|f| f.hunks.is_empty()), "no lines are shown for a file with no old text");
}

#[test]
fn only_the_last_five_of_each_kind_are_kept_and_a_copy_no_snapshot_names_is_deleted() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    write(r, "keep.txt", "first\n");
    snapshot::take(r, &dir, Kind::Stopped, 1_000).expect("take");
    let first_blob = snapshot::latest(&dir, Kind::Stopped).expect("one").entries.iter().find(|e| e.path == "keep.txt").and_then(|e| e.blob.clone()).expect("blob");
    for n in 1..=KEPT as u64 + 2 {
        write(r, "keep.txt", format!("version {n}\n"));
        snapshot::take(r, &dir, Kind::Stopped, 1_000 + n).expect("take");
    }
    snapshot::take(r, &dir, Kind::Look, 9_000).expect("take");
    let named = |kind: &str| fs::read_dir(&dir).expect("dir").flatten().filter(|e| e.file_name().to_string_lossy().starts_with(kind)).count();
    assert_eq!((named("stopped-"), named("look-")), (KEPT, 1));
    assert!(!dir.join("blobs").join(&first_blob).exists(), "the first version's copy was named by no snapshot left");
    let kept: Vec<String> = fs::read_dir(dir.join("blobs")).expect("blobs").flatten().map(|b| b.file_name().to_string_lossy().into_owned()).collect();
    let latest = snapshot::latest(&dir, Kind::Stopped).expect("latest");
    assert_eq!(latest.taken_at, 1_000 + KEPT as u64 + 2, "the newest is the one that was taken last");
    assert!(latest.entries.iter().filter_map(|e| e.blob.as_ref()).all(|b| kept.contains(b)));
}

/// A send takes the tree as it is, once: two sends with no edit between them point at one snapshot (nothing new is written), an edit makes another, and no more than `KEPT_SEND` are kept with the copies only
/// they used.
#[test]
fn a_send_takes_one_snapshot_for_a_tree_that_did_not_change_and_keeps_the_last_twelve() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    let a = snapshot::take_for_send(r, &dir, 5_000).expect("take");
    let again = snapshot::take_for_send(r, &dir, 6_000).expect("take");
    assert_eq!((again.id.as_str(), again.taken_at), (a.id.as_str(), 5_000), "the same tree is the same snapshot");
    let named = || fs::read_dir(&dir).expect("dir").flatten().filter(|e| e.file_name().to_string_lossy().starts_with("send-")).count();
    assert_eq!(named(), 1, "nothing new was written");
    write(r, "a.txt", "edited between the sends\n");
    let b = snapshot::take_for_send(r, &dir, 7_000).expect("take");
    assert_ne!(b.id, a.id);
    assert_eq!(named(), 2);
    let first_blob = snapshot::find(&dir, &b.id).expect("found").entries.iter().find(|e| e.path == "a.txt").and_then(|e| e.blob.clone()).expect("blob");
    for n in 0..KEPT_SEND as u64 + 3 {
        write(r, "a.txt", format!("version {n}\n"));
        snapshot::take_for_send(r, &dir, 8_000 + n).expect("take");
    }
    assert_eq!(named(), KEPT_SEND, "the bound");
    assert!(snapshot::find(&dir, &a.id).is_none(), "the oldest is gone");
    assert!(!dir.join("blobs").join(&first_blob).exists(), "and a copy only it named");
}

#[test]
fn a_missing_or_unreadable_snapshot_is_none_and_a_lost_copy_is_a_row_that_says_so() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    assert!(snapshot::latest(&dir, Kind::Stopped).is_none() && snapshot::briefs(&dir) == (None, None));
    let m = snapshot::take(r, &dir, Kind::Look, 7_000).expect("take");
    assert_eq!(snapshot::find(&dir, &m.id).map(|f| f.id), Some(m.id.clone()));
    // The copy of a.txt is deleted from rundr's folder (a clean-up of a cache): the file is a row, not a wrong diff.
    let blob = m.entries.iter().find(|e| e.path == "a.txt").and_then(|e| e.blob.clone()).expect("blob");
    fs::remove_file(dir.join("blobs").join(&blob)).expect("remove");
    write(r, "a.txt", "changed again\n");
    let since = snapshot::load(r, &dir, &m).expect("load");
    assert!(since.notices.iter().any(|n| n.path == "a.txt" && n.why.contains("copy of this file is gone")), "{:?}", since.notices);
    // A manifest that cannot be read is no snapshot.
    let name = fs::read_dir(&dir).expect("dir").flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.starts_with("look-")).expect("a manifest");
    fs::write(dir.join(name), "{ not json").expect("write");
    assert!(snapshot::latest(&dir, Kind::Look).is_none());
}

#[test]
fn a_binary_file_and_a_function_line_come_through_the_diff() {
    let w = work();
    let r = &w.repo.path;
    let dir = dir_of(&w);
    write(r, "code.rs", "fn one() {\n    a();\n    b();\n    c();\n    d();\n    e();\n}\n");
    let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
    write(r, "code.rs", "fn one() {\n    a();\n    b();\n    c();\n    d();\n    E();\n}\n");
    write(r, "image.bin", [1u8, 0, 0, 3]);
    let since = snapshot::load(r, &dir, &m).expect("load");
    let code = since.index.files.iter().find(|f| f.path == "code.rs").expect("code.rs");
    assert_eq!(code.hunks[0].section, "fn one() {", "git's default function line: the last line before the hunk that starts with a letter");
    let bin = since.index.files.iter().find(|f| f.path == "image.bin").expect("image.bin");
    assert!(bin.binary && bin.hunks.is_empty());
    assert!(since.notices.iter().any(|n| n.path == "image.bin" && n.why == "Binary file not shown"));
}

#[test]
fn times_read_as_a_person_says_them() {
    // 2024-03-05 14:02:07 UTC, in UTC.
    let at = 1_709_647_327_000u64;
    let hour = 3_600_000u64;
    assert_eq!(snapshot::clock_text(at, at + 2 * hour, true), "14:02");
    assert_eq!(snapshot::clock_text(at, at + 24 * hour, true), "Tue 14:02");
    assert_eq!(snapshot::clock_text(at, at + 8 * 24 * hour, true), "5 Mar, 14:02");
    assert_eq!(snapshot::clock_text(at, at + 10 * hour, true), "Tue 14:02", "past midnight it is yesterday's");
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn more_changed_files_than_a_manifest_holds_are_counted_and_shown_against_head() {
        let w = work();
        let r = &w.repo.path;
        let dir = dir_of(&w);
        for n in 0..(snapshot::FILES_MAX + 7) {
            write(r, &format!("many/f{n:05}.txt"), format!("{n}\n"));
        }
        let m = snapshot::take(r, &dir, Kind::Stopped, 5_000).expect("take");
        assert_eq!(m.entries.len(), snapshot::FILES_MAX);
        assert_eq!(m.capped.files_over, 4 + 7, "the four files of the work and the seven over, in path order: the last ones are the ones left out");
        let since = snapshot::load(r, &dir, &m).expect("load");
        let left_out: Vec<&String> = since.index.files.iter().map(|f| &f.path).collect();
        assert!(left_out.len() >= 11 && left_out.iter().all(|p| !m.entries.iter().any(|e| &e.path == *p)), "only files past the cap are shown: {} rows", left_out.len());
    }
}
