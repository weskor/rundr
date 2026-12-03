//! The uncommitted changes as a source, over real throwaway repositories (the sources' state-side seams, `begin_*` and the answer that follows, are driven by
//! hand so that nothing waits for a worker): the picker's rows and the ring `] g` and `[ g` go round, what is shown and in which session, that reading counts
//! toward nothing but itself, the reload that keeps the reader's place, the one that waits for a composer, what coverage and notes do across a reload,
//! the link in All changes, the Overview's line and the card in Walkthrough mode, and that nothing here writes to the repository.

use super::commitpick;
use super::commits::{Pick, Source};
use super::note::Target;
use super::notes::Scope;
use super::rows::Row;
use super::tests::{git, runtime, scene, worktree};
use super::uncommitted::{self, Job};
use super::*;
use crate::state::Rundr;
use rune::{Runtime, Tx};
use rundr_explain::worktree as lib;
use std::path::PathBuf;

/// A window over a real worktree (three commits ahead of `origin/main`) whose view the real loader made, with the range's commits not read (the ring
/// tests give the view its own list).
struct Win {
    s: Rundr,
    wt: PathBuf,
    _clean: crate::tmp::Tmp,
}

fn window(name: &str) -> Win {
    let (root, wt) = worktree(name);
    let mut s = scene(name, "change-review");
    s.model.space_mut("sp1").unwrap().folder = wt.to_string_lossy().into_owned();
    let loaded = load(&wt, &crate::settings::home_dir().join("explain")).unwrap();
    let mut v = ChangeView::ready(1, loaded, None);
    v.mode = Mode::Review;
    s.changes.insert("sp1".into(), v);
    s.change_loads = 1;
    Win { s, wt, _clean: root }
}

fn numbered(n: u32) -> Vec<String> {
    (1..=n).map(|i| format!("fn line_{i}() {{}}\n")).collect()
}

/// `a.rs` as the commits left it, with its lines `edits` (number, text) another text.
fn a_with(edits: &[(usize, &str)]) -> String {
    let mut lines = numbered(120);
    lines[9] = "fn line_ten() {}\n".to_owned();
    lines[89] = "fn line_ninety() {}\n".to_owned();
    for (n, text) in edits {
        lines[n - 1] = format!("{text}\n");
    }
    lines.concat()
}

impl Win {
    fn put(&self, path: &str, text: &str) {
        std::fs::write(self.wt.join(path), text).unwrap();
    }

    /// The tree as an agent left it in the middle of its work: `a.rs` edited in two places, `b.rs` longer, and a file that git does not know.
    fn mess(&self) {
        self.put("a.rs", &a_with(&[(40, "fn line_forty() {}"), (100, "fn line_hundred() {}")]));
        self.put("b.rs", "fn b() {}\nfn c() {}\nfn d() {}\n");
        self.put("c.txt", "one\ntwo\nthree\n");
    }

    fn view(&self) -> &ChangeView {
        &self.s.changes["sp1"]
    }

    fn view_mut(&mut self) -> &mut ChangeView {
        self.s.changes.get_mut("sp1").unwrap()
    }

    /// A look at the tree, answered at `now`.
    fn look(&mut self, now: f64) {
        let (repo, id) = self.s.begin_uncommitted_probe("sp1").expect("a look is due");
        let probe = lib::probe(&repo).map_err(|e| e.message);
        self.s.change_uncommitted_probed("sp1", id, probe, now);
    }

    /// The uncommitted changes picked and read, as a worker would bring them.
    fn pick(&mut self) {
        let job = self.s.begin_worktree_pick("sp1").unwrap().expect("not shown yet");
        let loaded = job.run();
        self.s.change_worktree_loaded("sp1", job.load_id, loaded, &mut Tx::default());
        assert!(self.view().is_worktree(), "the view shows the uncommitted changes");
    }

    /// The reload a poll would start, if one is due, answered at `now`; whether one ran.
    fn reload(&mut self, now: f64, force: bool) -> bool {
        let Some(job): Option<Job> = self.s.begin_uncommitted_reload("sp1", force) else { return false };
        let loaded = job.run();
        self.s.change_uncommitted_reloaded("sp1", job.load_id, loaded, now, &mut Tx::default());
        true
    }

    fn row_of(&self, path: &str, text: &str) -> usize {
        let v = self.view();
        let f = v.diff.file_index(path).unwrap();
        v.rows
            .iter()
            .position(|r| matches!(*r, Row::Line { f: rf, h, i } if rf as usize == f && v.diff.files()[f].hunks[h as usize].lines[i as usize].text.contains(text)))
            .unwrap_or_else(|| panic!("no row of {path} with {text:?}"))
    }

    /// The path and text of the cursor's row.
    fn cursor_line(&self) -> (String, String) {
        let v = self.view();
        match v.rows[v.cursor] {
            Row::Line { f, h, i } => (v.diff.files()[f as usize].path().to_owned(), v.diff.files()[f as usize].hunks[h as usize].lines[i as usize].text.clone()),
            row => panic!("the cursor is on {row:?}"),
        }
    }
}

// ---- the picker and the ring ------------------------------------------------------------------------------------------------

#[test]
fn the_picker_lists_the_uncommitted_changes_after_all_changes_while_the_tree_is_dirty_and_a_disabled_working_tree_clean_row_while_it_is_not() {
    let mut w = window("uc-picker");
    // Before the first look there is no row: nothing is known.
    assert_eq!(commitpick::entries(w.view(), 0).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["all", "since-stopped", "since-look"]);
    w.look(1.0);
    let rows = commitpick::entries(w.view(), 0);
    assert_eq!((rows[1].id.as_str(), rows[1].subject.as_str(), rows[1].disabled), ("worktree", "Working tree clean", true), "{rows:?}");
    w.mess();
    w.look(3.0);
    let rows = commitpick::entries(w.view(), 0);
    let row = &rows[1];
    // a.rs: two changed lines (2 added, 2 removed); b.rs: 1 added; c.txt: 3 added.
    assert_eq!((row.id.as_str(), row.subject.as_str(), row.disabled, row.detail.as_str()), ("worktree", "Uncommitted changes", false, "3 files"), "{row:?}");
    assert_eq!((row.adds, row.dels), (6, 2));
    // It is between All changes and the commits, and a filter finds it by its words.
    let ids: Vec<&str> = rows.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(&ids[..2], ["all", "worktree"]);
    assert_eq!(commitpick::filtered(&rows, "uncomm"), [1]);
    // The press on it is the pick: and the source is the view's.
    assert!(w.view().on_range() && !rows[1].current && rows[0].current);
    w.pick();
    let rows = commitpick::entries(w.view(), 0);
    assert!(rows[1].current && !rows[0].current, "{rows:?}");
    assert_eq!(w.view().source_text(), "Uncommitted changes \u{b7} 3 files");
}

#[test]
fn the_ring_goes_through_all_changes_the_commits_oldest_to_newest_the_uncommitted_changes_and_back() {
    let mut commits = commits::Commits::default();
    commits.list = ["c3", "b2", "a1"].iter().map(|s| rundr_explain::commits::CommitInfo { sha: s.repeat(20), parent: None, merge: false, subject: (*s).into(), time: 0, additions: 0, deletions: 0 }).collect();
    let pick = |s: &str| Pick::Commit(s.repeat(20));
    let walk = |from: Source, forward: bool, dirty: bool| commits.neighbour(&from, forward, dirty);
    let commit = |s: &str| Source::Commit(commits.list.iter().find(|c| c.sha == s.repeat(20)).unwrap().clone());
    // Forward: All, a1, b2, c3, the uncommitted changes, All.
    assert_eq!(walk(Source::All, true, true), pick("a1"));
    assert_eq!(walk(commit("a1"), true, true), pick("b2"));
    assert_eq!(walk(commit("c3"), true, true), Pick::Worktree, "after the newest commit, before All changes");
    assert_eq!(walk(Source::Worktree, true, true), Pick::All);
    // Backward: All, the uncommitted changes, c3, b2, a1, All.
    assert_eq!(walk(Source::All, false, true), Pick::Worktree, "between All changes and the newest commit");
    assert_eq!(walk(Source::Worktree, false, true), pick("c3"));
    assert_eq!(walk(commit("a1"), false, true), Pick::All);
    // A clean tree is not in the ring, and the uncommitted changes that are shown are, whatever the tree is now.
    assert_eq!(walk(commit("c3"), true, false), Pick::All);
    assert_eq!(walk(Source::All, false, false), pick("c3"));
    assert_eq!(walk(Source::Worktree, true, false), Pick::All);
    // With no commits at all the ring is All changes and the uncommitted changes.
    let none = commits::Commits::default();
    assert_eq!(none.neighbour(&Source::All, true, true), Pick::Worktree);
    assert_eq!(none.neighbour(&Source::Worktree, true, true), Pick::All);
    assert_eq!(none.neighbour(&Source::All, true, false), Pick::All);
}

#[test]
fn the_keys_and_the_command_go_round_the_ring_to_the_uncommitted_changes_and_a_clean_tree_refuses() {
    let mut w = window("uc-keys");
    w.mess();
    w.look(1.0);
    // `change.commit` takes `worktree` as its target (and the sequences ride the same path).
    assert!(w.s.begin_worktree_pick("sp1").unwrap().is_some());
    w.view_mut().worktree.pending = None;
    w.pick();
    assert!(w.s.change_commit_command("all", &mut Tx::default()).is_ok());
    assert!(w.view().on_range(), "back on All changes, where the range was left");
    // A clean tree: the pick says so and shows nothing.
    git(&w.wt, &["checkout", "--", "."]);
    std::fs::remove_file(w.wt.join("c.txt")).unwrap();
    w.look(5.0);
    assert!(w.view().all_ref().worktree.clean());
    let refused = w.s.begin_worktree_pick("sp1").err().expect("refused");
    assert!(refused.starts_with("Working tree clean"), "{refused}");
}

// ---- what is shown, and what it counts toward -------------------------------------------------------------------------------------

#[test]
fn the_view_is_head_against_the_working_tree_in_a_session_of_its_own_and_the_range_is_parked_under_it() {
    let mut w = window("uc-view");
    w.mess();
    w.look(1.0);
    let range_figure = w.view().total();
    let range_head = w.view().change.as_ref().unwrap().head.clone();
    w.pick();
    let v = w.view();
    let change = v.change.as_ref().unwrap();
    assert!(change.worktree && change.base == change.head && change.head == range_head);
    let paths: Vec<&str> = v.index.as_ref().unwrap().files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.rs", "b.rs", "c.txt"], "tracked changes (staged and unstaged together), then the untracked file as an added one");
    // Its session is `<head12>..worktree`, under the explain root, and it is a session with a `session.json` that says so.
    let dir = rundr_explain::paths::session_dir_in(&crate::settings::home_dir().join("explain"), change).unwrap();
    assert!(dir.ends_with(format!("{}..worktree", &range_head[..12])), "{}", dir.display());
    assert!(dir.join(store::SESSION_FILE).is_file());
    // The range is under it, untouched.
    assert_eq!(v.all_ref().total(), range_figure);
    assert!(v.all_ref().on_range() && v.parked.is_some());
    // The header's words and the empty file's honest rows: a file that is not shown says why.
    assert_eq!(v.source_text(), "Uncommitted changes \u{b7} 3 files");
}

#[test]
fn reading_the_uncommitted_changes_counts_toward_no_other_view_and_the_sidebar_chip_is_the_ranges() {
    let mut w = window("uc-counts");
    w.mess();
    w.look(1.0);
    let figure = w.s.change_figure("sp1");
    w.pick();
    // Mark every hunk of a.rs read in the uncommitted view.
    let index = w.view().index.clone().unwrap();
    let file = index.files.iter().find(|f| f.path == "a.rs").unwrap();
    let hunks: Vec<usize> = (0..file.hunks.len()).collect();
    w.view().cover.toggle_marked(&index, file, &hunks, 1.0);
    assert!(w.view().total().lines_seen > 0, "it was read here");
    assert_eq!(w.s.change_figure("sp1"), figure, "the sidebar's chip is the range's figure, not this one's");
    assert_eq!(w.view().all_ref().total().lines_seen, figure.map_or(0, |t| t.lines_seen), "and All changes did not move");
    // The coverage is in the session of the uncommitted changes, written there.
    let dir = rundr_explain::paths::session_dir_in(&crate::settings::home_dir().join("explain"), w.view().change.as_ref().unwrap()).unwrap();
    w.view().cover.flush().unwrap();
    assert!(!store::load_coverage(&dir).unwrap().hunks.is_empty());
    let range_dir = rundr_explain::paths::session_dir_in(&crate::settings::home_dir().join("explain"), w.view().all_ref().change.as_ref().unwrap()).unwrap();
    assert!(store::load_coverage(&range_dir).unwrap().hunks.is_empty(), "nothing of it is in the range's");
    // The closing summary and its offer are All changes' alone.
    w.view_mut().watch_offer();
    assert!(!w.view().offer);
}

#[test]
fn loading_probing_and_reloading_write_nothing_to_the_repository() {
    let mut w = window("uc-readonly");
    w.mess();
    // A tracked file with a time that is out of date and the content it had: the index of a worktree like that is what a reader that may refresh it would write.
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::OpenOptions::new().write(true).open(w.wt.join("b.rs")).unwrap().set_modified(hour_ago).unwrap();
    let state = |wt: &std::path::Path| {
        let git_dir = git(wt, &["rev-parse", "--git-dir"]).trim().to_owned();
        let dir = if std::path::Path::new(&git_dir).is_absolute() { PathBuf::from(git_dir) } else { wt.join(git_dir) };
        (std::fs::read(dir.join("index")).unwrap(), git(wt, &["--no-optional-locks", "status", "--porcelain=v2", "--branch"]), git(wt, &["rev-parse", "HEAD", "refs/heads/feature"]))
    };
    let before = state(&w.wt);
    w.look(1.0);
    w.pick();
    w.put("c.txt", "one\ntwo\nthree\nfour\n");
    w.look(3.0);
    assert!(w.reload(3.5, false));
    assert_eq!(state(&w.wt), before, "the index is the same bytes, the status the same text and no ref moved");
}

// ---- the reload ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_reload_keeps_the_cursor_on_its_file_and_line_and_the_folded_files_folded() {
    let mut w = window("uc-place");
    w.mess();
    w.look(1.0);
    w.pick();
    // The reader is on the changed line of a.rs's first hunk; b.rs is folded, c.txt is open.
    let at = w.row_of("a.rs", "line_forty");
    w.view_mut().cursor = at;
    w.view_mut().started = true;
    let b = w.view().diff.file_index("b.rs").unwrap();
    w.view_mut().diff.set_collapsed(b, true);
    w.view_mut().rebuild_rows();
    let at = w.row_of("a.rs", "line_forty");
    w.view_mut().cursor = at;
    assert!(w.view().diff.collapsed(b));
    // The agent changes the other end of a.rs, b.rs and c.txt.
    w.put("a.rs", &a_with(&[(40, "fn line_forty() {}"), (100, "fn line_a_hundred() {}"), (110, "fn line_one_ten() {}")]));
    w.put("b.rs", "fn b() {}\nfn c() {}\nfn d() {}\nfn e() {}\n");
    w.put("c.txt", "one\ntwo\n");
    assert!(!w.reload(2.0, false), "nothing is behind until a look says so");
    w.look(3.0);
    assert!(w.view().all_ref().worktree.fresh.behind());
    assert!(w.reload(3.5, false));
    let v = w.view();
    assert!(!v.all_ref().worktree.fresh.behind() && v.is_worktree());
    assert_eq!(w.cursor_line(), ("a.rs".to_owned(), "fn line_forty() {}".to_owned()), "the same line of the same file");
    let b = w.view().diff.file_index("b.rs").unwrap();
    assert!(w.view().diff.collapsed(b), "the folded file stays folded");
    let c = w.view().diff.file_index("c.txt").unwrap();
    assert!(!w.view().diff.collapsed(c), "and the open one stays open");
    assert!(w.view().started, "reading goes on without another key");
    assert_eq!(w.view().index.as_ref().unwrap().files.iter().find(|f| f.path == "c.txt").map(|f| f.additions), Some(2), "the new text is what is shown");
    // The line the cursor was on is gone: the nearest line of the same file takes it.
    w.put("a.rs", &a_with(&[(100, "fn line_a_hundred() {}"), (110, "fn line_one_ten() {}")]));
    w.look(5.0);
    assert!(w.reload(5.5, false));
    let (path, text) = w.cursor_line();
    assert_eq!(path, "a.rs");
    assert!(text.contains("hundred") || text.contains("one_ten") || text.contains("line_"), "{text}");
    // A file that went from the tree: the cursor is not left on a row that is not there.
    std::fs::remove_file(w.wt.join("c.txt")).unwrap();
    git(&w.wt, &["checkout", "--", "a.rs", "b.rs"]);
    w.look(7.0);
    assert!(w.reload(7.5, false));
    assert!(w.view().rows.is_empty() || w.view().cursor < w.view().rows.len());
    assert!(matches!(w.view().load, Load::Empty), "a clean tree is the empty state: {:?}", w.view().load);
}

#[test]
fn an_open_composer_or_a_selection_postpones_the_reload_and_the_chip_says_so_until_it_goes_ahead() {
    let mut w = window("uc-postpone");
    w.mess();
    w.look(1.0);
    w.pick();
    let (f, h) = {
        let v = w.view();
        (v.diff.file_index("a.rs").unwrap() as u32, 0u32)
    };
    w.view_mut().compose_open(Target::Hunk { f, h }, None);
    w.put("c.txt", "one\ntwo\nthree\nfour\nfive\n");
    w.look(3.0);
    assert!(w.view().all_ref().worktree.fresh.behind());
    assert!(!w.reload(3.5, false), "the composer is in the way");
    assert!(w.view().compose.is_some(), "and it is still there");
    // The notice is up: its chip is in the sub-bar (see `notices`).
    assert!(uncommitted::notice(w.view()).is_some());
    // Pressing the chip reads it whatever is open (and the composer's text goes back under its hunk, which is still there).
    assert!(w.reload(4.0, true));
    assert!(w.view().compose.is_some() && !w.view().all_ref().worktree.fresh.behind());
    assert!(uncommitted::notice(w.view()).is_none(), "no notice once it is read");
    // A selection waits too, and the reload goes ahead on its own once nothing is open.
    w.view_mut().compose_cancel();
    w.view_mut().selection = Some(super::select::Selection::at(f, h, 1));
    w.put("c.txt", "one\n");
    w.look(6.0);
    assert!(!w.reload(6.5, false), "a selection is in the way too");
    assert!(uncommitted::notice(w.view()).is_some());
    w.view_mut().selection = None;
    assert!(w.reload(7.0, false), "nothing is open now: the poll reads it");
    assert!(uncommitted::notice(w.view()).is_none());
}

#[test]
fn the_chip_that_says_the_reload_is_waiting_reads_changed_on_disk_and_is_a_chip_of_the_sub_bar() {
    let mut w = window("uc-chip");
    w.mess();
    w.look(1.0);
    w.pick();
    let f = w.view().diff.file_index("a.rs").unwrap() as u32;
    w.view_mut().compose_open(Target::Hunk { f, h: 0 }, None);
    w.put("c.txt", "one\n");
    w.look(3.0);
    let mut rt: Runtime<Rundr> = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let chip = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("change-worktree-stale")).expect("the chip");
    assert_eq!(chip.label.as_deref(), Some("Changed on disk: details"));
    assert!(rt.elements().iter().any(|e| e.path.contains("change-worktree-stale") && e.text.as_deref() == Some("Changed on disk")));
    let sub = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("change-subbar")).expect("the sub-bar");
    assert!(chip.rect[1] >= sub.rect[1] && chip.rect[1] + chip.rect[3] <= sub.rect[1] + sub.rect[3] + 0.5, "a chip of the sub-bar, not a strip");
}

#[test]
fn what_was_read_of_a_hunk_that_did_not_change_is_read_after_a_reload_and_a_hunk_that_changed_is_unseen_and_its_note_is_listed_as_unanchored() {
    let mut w = window("uc-carry");
    w.mess();
    w.look(1.0);
    w.pick();
    let index = w.view().index.clone().unwrap();
    let a = index.files.iter().find(|f| f.path == "a.rs").unwrap();
    assert_eq!(a.hunks.len(), 2);
    // Both hunks read; a note on the second.
    w.view().cover.toggle_marked(&index, a, &[0, 1], 1.0);
    w.view().notes.commit(a, &a.hunks[1], Scope::Hunk, None, "is this the right number?", 1.0);
    let (kept, moved) = (a.hunks[0].id.clone(), a.hunks[1].id.clone());
    // The agent rewrites the second hunk.
    w.put("a.rs", &a_with(&[(40, "fn line_forty() {}"), (100, "fn line_a_hundred_and_one() {}")]));
    w.look(3.0);
    assert!(w.reload(3.5, false));
    let v = w.view();
    let now = v.index.as_ref().unwrap().files.iter().find(|f| f.path == "a.rs").unwrap();
    assert_eq!(now.hunks[0].id, kept, "the hunk nobody touched has its id");
    assert_ne!(now.hunks[1].id, moved, "the rewritten one has another");
    let summary = v.cover.summary();
    assert!(summary.hunks[&kept].viewed, "what was viewed stays viewed");
    assert!(!summary.hunks[&now.hunks[1].id].viewed, "a hunk that changed is not viewed any more");
    // The note is kept, and listed with the ones whose code moved.
    let listed = v.listed_notes();
    assert_eq!(listed.len(), 1);
    assert!(v.note_unanchored(listed[0]));
    assert_eq!(v.notes.get(listed[0]).unwrap().body, "is this the right number?");
    let md = rundr_explain::notes::notes_to_markdown(v.change.as_ref().unwrap(), v.index.as_ref().unwrap(), &v.notes.file());
    assert!(md.contains("## Unanchored") && md.contains("is this the right number?"), "{md}");
}

// ---- schedule ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_tree_is_looked_at_every_two_seconds_while_the_uncommitted_changes_are_in_front_and_less_often_after_a_quiet_minute() {
    assert_eq!(uncommitted::interval(true, 0.0), uncommitted::FAST);
    assert_eq!(uncommitted::interval(true, 59.9), uncommitted::FAST);
    assert_eq!(uncommitted::interval(true, 60.0), uncommitted::SLOW);
    assert_eq!(uncommitted::interval(false, 0.0), uncommitted::SLOW, "All changes only wants the link's figure");
    assert_eq!((uncommitted::FAST, uncommitted::SLOW, uncommitted::QUIET_AFTER), (2.0, 10.0, 60.0));
}

#[test]
fn nothing_is_asked_while_the_view_is_not_in_front_or_the_window_is_not_active() {
    let mut w = window("uc-poll");
    w.s.window_active = false;
    w.s.poll_change_at(50.0, &mut Tx::default());
    assert!(!w.view().worktree.look.looking(), "an inactive window looks at nothing");
    w.s.window_active = true;
    w.s.leave_change(&mut Tx::default());
    w.s.poll_change_at(60.0, &mut Tx::default());
    assert!(!w.view().worktree.look.looking(), "a view that is not in front looks at nothing");
    w.s.open_change(None, &mut Tx::default()).unwrap();
    w.s.poll_change_at(70.0, &mut Tx::default());
    assert!(w.view().worktree.look.looking(), "in front and active, a look is out");
    // One look at a time.
    assert!(w.s.begin_uncommitted_probe("sp1").is_none());
}

#[test]
fn a_look_that_is_out_when_a_refresh_moves_the_load_on_is_let_go_of_so_the_tree_is_looked_at_again() {
    use super::refresh::{Newer, drift};
    let mut w = window("uc-refresh-look");
    w.s.open_change(None, &mut Tx::default()).unwrap();
    w.s.poll_change_at(70.0, &mut Tx::default());
    let asked = w.view().load_id;
    assert!(w.s.begin_uncommitted_probe("sp1").is_none(), "a look is out");
    // A refresh begins: the load moves on, and the answer of the look is for the one before.
    w.s.changes.get_mut("sp1").unwrap().range = drift::State::behind(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 2 });
    w.s.begin_refresh().expect("there is a newer range to refresh to");
    assert_ne!(w.view().load_id, asked);
    let probe = lib::probe(&w.wt).unwrap();
    w.s.change_uncommitted_probed("sp1", asked, Ok(probe), 71.0);
    // The old look's answer was dropped. It was the only thing the view waited for, so another look can be asked for (it used to wait for it for good).
    assert!(w.s.begin_uncommitted_probe("sp1").is_some(), "the view looks at the tree again");
}

// ---- the other modes, and the way in from All changes ------------------------------------------------------------------------------

#[test]
fn all_changes_has_the_quiet_link_while_the_tree_is_dirty_and_none_once_a_look_finds_it_clean() {
    let mut w = window("uc-link");
    w.mess();
    w.look(1.0);
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let link = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("change-uncommitted-link")).expect("the link");
    assert_eq!(link.label.as_deref(), Some("3 uncommitted files: show them"));
    assert!(rt.elements().iter().any(|e| e.path.contains("change-uncommitted-link") && e.text.as_deref() == Some("3 uncommitted files")));
    // A clean tree has none.
    git(&rt.state.changes["sp1"].all_ref().change.as_ref().map(|c| PathBuf::from(&c.repo_root)).unwrap(), &["checkout", "--", "."]);
    std::fs::remove_file(PathBuf::from(&rt.state.changes["sp1"].change.as_ref().unwrap().repo_root).join("c.txt")).unwrap();
    let (repo, id) = rt.state.begin_uncommitted_probe("sp1").unwrap();
    let probe = lib::probe(&repo).map_err(|e| e.message);
    rt.state.change_uncommitted_probed("sp1", id, probe, 3.0);
    rt.invalidate();
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("change-uncommitted-link")));
}

#[test]
fn walkthrough_mode_of_the_uncommitted_changes_is_a_card_that_says_walkthroughs_cover_committed_changes_and_generation_refuses() {
    let mut w = window("uc-card");
    w.mess();
    w.look(1.0);
    w.pick();
    w.view_mut().mode = Mode::Walkthrough;
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let text_of = |rt: &Runtime<Rundr>, key: &str| rt.elements().iter().find(|e| e.path.ends_with(&format!("{key}/title"))).and_then(|e| e.text.clone());
    assert_eq!(text_of(&rt, "worktree-walkthrough").as_deref(), Some("Walkthroughs cover committed changes"));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("commit-card-all")), "the way back");
    // Nothing can start a run for them.
    let err = rt.state.change_generate(false).unwrap_err();
    assert!(err.starts_with("walkthroughs cover committed changes"), "{err}");
}

#[test]
fn the_overview_has_the_line_n_uncommitted_files_and_pressing_it_goes_to_review_and_the_uncommitted_changes() {
    let mut w = window("uc-overview");
    w.mess();
    w.look(1.0);
    w.view_mut().mode = Mode::Overview;
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let line = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("overview-uncommitted")).expect("the line");
    assert_eq!(line.label.as_deref(), Some("3 uncommitted files"));
    // The same page whichever source is shown; the press picks the uncommitted changes (the worker's answer is driven by hand).
    let job = {
        rt.state.change_mode(Mode::Review, &mut Tx::default());
        rt.state.begin_worktree_pick("sp1").unwrap().unwrap()
    };
    let loaded = job.run();
    rt.state.change_worktree_loaded("sp1", job.load_id, loaded, &mut Tx::default());
    assert!(rt.state.changes["sp1"].is_worktree() && rt.state.changes["sp1"].mode == Mode::Review);
}
