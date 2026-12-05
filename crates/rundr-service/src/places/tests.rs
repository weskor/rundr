//! What the places say, over a git that is a table. Nothing here starts a program.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rundr_board::{Place, Ms};
use rundr_core::git::RanBytes;

use super::compute::{Ask, Probe, Read, Want, Why, compute};

pub(super) const LOCKLESS: &str = "--no-optional-locks";

/// A checkout the fake git knows: which repository, which refs exist (and whether the base is in them), what each read says.
#[derive(Clone)]
pub(super) struct Tree {
    pub common: &'static str,
    pub refs: Vec<(&'static str, bool)>,
    pub fold: bool,
    pub filters: Vec<&'static str>,
    pub committed: Vec<u8>,
    pub staged: Vec<u8>,
    pub unstaged: Vec<u8>,
    pub untracked: Vec<u8>,
}

pub(super) fn tree(common: &'static str) -> Tree {
    Tree { common, refs: vec![("refs/heads/main", true)], fold: false, filters: vec![], committed: vec![], staged: vec![], unstaged: vec![], untracked: vec![] }
}

#[derive(Default)]
pub(super) struct Fake {
    /// Folder asked about → its checkout's top.
    pub folders: BTreeMap<String, String>,
    pub trees: BTreeMap<String, Tree>,
    /// Folders whose git runs never answer (a hang that was killed).
    pub silent: Vec<String>,
    pub calls: Mutex<Vec<(String, Vec<String>, Duration)>>,
}

impl Fake {
    pub fn tree(mut self, folder: &str, top: &str, tree: Tree) -> Fake {
        self.trees.insert(top.into(), tree);
        self.folder(folder, top)
    }

    /// Another folder inside a checkout.
    pub fn folder(mut self, folder: &str, top: &str) -> Fake {
        self.folders.insert(folder.into(), top.into());
        self
    }

    pub fn calls(&self) -> Vec<(String, Vec<String>)> {
        self.calls.lock().unwrap().iter().map(|(c, a, _)| (c.clone(), a.clone())).collect()
    }

    pub fn count(&self, command: &str) -> usize {
        self.calls().iter().filter(|(_, a)| command_of(a) == command).count()
    }
}

/// The git command of an argv: the first word that is not an option, a `-c` setting or the value of one.
fn command_of(args: &[String]) -> &str {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-c" {
            it.next();
        } else if !a.starts_with('-') {
            return a;
        }
    }
    panic!("no command in {args:?}")
}

fn out(code: i32, stdout: impl Into<Vec<u8>>, stderr: &str) -> Option<RanBytes> {
    Some(RanBytes { code: Some(code), stdout: stdout.into(), stderr: stderr.into() })
}

impl Probe for Fake {
    fn git(&self, cwd: &Path, args: &[&str], within: Duration) -> Option<RanBytes> {
        let cwd = cwd.to_str().unwrap();
        let argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        self.calls.lock().unwrap().push((cwd.to_owned(), argv.clone(), within));
        // The module only reads: these commands, none with a word that writes a file or reaches a remote, every one without optional locks.
        assert_eq!(args[0], LOCKLESS, "{args:?}");
        let command = command_of(&argv);
        assert!(["rev-parse", "config", "for-each-ref", "merge-base", "hash-object", "diff-tree", "diff-index", "diff-files", "ls-files"].contains(&command), "a git command that is not a read: {args:?}");
        assert!(!args.iter().any(|a| a.starts_with("--output") || a.starts_with("--no-index") || ["-w", "--refresh", "--really-refresh", "--ext-diff", "--textconv"].contains(a)), "{args:?}");
        if command.starts_with("diff-") {
            // No file of the worktree decides a diff: no attributes, no external program, no filter of the config, nothing of a submodule.
            let from = args.iter().position(|a| *a == command).unwrap();
            assert!(args[..from].contains(&"--attr-source=emptytree") && args[..from].windows(2).any(|w| w == ["-c", "core.attributesFile=/dev/null"]), "{args:?}");
            assert!(["--no-ext-diff", "--no-textconv", "--ignore-submodules=all"].iter().all(|f| args[from..].contains(f)), "{args:?}");
            assert_eq!(args.last(), Some(&"--"));
        }
        if self.silent.iter().any(|s| s == cwd) {
            return None;
        }
        let tree_of = |top: &str| self.trees.get(top).unwrap_or_else(|| panic!("a command ran in {top}, which is not a checkout's top"));
        if command == "rev-parse" {
            let Some(top) = self.folders.get(cwd) else { return out(128, "", &format!("fatal: cannot change to '{cwd}': No such file or directory\n")) };
            return match args[2..] {
                ["--path-format=absolute", "--git-common-dir"] => out(0, format!("{}\n", tree_of(top).common), ""),
                ["--show-toplevel"] => out(0, format!("{top}\n"), ""),
                _ => panic!("{args:?}"),
            };
        }
        let tree = tree_of(cwd);
        match command {
            "config" if args[2..] == ["--type=bool", "--get", "core.ignorecase"] => {
                if tree.fold { out(0, "true\n", "") } else { out(1, "", "") }
            }
            "config" => {
                assert_eq!(args[2..], ["-z", "--name-only", "--get-regexp", "^filter\\."]);
                if tree.filters.is_empty() {
                    return out(1, "", "");
                }
                out(0, tree.filters.iter().flat_map(|n| [format!("filter.{n}.clean\0"), format!("filter.{n}.smudge\0")]).collect::<String>(), "")
            }
            "for-each-ref" => {
                assert_eq!(args[2], "--format=%(refname)");
                let (contains, patterns) = if args[3] == "--contains" { (true, &args[5..]) } else { (false, &args[3..]) };
                let held = tree.refs.iter().filter(|(r, has)| patterns.contains(r) && (!contains || *has));
                out(0, held.map(|(r, _)| format!("{r}\n")).collect::<String>(), "")
            }
            "merge-base" => {
                assert_eq!(args[2], "HEAD");
                let asked = &args[3..];
                assert!(!asked.is_empty() && asked.iter().all(|r| tree.refs.iter().any(|(have, _)| have == r)), "a ref that does not exist was asked: {args:?}");
                out(0, "basesha\n", "")
            }
            "hash-object" => {
                assert_eq!(args[2..], ["-t", "tree", "--stdin"]);
                out(0, "emptytree\n", "")
            }
            "diff-tree" => {
                assert!(args.windows(3).any(|w| w == ["basesha", "HEAD", "--"]), "{args:?}");
                for flag in ["-r", "--numstat", "-M", "-z"] {
                    assert!(args.contains(&flag), "{args:?}");
                }
                out(0, tree.committed.clone(), "")
            }
            "diff-index" => {
                assert!(args.windows(3).any(|w| w == ["--cached", "-r", "--name-status"]) && args.windows(2).any(|w| w == ["HEAD", "--"]), "{args:?}");
                out(0, tree.staged.clone(), "")
            }
            "diff-files" => {
                assert!(args.contains(&"--name-status") && args.contains(&"-z"), "{args:?}");
                out(0, tree.unstaged.clone(), "")
            }
            _ => {
                assert_eq!(args[2..], ["--others", "--exclude-standard", "-z"]);
                out(0, tree.untracked.clone(), "")
            }
        }
    }
}

/// `-z` numstat for plain entries: `(insertions, deletions, path)`.
pub(super) fn stat(entries: &[(&str, &str, &str)]) -> Vec<u8> {
    entries.iter().flat_map(|(i, d, p)| format!("{i}\t{d}\t{p}\0").into_bytes()).collect()
}

/// `-z` name-status: each entry is the status and then its paths.
pub(super) fn status(entries: &[&[&str]]) -> Vec<u8> {
    entries.iter().flat_map(|e| e.iter().flat_map(|w| format!("{w}\0").into_bytes())).collect()
}

pub(super) fn names(names: &[&str]) -> Vec<u8> {
    names.iter().flat_map(|n| format!("{n}\0").into_bytes()).collect()
}

pub(super) fn want(task: &str, folder: &str) -> Want {
    Want { task: task.into(), folder: folder.into(), branch: Some(format!("work-{task}")) }
}

const NOW: Ms = 1_000;

fn far() -> Instant {
    Instant::now() + Duration::from_secs(3600)
}

pub(super) fn run(probe: &dyn Probe, wants: &[Want]) -> Read {
    run_with(probe, wants, far(), &[], &BTreeSet::new())
}

pub(super) fn run_with(probe: &dyn Probe, wants: &[Want], deadline: Instant, last: &[Place], held: &BTreeSet<String>) -> Read {
    compute(&Ask { probe, now: NOW, deadline, last, held }, wants)
}

pub(super) fn place<'a>(places: &'a [Place], task: &str) -> &'a Place {
    places.iter().find(|p| p.task == task).unwrap()
}

fn overlap_files(p: &Place, other: &str) -> (Vec<String>, u32) {
    p.overlaps.iter().find(|o| o.task == other).map(|o| (o.files.clone(), o.more)).unwrap_or_default()
}

fn a(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn one_task_counts_the_commits_and_names_what_is_not_committed_and_asks_git_only_to_read() {
    let t = Tree {
        committed: stat(&[("3", "1", "src/a.rs"), ("-", "-", "logo.png"), ("0", "7", "gone.rs")]),
        staged: status(&[&["A", "new.rs"], &["M", "src/a.rs"]]),
        unstaged: status(&[&["M", "src/a.rs"], &["D", "gone.rs"], &["M", "other.rs"]]),
        untracked: names(&["notes.md", "blob.bin"]),
        ..tree("/r/.git")
    };
    let fake = Fake::default().tree("/w/a", "/w/a", t);
    let read = run(&fake, &[want("1", "/w/a")]);
    assert!(read.skipped.is_empty());
    // Files: the three committed, new.rs, other.rs, notes.md, blob.bin. Lines are the commits' only. Not committed: new.rs, src/a.rs, gone.rs, other.rs, notes.md, blob.bin.
    assert_eq!(
        read.places,
        [Place { task: "1".into(), folder: "/w/a".into(), branch: Some("work-1".into()), base: "main".into(), files: 7, insertions: 3, deletions: 8, uncommitted: 6, more_untracked: false, at: NOW, overlaps: vec![] }]
    );
    let guard = ["--attr-source=emptytree", "-c", "core.attributesFile=/dev/null"];
    let diff = |rest: &[&str]| a(&[&[LOCKLESS], &guard[..], rest].concat());
    assert_eq!(
        fake.calls(),
        [
            ("/w/a".into(), a(&[LOCKLESS, "rev-parse", "--path-format=absolute", "--git-common-dir"])),
            ("/w/a".into(), a(&[LOCKLESS, "rev-parse", "--show-toplevel"])),
            ("/w/a".into(), a(&[LOCKLESS, "config", "--type=bool", "--get", "core.ignorecase"])),
            ("/w/a".into(), a(&[LOCKLESS, "for-each-ref", "--format=%(refname)", "refs/remotes/origin/main", "refs/heads/main", "refs/remotes/origin/master", "refs/heads/master"])),
            ("/w/a".into(), a(&[LOCKLESS, "merge-base", "HEAD", "refs/heads/main"])),
            ("/w/a".into(), a(&[LOCKLESS, "for-each-ref", "--format=%(refname)", "--contains", "basesha", "refs/heads/main"])),
            ("/w/a".into(), a(&[LOCKLESS, "hash-object", "-t", "tree", "--stdin"])),
            ("/w/a".into(), a(&[LOCKLESS, "config", "-z", "--name-only", "--get-regexp", "^filter\\."])),
            ("/w/a".into(), diff(&["diff-tree", "-r", "--numstat", "-M", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "basesha", "HEAD", "--"])),
            ("/w/a".into(), diff(&["diff-index", "--cached", "-r", "--name-status", "-M", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "HEAD", "--"])),
            ("/w/a".into(), diff(&["diff-files", "--name-status", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "--"])),
            ("/w/a".into(), a(&[LOCKLESS, "ls-files", "--others", "--exclude-standard", "-z"])),
        ]
    );
}

#[test]
fn the_base_is_the_nearest_commit_to_head_among_origins_branch_and_the_local_one() {
    // The local main is ahead of a stale origin/main: the commit is in main only, so main is the base's name.
    let ahead = Tree { refs: vec![("refs/remotes/origin/main", false), ("refs/heads/main", true), ("refs/heads/master", true)], ..tree("/r/.git") };
    let fake = Fake::default().tree("/w/a", "/w/a", ahead);
    assert_eq!(run(&fake, &[want("1", "/w/a")]).places[0].base, "main");
    let merge_bases: Vec<Vec<String>> = fake.calls().into_iter().filter(|(_, args)| command_of(args) == "merge-base").map(|(_, a)| a).collect();
    assert_eq!(merge_bases, [a(&[LOCKLESS, "merge-base", "HEAD", "refs/remotes/origin/main", "refs/heads/main"])], "both asked together; master is not asked while main answers");
    let origin = Tree { refs: vec![("refs/remotes/origin/main", true), ("refs/heads/main", true)], ..tree("/r/.git") };
    assert_eq!(run(&Fake::default().tree("/w/a", "/w/a", origin), &[want("1", "/w/a")]).places[0].base, "origin/main");
    let old = Tree { refs: vec![("refs/heads/master", true)], ..tree("/r/.git") };
    assert_eq!(run(&Fake::default().tree("/w/a", "/w/a", old), &[want("1", "/w/a")]).places[0].base, "master");
}

#[test]
fn two_worktrees_of_one_repository_overlap_in_the_files_both_changed_committed_or_not() {
    let fake = Fake::default()
        .tree("/w/a", "/w/a", Tree { committed: stat(&[("1", "0", "src/lib.rs"), ("2", "0", "src/a.rs")]), untracked: names(&["only-a.txt", "shared.txt"]), ..tree("/r/.git") })
        .tree("/w/b", "/w/b", Tree { unstaged: status(&[&["M", "src/lib.rs"]]), staged: status(&[&["A", "src/b.rs"]]), untracked: names(&["shared.txt"]), ..tree("/r/.git") })
        .tree("/w/c", "/w/c", Tree { committed: stat(&[("1", "1", "README.md")]), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b"), want("3", "/w/c")]);
    assert_eq!(overlap_files(place(&read.places, "1"), "2"), (vec!["shared.txt".to_owned(), "src/lib.rs".to_owned()], 0));
    assert_eq!(overlap_files(place(&read.places, "2"), "1"), (vec!["shared.txt".to_owned(), "src/lib.rs".to_owned()], 0));
    assert!(place(&read.places, "3").overlaps.is_empty() && place(&read.places, "1").overlaps.len() == 1, "{:?}", read.places);
}

#[test]
fn a_file_renamed_in_one_worktree_and_edited_under_its_old_name_in_another_is_an_overlap() {
    let committed_rename = [stat(&[("2", "2", "other.rs")]), b"0\t0\t\0src/old.rs\0src/new.rs\0".to_vec()].concat();
    let fake = Fake::default()
        .tree("/w/a", "/w/a", Tree { committed: committed_rename, ..tree("/r/.git") })
        .tree("/w/b", "/w/b", Tree { unstaged: status(&[&["M", "src/old.rs"]]), ..tree("/r/.git") })
        .tree("/w/c", "/w/c", Tree { staged: status(&[&["R100", "src/x.rs", "src/y.rs"]]), ..tree("/r/.git") })
        .tree("/w/d", "/w/d", Tree { unstaged: status(&[&["M", "src/x.rs"]]), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b"), want("3", "/w/c"), want("4", "/w/d")]);
    assert_eq!(place(&read.places, "1").files, 2, "a rename is one file");
    assert_eq!(overlap_files(place(&read.places, "1"), "2").0, ["src/old.rs"]);
    assert_eq!(overlap_files(place(&read.places, "2"), "1").0, ["src/old.rs"]);
    assert_eq!((place(&read.places, "3").files, place(&read.places, "3").uncommitted), (1, 1), "a staged rename is one file too");
    assert_eq!(overlap_files(place(&read.places, "3"), "4").0, ["src/x.rs"], "a staged rename names both paths");
}

#[test]
fn tasks_in_one_folder_share_it_and_do_not_overlap() {
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/r/.git") }).folder("/w/a/sub", "/w/a");
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/a"), want("3", "/w/a/sub")]);
    assert_eq!(read.places.len(), 3);
    assert!(read.places.iter().all(|p| p.overlaps.is_empty() && p.files == 1), "{:?}", read.places);
    assert_eq!(fake.count("diff-tree"), 1, "the checkout is read once");
}

#[test]
fn another_repository_with_the_same_file_name_is_no_overlap() {
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/r/.git") }).tree("/x/a", "/x/a", Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/x/.git") });
    assert!(run(&fake, &[want("1", "/w/a"), want("2", "/x/a")]).places.iter().all(|p| p.overlaps.is_empty()));
}

#[test]
fn a_folder_that_is_gone_or_has_no_base_gets_no_place_and_one_that_does_not_answer_keeps_its_last() {
    let nobase = Tree { refs: vec![], ..tree("/r/.git") };
    let mut fake = Fake::default().tree("/w/ok", "/w/ok", Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/r/.git") }).tree("/w/nobase", "/w/nobase", nobase).tree("/w/hang", "/w/hang", tree("/r/.git"));
    fake.silent.push("/w/hang".into());
    let wants = [want("1", "/w/ok"), want("2", "/w/gone"), want("3", "/w/nobase"), want("4", "/w/hang"), want("5", "/w/gone"), want("6", "/w/new-hang")];
    let before = Place { task: "4".into(), folder: "/w/hang".into(), base: "main".into(), files: 9, at: 5, ..Place::default() };
    let elsewhere = Place { task: "4".into(), folder: "/w/other".into(), files: 1, ..Place::default() };
    let read = run_with(&fake, &wants, far(), &[before.clone(), elsewhere], &BTreeSet::new());
    assert_eq!(read.places.iter().map(|p| (p.task.as_str(), p.at)).collect::<Vec<_>>(), [("1", NOW), ("4", 5)], "the hang keeps what it said, with the time it was read");
    assert_eq!(read.places[1], before);
    let said: Vec<(&str, Why, &str)> = read.skipped.iter().map(|s| (s.folder.as_str(), s.why, s.says.as_str())).collect();
    assert_eq!(
        said,
        [
            ("/w/gone", Why::Said, "fatal: cannot change to '/w/gone': No such file or directory"),
            ("/w/nobase", Why::Said, "no base: HEAD shares no history with refs/remotes/origin/main, refs/heads/main, refs/remotes/origin/master, refs/heads/master"),
            ("/w/hang", Why::Silent, "git gave no answer"),
            ("/w/new-hang", Why::Said, "fatal: cannot change to '/w/new-hang': No such file or directory"),
        ],
        "one entry per folder"
    );
    assert_eq!(read.silent, BTreeSet::from(["/w/hang".to_owned()]));
    assert_eq!(read.read, BTreeSet::from(["/w/ok".to_owned()]));
}

#[test]
fn a_refresh_that_ran_out_of_time_or_a_folder_under_a_wait_keeps_the_last_places_and_asks_git_nothing() {
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/r/.git") }).tree("/w/b", "/w/b", tree("/r/.git"));
    let last = [Place { task: "1".into(), folder: "/w/a".into(), files: 4, at: 7, ..Place::default() }, Place { task: "2".into(), folder: "/w/b".into(), files: 2, at: 8, ..Place::default() }];
    let wants = [want("1", "/w/a"), want("2", "/w/b")];
    let late = run_with(&fake, &wants, Instant::now(), &last, &BTreeSet::new());
    assert_eq!(late.places, last, "no time: both kept");
    assert!(late.skipped.iter().all(|s| s.why == Why::Late) && late.silent.is_empty() && late.read.is_empty());
    assert!(fake.calls().is_empty(), "no command starts after the deadline");
    let held = BTreeSet::from(["/w/b".to_owned()]);
    let read = run_with(&fake, &wants, far(), &last, &held);
    assert_eq!((read.places[0].files, read.places[0].at, read.places[1].clone()), (1, NOW, last[1].clone()));
    assert!(read.skipped.iter().all(|s| s.folder == "/w/b" && s.why == Why::Held), "{:?}", read.skipped);
    assert!(fake.calls().iter().all(|(cwd, _)| cwd == "/w/a"), "the folder under a wait is not asked");
}

#[test]
fn every_command_is_given_the_time_the_refresh_has_left() {
    let fake = Fake::default().tree("/w/a", "/w/a", tree("/r/.git"));
    run_with(&fake, &[want("1", "/w/a")], Instant::now() + Duration::from_secs(5), &[], &BTreeSet::new());
    let given: Vec<Duration> = fake.calls.lock().unwrap().iter().map(|(_, _, d)| *d).collect();
    assert!(!given.is_empty() && given.iter().all(|d| *d <= Duration::from_secs(5)), "{given:?}");
}

#[test]
fn only_ten_common_files_are_named_and_the_rest_counted() {
    let many: Vec<String> = (1..=13).map(|n| format!("f{n:02}.rs")).collect();
    let entries: Vec<(&str, &str, &str)> = many.iter().rev().map(|f| ("1", "0", f.as_str())).collect();
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { committed: stat(&entries), ..tree("/r/.git") }).tree("/w/b", "/w/b", Tree { committed: stat(&entries), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b")]);
    let (files, more) = overlap_files(place(&read.places, "1"), "2");
    assert_eq!(files, many[..10]);
    assert_eq!(more, 3);
}

#[test]
fn untracked_names_stop_at_two_thousand_and_say_so() {
    let many: Vec<String> = (0..2_005).map(|n| format!("n{n}.txt")).collect();
    let all: Vec<&str> = many.iter().map(String::as_str).collect();
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { untracked: names(&all), ..tree("/r/.git") }).tree("/w/b", "/w/b", Tree { untracked: names(&all[..2_000]), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b")]);
    assert_eq!((read.places[0].files, read.places[0].uncommitted, read.places[0].more_untracked), (2_000, 2_000, true));
    assert_eq!((read.places[1].files, read.places[1].more_untracked), (2_000, false), "exactly the cap is not more");
}

#[test]
fn names_with_spaces_line_breaks_and_bytes_that_are_not_text_stay_what_they_are() {
    let odd = "dir/two words.rs";
    let committed = [stat(&[("1", "0", odd)]), b"0\t0\t\0old\nname.rs\0new name.rs\0".to_vec()].concat();
    let others = ["line\nbreak.txt", "tab\there.txt"];
    let fake = Fake::default()
        .tree("/w/a", "/w/a", Tree { committed, untracked: names(&others), ..tree("/r/.git") })
        .tree("/w/b", "/w/b", Tree { committed: stat(&[("1", "0", odd), ("1", "0", "old\nname.rs")]), untracked: names(&others), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b")]);
    assert_eq!(place(&read.places, "1").files, 4);
    assert_eq!(overlap_files(place(&read.places, "1"), "2").0, ["dir/two words.rs", "line\nbreak.txt", "old\nname.rs", "tab\there.txt"]);
    // Two names that differ only in bytes that are not UTF-8 are two names, not one.
    let bytes = |last: u8| [b"1\t0\tdir/".to_vec(), vec![0xff, last], b"\0".to_vec()].concat();
    let fake = Fake::default().tree("/w/a", "/w/a", Tree { committed: bytes(b'1'), ..tree("/r/.git") }).tree("/w/b", "/w/b", Tree { committed: bytes(b'2'), ..tree("/r/.git") }).tree("/w/c", "/w/c", Tree { committed: bytes(b'1'), ..tree("/r/.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/b"), want("3", "/w/c")]);
    assert!(overlap_files(place(&read.places, "1"), "2").0.is_empty());
    assert_eq!(overlap_files(place(&read.places, "1"), "3").0.len(), 1);
}

#[test]
fn a_checkout_whose_path_holds_a_line_break_is_read_whole() {
    let fake = Fake::default().tree("/w/a", "/w/a\nb", Tree { committed: stat(&[("1", "0", "x.rs")]), ..tree("/r\n.git") }).tree("/w/c", "/w/c", Tree { committed: stat(&[("1", "0", "x.rs")]), ..tree("/r\n.git") });
    let read = run(&fake, &[want("1", "/w/a"), want("2", "/w/c")]);
    assert_eq!(overlap_files(place(&read.places, "1"), "2").0, ["x.rs"], "the same repository, whose path has a line break");
}

#[test]
fn on_a_repository_that_ignores_case_names_that_differ_in_case_are_one_file() {
    let side = |fold: bool, name: &'static str| Tree { fold, untracked: names(&[name]), ..tree("/r/.git") };
    let wants = [want("1", "/w/a"), want("2", "/w/b")];
    let fold = Fake::default().tree("/w/a", "/w/a", side(true, "docs/Notes.md")).tree("/w/b", "/w/b", side(true, "docs/notes.md"));
    assert_eq!(overlap_files(&run(&fold, &wants).places[0], "2").0, ["docs/Notes.md"], "named as the place's own checkout spells it");
    let exact = Fake::default().tree("/w/a", "/w/a", side(false, "docs/Notes.md")).tree("/w/b", "/w/b", side(false, "docs/notes.md"));
    assert!(run(&exact, &wants).places[0].overlaps.is_empty());
}

#[test]
fn a_filter_the_config_names_is_switched_off_for_the_diffs_and_one_that_cannot_be_is_no_read() {
    let t = Tree { filters: vec!["lfs", "a.b"], ..tree("/r/.git") };
    let fake = Fake::default().tree("/w/a", "/w/a", t);
    run(&fake, &[want("1", "/w/a")]);
    let diffs: Vec<Vec<String>> = fake.calls().into_iter().filter(|(_, a)| command_of(a).starts_with("diff-")).map(|(_, a)| a).collect();
    assert_eq!(diffs.len(), 3);
    for argv in diffs {
        for name in ["lfs", "a.b"] {
            for setting in ["clean=", "process=", "required=false"] {
                assert!(argv.windows(2).any(|w| w[0] == "-c" && w[1] == format!("filter.{name}.{setting}")), "{name} {setting} in {argv:?}");
            }
        }
    }
    let odd = Tree { filters: vec!["x=y"], ..tree("/r/.git") };
    let fake = Fake::default().tree("/w/a", "/w/a", odd);
    let read = run(&fake, &[want("1", "/w/a")]);
    assert!(read.places.is_empty() && read.skipped[0].says.contains("cannot carry"), "{:?}", read.skipped);
    assert_eq!(fake.count("diff-tree") + fake.count("diff-files") + fake.count("diff-index"), 0, "no diff runs where a filter could not be switched off");
}
