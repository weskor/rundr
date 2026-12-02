//! Reading one commit at a time: the order `] g` goes in, the filter, what reading a commit does to All changes and back (over the fixture
//! `fixture_commits`, and over a real repository where git decides the origins), notes written in a commit, and a commit that leaves the range.

use super::commitpick::{self, Entry};
use super::commits::{Listing, Pick};
use super::fixture_commits::{A, B, C, HEAD_RS, UTIL_RS};
use super::notes::Scope;
use super::rows::Row;
use super::tests::{git, scene, worktree};
use super::*;
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::model::Marker;

fn at(v: &ChangeView) -> (&str, usize) {
    (v.commit().map_or("all", |c| c.sha.as_str()), v.rows.len())
}

/// The commit shown, or "all".
fn shown(s: &Rundr) -> String {
    s.changes["sp1"].commit().map_or("all".to_owned(), |c| c.sha[..2].to_owned())
}

fn pick(s: &mut Rundr, sha: &str) {
    s.change_pick_source("sp1", Pick::Commit(sha.to_owned()), &mut Tx::default()).unwrap();
}

/// Marks every hunk of every counted file of the view as read, as `M` on each file does.
fn read_everything(v: &mut ChangeView) {
    let index = v.index.clone().unwrap();
    for file in &index.files {
        let hunks: Vec<usize> = (0..file.hunks.len()).collect();
        v.cover.toggle_marked(&index, file, &hunks, 1.0);
    }
}

/// What the poll does for the credits.
fn poll(s: &mut Rundr) {
    for v in s.changes.values_mut() {
        v.all_mut().refresh_credits();
    }
}

fn seen(v: &ChangeView) -> (u32, u32) {
    let t = v.total();
    (t.lines_seen, t.lines_total)
}

fn toasts(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.toast_titles()
}

#[test]
fn a_view_of_the_range_is_all_changes_and_a_commit_parks_it_under_its_own() {
    let mut s = scene("park", "change-commits");
    assert_eq!(shown(&s), "all");
    assert_eq!(s.changes["sp1"].source_text(), "All changes", "the count is the sub-bar's, not the picker's");
    pick(&mut s, B);
    let v = &s.changes["sp1"];
    assert_eq!(shown(&s), "b2");
    assert_eq!(v.source_text(), "2 of 3 \u{b7} Trim the name and add is_empty");
    assert!(v.parked.is_some() && v.all_ref().commit().is_none(), "the range's view is parked under the commit's");
    assert_eq!(v.change.as_ref().unwrap().base, A, "a commit is read against its first parent");
    assert_eq!(v.change.as_ref().unwrap().head, B);
    // The commit's own session: `<parent12>..<sha12>`, made by the store.
    let dir = rundr_explain::paths::session_dir_in(&crate::settings::home_dir().join("explain"), v.change.as_ref().unwrap()).unwrap();
    assert!(dir.ends_with(format!("{}..{}", &A[..12], &B[..12])), "{dir:?}");
    assert!(dir.join(rundr_explain::store::SESSION_FILE).is_file());
    // The merge is read against its first parent too.
    pick(&mut s, C);
    assert_eq!(s.changes["sp1"].change.as_ref().unwrap().base, B);
    assert!(s.changes["sp1"].commit().unwrap().merge);
    // Back to All changes: the parked view is the space's again, where it was left.
    s.change_pick_source("sp1", Pick::All, &mut Tx::default()).unwrap();
    assert!(s.changes["sp1"].parked.is_none() && s.changes["sp1"].commit().is_none());
    assert_eq!(at(&s.changes["sp1"]).0, "all");
}

#[test]
fn next_and_previous_go_from_the_oldest_commit_to_the_newest_and_round_through_all_changes() {
    let mut s = scene("order", "change-commits");
    let mut tx = Tx::default();
    let mut walk = |s: &mut Rundr, forward: bool| {
        s.change_step_commit(forward, &mut tx);
        shown(s)
    };
    // `] g`: All, the oldest (a1), b2, the newest (c3), All again.
    assert_eq!([walk(&mut s, true), walk(&mut s, true), walk(&mut s, true), walk(&mut s, true)], ["a1", "b2", "c3", "all"]);
    // `[ g`: All, the newest, b2, the oldest, All.
    assert_eq!([walk(&mut s, false), walk(&mut s, false), walk(&mut s, false), walk(&mut s, false)], ["c3", "b2", "a1", "all"]);
    // Before the commits are listed there is nowhere to go, and it says so.
    s.changes.get_mut("sp1").unwrap().commits.state = Listing::Loading;
    assert_eq!(walk(&mut s, true), "all");
    assert!(toasts(&mut s).contains(&"Commits".to_owned()));
}

#[test]
fn the_filter_finds_a_commit_by_its_subject_or_its_id_and_ranks_the_better_match_first() {
    let s = scene("filter", "change-commits");
    let entries: Vec<Entry> = commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| since::kind_of_id(&e.id).is_none()).collect();
    assert_eq!(entries.len(), 4, "All changes first, then the commits newest first");
    assert_eq!(entries[0].id, "all");
    assert_eq!([entries[1].id.as_str(), entries[2].id.as_str(), entries[3].id.as_str()], [C, B, A]);
    let titles = |query: &str| commitpick::filtered(&entries, query).into_iter().map(|i| entries[i].short.clone()).collect::<Vec<_>>();
    assert_eq!(titles(""), ["", "c3c3c3c", "b2b2b2b", "a1a1a1a"]);
    assert_eq!(titles("trim"), ["b2b2b2b"], "by subject");
    assert_eq!(titles("is_empty"), ["b2b2b2b"]);
    assert_eq!(titles("b2b2"), ["b2b2b2b"], "by id");
    assert_eq!(titles("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"), ["a1a1a1a"], "by the full id");
    assert_eq!(titles("MERGE"), ["c3c3c3c"], "whatever the case");
    assert_eq!(titles("all"), [""], "All changes is a row too");
    assert!(titles("zzz").is_empty());
    // Both the id and the subject count: the row whose words match better comes first.
    assert_eq!(titles("header"), ["a1a1a1a", "c3c3c3c"]);
}

#[test]
fn the_picker_lists_age_figures_and_a_tick_for_a_commit_that_is_read_through() {
    let mut s = scene("ticks", "change-commits");
    let ticks = |s: &Rundr| commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| e.done).map(|e| e.short).collect::<Vec<_>>();
    assert!(ticks(&s).is_empty(), "nothing is read, and no commit's session is loaded");
    let entries = commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| since::kind_of_id(&e.id).is_none()).collect::<Vec<_>>();
    assert_eq!((entries[1].age.as_str(), entries[2].age.as_str(), entries[3].age.as_str()), ("2h ago", "1d ago", "5d ago"));
    assert_eq!([(entries[1].adds, entries[1].dels), (entries[2].adds, entries[2].dels), (entries[3].adds, entries[3].dels)], [(5, 1), (10, 1), (14, 0)]);
    assert!(entries[1].merge && !entries[2].merge);
    pick(&mut s, A);
    assert!(ticks(&s).is_empty(), "opened, not read");
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    assert_eq!(ticks(&s), ["a1a1a1a"]);
    // The current source is marked, and All changes' own row says how much is read.
    let entries = commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| since::kind_of_id(&e.id).is_none()).collect::<Vec<_>>();
    assert!(entries[3].current && !entries[0].current);
    assert_eq!(entries[0].detail, "3 commits \u{b7} 13 of 27 lines seen", "a1 wrote 13 of the range's lines: it is credited with those, not with line 8, which b2 rewrote");
}

#[test]
fn reading_a_commit_counts_in_all_changes_by_the_lines_it_wrote_and_removed_lines_stay_out() {
    let mut s = scene("credit", "change-commits");
    assert_eq!(seen(&s.changes["sp1"]), (0, 27));
    // b2 wrote line 8 and 15 to 18 of head.rs (line 8 replaced one of a1's) and the whole of util.rs but its line 4, which c3 rewrote.
    pick(&mut s, B);
    assert_eq!(seen(&s.changes["sp1"]), (0, 11), "its own figure: 5 added and 1 removed in head.rs, 5 added in util.rs");
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    assert_eq!(seen(&s.changes["sp1"]), (11, 11));
    assert_eq!(seen(s.changes["sp1"].all_ref()), (9, 27), "head.rs line 8 and 15 to 18, util.rs 1, 2, 3 and 5; not util.rs line 4 (c3's) nor the 13 lines a1 wrote");
    // The credit is shown as seen, and as a credit.
    let all = s.changes["sp1"].all_ref();
    let index = all.index.as_ref().unwrap();
    let head = index.files.iter().find(|f| f.path == HEAD_RS).unwrap();
    let hunk = &head.hunks[0];
    let line = |n: u32| hunk.lines.iter().position(|l| l.new_no == Some(n)).unwrap() as u32;
    assert!(all.cover.line_seen(hunk, line(8)) && all.cover.line_seen(hunk, line(16)));
    assert!(!all.cover.line_seen(hunk, line(9)), "a1 wrote line 9");
    assert!(all.cover.file().hunks[&hunk.id].via.commit, "via.commit says so");
    assert!(all.cover.own().hunks.is_empty(), "what is written to disk is what was read in All changes itself: nothing");
    // Back in All changes the figure is what it was in the header of the commit's view, and the sidebar's chip says the same.
    s.change_pick_source("sp1", Pick::All, &mut Tx::default()).unwrap();
    assert_eq!(seen(&s.changes["sp1"]), (9, 27));
    assert_eq!(s.change_figure("sp1").map(|t| (t.lines_seen, t.lines_total)), Some((9, 27)));
}

#[test]
fn a_line_a_later_commit_rewrote_gives_the_earlier_commit_no_credit() {
    let mut s = scene("rewritten", "change-commits");
    // a1 wrote line 8 of head.rs too, and b2 rewrote it: reading a1 whole credits 13 lines of the range, not 14.
    pick(&mut s, A);
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    assert_eq!(seen(s.changes["sp1"].all_ref()), (13, 27));
    // And b2's view shows what a1 gave it: nothing (it wrote the lines a1 did not leave).
    pick(&mut s, B);
    assert_eq!(seen(&s.changes["sp1"]), (0, 11));
}

#[test]
fn what_is_read_in_all_changes_shows_as_seen_in_the_commit_that_wrote_it_and_not_in_another() {
    let mut s = scene("reverse", "change-commits");
    // Read util.rs in All changes (marked: 5 added lines, line 4 is c3's and the others b2's).
    {
        let v = s.changes.get_mut("sp1").unwrap();
        let index = v.index.clone().unwrap();
        let file = index.files.iter().find(|f| f.path == UTIL_RS).unwrap();
        v.cover.toggle_marked(&index, file, &[0], 1.0);
    }
    poll(&mut s);
    assert_eq!(seen(&s.changes["sp1"]), (5, 27));
    pick(&mut s, B);
    assert_eq!(seen(&s.changes["sp1"]), (4, 11), "b2 wrote four of util.rs's lines; its own head.rs lines are not read");
    pick(&mut s, C);
    assert_eq!(seen(&s.changes["sp1"]), (1, 6), "c3 rewrote line 4 (its removed line has no origin in the range)");
    pick(&mut s, A);
    assert_eq!(seen(&s.changes["sp1"]), (0, 14));
}

#[test]
fn a_commit_that_is_not_in_the_range_any_more_gives_nothing_and_a_shown_one_goes_back_to_all_changes_with_a_toast() {
    let mut s = scene("gone", "change-commits");
    pick(&mut s, B);
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    assert_eq!(seen(s.changes["sp1"].all_ref()), (9, 27));
    // The refresh lands with a list that has no b2 (a rebase): All changes comes back, the credit goes with the commit.
    let id = s.changes["sp1"].all_ref().load_id;
    let rest: Vec<_> = s.changes["sp1"].all_ref().commits.list.iter().filter(|c| c.sha != B).cloned().collect();
    s.change_commits_listed("sp1", id, Ok(rest), &mut Tx::default());
    assert_eq!(shown(&s), "all");
    assert!(toasts(&mut s).contains(&"Back to all changes".to_owned()));
    // The links are made again from the sessions the new range has: b2's is not one of them.
    let v = s.changes.get_mut("sp1").unwrap();
    v.commits.sessions.retain(|sha, _| sha != B);
    v.relink();
    assert_eq!(seen(v), (0, 27), "the credit of a commit that is not in the range is dropped");
    // Its session is where it was (kept on disk, not credited).
    let dir = rundr_explain::paths::session_dir_in(&crate::settings::home_dir().join("explain"), &rundr_explain::commits::change_of(v.change.as_ref().unwrap(), &super::fixture_commits::infos()[1])).unwrap();
    assert!(dir.join(rundr_explain::store::COVERAGE_FILE).is_file());
}

#[test]
fn a_note_written_in_a_commit_is_in_all_changes_on_its_line_or_listed_under_the_commit_and_exported_with_it() {
    let mut s = scene("notes", "change-commits");
    pick(&mut s, B);
    {
        let v = s.changes.get_mut("sp1").unwrap();
        let index = v.index.clone().unwrap();
        let head = index.files.iter().find(|f| f.path == HEAD_RS).unwrap();
        let hunk = &head.hunks[0];
        let idx = |marker: Marker, n: u32| hunk.lines.iter().position(|l| l.marker == marker && l.new_no == Some(n)).unwrap() as u32;
        // On the line b2 wrote (line 8, an added line the range has too), and on the one it removed (the range has no such line).
        v.notes.commit(head, hunk, Scope::Lines { start: idx(Marker::Add, 8), end: idx(Marker::Add, 8) }, None, "why trim here?", 1.0);
        let removed = hunk.lines.iter().position(|l| l.marker == Marker::Del).unwrap() as u32;
        v.notes.commit(head, hunk, Scope::Lines { start: removed, end: removed }, None, "the old line was fine", 1.0);
        assert_eq!(v.notes.count(), 2);
    }
    poll(&mut s);
    // In the commit's own view there is no foreign note.
    assert_eq!(s.changes["sp1"].notes.count(), 2);
    s.change_pick_source("sp1", Pick::All, &mut Tx::default()).unwrap();
    let v = &s.changes["sp1"];
    assert_eq!(v.notes.count(), 2, "both are listed in All changes");
    let origin: Vec<Option<String>> = (0..2).map(|n| v.note_origin(n)).collect();
    assert_eq!(origin, [Some("commit b2b2b2b".to_owned()), Some("From commit b2b2b2b".to_owned())]);
    // The mapped one has a row under head.rs's line 8; the other has none.
    let saved: Vec<Row> = v.rows.iter().copied().filter(|r| matches!(r, Row::Saved { .. })).collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    let Row::Saved { f, h, n } = saved[0] else { unreachable!() };
    assert_eq!(v.notes.get(n as usize).unwrap().body, "why trim here?");
    assert!(v.has_note(f as usize, h as usize, 7), "and the line carries the note's mark");
    // They are read-only here: editing and deleting say where to do it.
    assert!(v.notes.foreign_of(0).is_some() && v.notes.foreign_of(1).is_some());
    assert!(v.notes.file().notes.is_empty(), "none is written to All changes' own session");
    // The export has them under the file with the commit, and the other under "By commit".
    let md = rundr_explain::notes::notes_to_markdown_with_commits(v.change.as_ref().unwrap(), v.index.as_ref().unwrap(), &v.notes.file(), &[], &v.notes.foreign());
    assert!(md.contains("(commit b2b2b2b)"), "{md}");
    assert!(md.contains("## By commit") && md.contains("the old line was fine"), "{md}");
    assert!(md.contains("- Notes: 2"), "{md}");
}

#[test]
fn the_walkthrough_belongs_to_all_changes_and_a_commit_lists_the_steps_in_its_files() {
    let mut s = scene("card", "change-commits");
    s.changes.get_mut("sp1").unwrap().mode = Mode::Walkthrough;
    pick(&mut s, C);
    assert_eq!(s.changes["sp1"].mode, Mode::Walkthrough);
    let mut rt = super::tests::runtime(s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let keys: Vec<String> = rt.elements().iter().filter_map(|e| e.key.clone()).collect();
    assert!(keys.contains(&"commit-walkthrough".to_owned()) && keys.contains(&"commit-card-all".to_owned()));
    // c3 touches util.rs, where step 2 is, and not head.rs, where step 1 is.
    assert!(keys.contains(&"commit-step-1".to_owned()) && !keys.contains(&"commit-step-0".to_owned()), "{keys:?}");
    let title = rt.elements().iter().find(|e| e.path.contains("commit-walkthrough/") && e.key.as_deref() == Some("title")).and_then(|e| e.text.clone());
    assert_eq!(title.as_deref(), Some("The walkthrough covers all changes"));
}

#[test]
fn the_commands_pick_a_source_by_next_prev_all_or_an_id_and_the_palette_lists_them() {
    let mut s = scene("commands", "change-commits");
    let mut tx = Tx::default();
    let mut run = |s: &mut Rundr, name: &str, to: Option<&str>| s.run_as(name, to.map_or(serde_json::Value::Null, |to| serde_json::json!({ "to": to })), false, &mut tx);
    assert_eq!(run(&mut s, "change.commit", Some("next"))["ok"], true);
    assert_eq!(shown(&s), "a1");
    assert_eq!(run(&mut s, "change.commit", Some("b2b2"))["ok"], true, "an id by its first characters");
    assert_eq!(shown(&s), "b2");
    assert_eq!(run(&mut s, "change.commit", Some("prev"))["ok"], true);
    assert_eq!(shown(&s), "a1");
    // Not an id (too short, or not one), and nothing changes.
    for bad in ["b2", "feed", ""] {
        assert!(run(&mut s, "change.commit", Some(bad))["error"].is_string(), "{bad:?}");
    }
    assert_eq!(shown(&s), "a1");
    assert_eq!(run(&mut s, "change.commit", Some("all"))["ok"], true);
    assert_eq!(shown(&s), "all");
    assert_eq!(run(&mut s, "change.commits", None)["ok"], true);
    assert!(s.change_commits.is_open());
    // The palette has them, and a command with no view shown refuses.
    for (title, action) in [("Choose commit or all changes", "change.commits"), ("Next commit", "change.commit:next"), ("Previous commit", "change.commit:prev"), ("Show all changes", "change.commit:all")] {
        assert!(crate::commands::palette_entries().iter().any(|(t, a)| t == title && a == action), "{title}");
        assert!(crate::commands::parse_action(action).is_ok(), "{action}");
    }
    s.close_change(&mut Tx::default());
    assert!(run(&mut s, "change.commit", Some("next"))["error"].is_string());
}

// ---- a real repository ----------------------------------------------------------------------------------------------------------

#[test]
fn over_a_real_worktree_git_decides_where_each_line_came_from_and_a_rewritten_range_drops_the_commit() {
    let (_root, wt) = worktree("commits");
    let mut s = scene("real", "change-review");
    s.model.space_mut("sp1").unwrap().folder = wt.to_string_lossy().into_owned();
    let explain = crate::settings::home_dir().join("explain");
    let loaded = load(&wt, &explain).unwrap();
    let change = loaded.change.clone();
    let index = loaded.index.clone();
    s.changes.insert("sp1".into(), ChangeView::ready(1, loaded, None));
    s.change_loads = 1;
    // The worker's two answers, run here: the commits newest first, then the origins of the range's lines.
    let list = commits::list(&change).unwrap();
    assert_eq!(list.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["three", "two", "one"]);
    s.change_commits_listed("sp1", 1, Ok(list.clone()), &mut Tx::default());
    let linked = commits::link_job(&change, &index, &list, &explain);
    assert!(linked.sessions.is_empty(), "no commit has anything saved yet");
    s.change_commits_linked("sp1", 1, linked);
    // The commit's view is read by the real loader (at once here: the worker's job, with the same function).
    let (repo, root) = (std::path::PathBuf::from(&change.repo_root), explain.clone());
    let range = change.clone();
    s.changes.get_mut("sp1").unwrap().commits.loader = Some(commits::Loader::Fixed(std::rc::Rc::new(move |info| commits::load_commit(&repo, &root, &range, info))));
    let two = list.iter().find(|c| c.subject == "two").unwrap().sha.clone();
    pick(&mut s, &two);
    assert_eq!(s.changes["sp1"].commit().unwrap().parent.as_deref(), list.iter().find(|c| c.subject == "one").map(|c| c.sha.as_str()));
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    // The range changed 2 lines of a.rs (and removed 2) and added 2 to b.rs: 6 lines. "two" wrote a.rs's line 90 and b.rs's first line.
    assert_eq!(seen(s.changes["sp1"].all_ref()), (2, 6), "two added lines; the removed ones are All changes' only");
    // Reading "three" (b.rs's second line) adds to it.
    let three = list.iter().find(|c| c.subject == "three").unwrap().sha.clone();
    pick(&mut s, &three);
    read_everything(s.changes.get_mut("sp1").unwrap());
    poll(&mut s);
    assert_eq!(seen(s.changes["sp1"].all_ref()), (3, 6));
    // A rebase: "two" is rewritten, so it has another id, and the range after it has other commits. The view goes back to All changes.
    s.change_pick_source("sp1", Pick::All, &mut Tx::default()).unwrap();
    pick(&mut s, &two);
    git(&wt, &["reset", "--hard", "HEAD~2"]);
    std::fs::write(wt.join("b.rs"), "fn b() {}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "two again"]);
    let newer = refresh::newer_of(&wt).unwrap();
    assert_eq!(newer.commits.len(), 2);
    let (folder, id) = s.begin_check_newer("sp1").unwrap();
    s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    let job = s.begin_refresh().unwrap();
    let loaded = job.run();
    s.change_refreshed(&job.space, job.load_id, loaded, 5.0);
    let list = commits::list(s.changes["sp1"].all_ref().change.as_ref().unwrap()).unwrap();
    s.change_commits_listed("sp1", job.load_id, Ok(list), &mut Tx::default());
    assert_eq!(shown(&s), "all", "the commit that was shown is not in the range any more");
    assert!(toasts(&mut s).contains(&"Back to all changes".to_owned()));
    assert!(s.changes["sp1"].commits.index_of(&two).is_none());
}
