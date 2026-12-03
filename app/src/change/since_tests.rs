//! "Since the agent last stopped" and "Since my last look", in process over real throwaway repositories (the snapshot is taken by the function the worker runs, the
//! answers are put in by hand so that nothing waits for a thread) and over the scenes: the picker's rows and what they say when nothing is recorded, what the view
//! shows (only what changed after the snapshot), its session, the empty state, that a reload stays on its snapshot, that the setting stops the snapshots, and that
//! nothing here writes anywhere in the repository (`.git` before and after, byte for byte and time for time, and the working tree).

use super::commitpick;
use super::commits::{Pick, Source};
use super::since::{self, Kind, Want};
use super::tests::{git, scene, worktree};
use super::uncommitted::Job;
use super::*;
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::snapshot;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

/// Every file under `dir` with its length, modified time and a hash of its bytes.
fn state(dir: &Path) -> BTreeMap<String, (u64, u128, String)> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, (u64, u128, String)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(&path, base, out);
            } else {
                let bytes = if meta.is_file() { std::fs::read(&path).unwrap() } else { Vec::new() };
                let time = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
                let hash = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    bytes.hash(&mut h);
                    format!("{:016x}", h.finish())
                };
                out.insert(path.strip_prefix(base).unwrap().to_string_lossy().into_owned(), (meta.len(), time, hash));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn home() -> PathBuf {
    crate::settings::home_dir()
}

/// Takes a snapshot the way the worker does and tells the view's picker about it.
fn take(w: &mut Win, kind: Kind, at: u64) -> snapshot::Brief {
    let brief = since::take(&w.wt, &home(), kind, at).unwrap();
    w.s.since_taken("sp1", kind, Ok(brief.clone()));
    brief
}

/// Chooses the source as the pick does, with the answer put in by hand.
fn pick(w: &mut Win, kind: Kind) {
    let range = w.s.changes["sp1"].all_ref().change.clone().unwrap();
    let id = w.s.changes["sp1"].all_ref().worktree.since.brief(kind).map(|b| b.id.clone());
    w.s.change_loads += 1;
    let load_id = w.s.change_loads;
    w.s.changes.get_mut("sp1").unwrap().all_mut().worktree.pending = Some(load_id);
    let job = Job::since("sp1", load_id, range, None, Want { kind, id });
    let loaded = job.run();
    w.s.change_local_loaded("sp1", load_id, loaded, Source::Since(kind), &mut Tx::default());
}

fn paths(w: &Win) -> Vec<String> {
    w.s.changes["sp1"].index.as_ref().unwrap().files.iter().map(|f| f.path.clone()).collect()
}

fn write(w: &Win, file: &str, text: &str) {
    std::fs::write(w.wt.join(file), text).unwrap();
}

#[test]
fn the_picker_has_both_sources_with_their_times_and_says_not_recorded_where_there_is_no_snapshot() {
    let s = scene("since-rows", "since-menu");
    let rows = commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms());
    let row = |id: &str| rows.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id}: {:?}", rows.iter().map(|e| &e.id).collect::<Vec<_>>())).clone();
    assert_eq!(row("since-stopped").subject, "Since the agent last stopped");
    assert_eq!(row("since-stopped").detail, "since 14:02, when the agent stopped");
    assert_eq!(row("since-look").detail, "since 12:02, when you last looked");
    assert!(!row("since-stopped").disabled && !row("since-look").disabled);
    let pos = |id: &str| rows.iter().position(|e| e.id == id).unwrap();
    assert!(pos("all") < pos("worktree") && pos("worktree") < pos("since-stopped") && pos("since-look") < pos("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"), "after the uncommitted changes, before the commits");
    let none = scene("since-rows-none", "next-since-menu-none");
    let rows = commitpick::entries(&none.changes["sp1"], 0);
    for id in ["since-stopped", "since-look"] {
        let e = rows.iter().find(|e| e.id == id).unwrap();
        assert_eq!((e.detail.as_str(), e.disabled), (since::NOT_RECORDED, true), "{id}");
    }
}

#[test]
fn choosing_a_source_with_no_snapshot_says_why_and_changes_nothing() {
    let mut w = window("since-missing");
    let said = w.s.change_pick_source("sp1", Pick::Since(Kind::Stopped), &mut Tx::default()).unwrap_err();
    assert!(said.contains("No snapshot is recorded") && said.contains("when an agent of this space stops working"), "{said}");
    assert_eq!(w.s.changes["sp1"].source, Source::All);
}

#[test]
fn the_view_shows_only_what_changed_after_the_snapshot_in_a_session_of_its_own() {
    let mut w = window("since-view");
    // Work in progress when the agent stops: a.rs edited and a new file.
    write(&w, "a.rs", &std::fs::read_to_string(w.wt.join("a.rs")).unwrap().replace("line_20()", "line_twenty()"));
    write(&w, "new.rs", "fn n() {}\n");
    let brief = take(&mut w, Kind::Stopped, 1_000);
    assert_eq!(brief.files, 2, "a.rs and new.rs differed from HEAD");
    // It works on: another line of a.rs, and b.rs.
    write(&w, "a.rs", &std::fs::read_to_string(w.wt.join("a.rs")).unwrap().replace("line_30()", "line_thirty()"));
    write(&w, "b.rs", "fn b() {}\nfn c() {}\nfn d() {}\n");
    pick(&mut w, Kind::Stopped);
    let v = &w.s.changes["sp1"];
    assert_eq!(v.source, Source::Since(Kind::Stopped));
    assert_eq!(paths(&w), ["a.rs", "b.rs"], "new.rs did not change since, and a.rs only by its second edit");
    let a = v.index.as_ref().unwrap().files.iter().find(|f| f.path == "a.rs").unwrap();
    assert_eq!((a.additions, a.deletions), (1, 1), "line_thirty, not line_twenty");
    assert!(v.since_text().unwrap().starts_with("since ") && v.since_text().unwrap().ends_with(", when the agent stopped"));
    assert_eq!(v.source_text(), "Since agent stopped");
    // The session is the snapshot's: viewed and noted here belongs to this source, and the range's is parked under it.
    let session = rundr_explain::paths::session_dir_in(&home().join("explain"), v.change.as_ref().unwrap()).unwrap();
    assert!(session.to_string_lossy().ends_with("..since"), "{}", session.display());
    assert!(v.parked.as_deref().is_some_and(|all| all.on_range()));
    // The unchanged lines are opened from the snapshot's text on one side and the disk on the other.
    let (old, new) = v.blobs.as_ref().unwrap().texts("a.rs", "a.rs").unwrap();
    assert!(!old.contains("line_thirty") && old.contains("line_twenty()") && old.contains("line_30()"), "the snapshot's text has the first edit and not the second");
    assert!(new.contains("line_thirty"));
}

#[test]
fn nothing_changed_since_is_an_empty_view_that_says_when() {
    let mut w = window("since-empty");
    write(&w, "a.rs", &std::fs::read_to_string(w.wt.join("a.rs")).unwrap().replace("line_20()", "line_twenty()"));
    take(&mut w, Kind::Look, 5_000);
    pick(&mut w, Kind::Look);
    let v = &w.s.changes["sp1"];
    assert_eq!(v.load, Load::Empty);
    let (title, detail) = v.since_empty().unwrap();
    assert!(title.starts_with("Nothing since ") && title.ends_with(", when you last looked"), "{title}");
    assert_eq!(detail, "No file changed since you last looked. Edits show here as they are made.");
}

#[test]
fn a_reload_stays_on_the_snapshot_it_was_opened_with_even_when_a_newer_one_is_taken() {
    let mut w = window("since-reload");
    let first = take(&mut w, Kind::Stopped, 1_000);
    write(&w, "a.rs", &std::fs::read_to_string(w.wt.join("a.rs")).unwrap().replace("line_20()", "line_twenty()"));
    pick(&mut w, Kind::Stopped);
    assert_eq!(paths(&w), ["a.rs"]);
    // The agent stops again: a newer snapshot, which the picker would offer, and the disk moves on.
    let second = take(&mut w, Kind::Stopped, 2_000);
    assert_ne!(first.id, second.id);
    write(&w, "c.rs", "fn c() {}\n");
    w.s.changes.get_mut("sp1").unwrap().all_mut().worktree.fresh = super::uncommitted::fresh::State::Behind;
    let job = w.s.begin_uncommitted_reload("sp1", true).expect("a reload is due");
    let loaded = job.run();
    w.s.change_uncommitted_reloaded("sp1", job.load_id, loaded, 1.0, &mut Tx::default());
    let v = &w.s.changes["sp1"];
    assert_eq!(v.since_manifest().unwrap().id, first.id, "pinned to the snapshot it showed");
    assert_eq!(paths(&w), ["a.rs", "c.rs"], "the new file is a change since the first snapshot");
}

#[test]
fn taking_and_showing_a_snapshot_write_nothing_to_the_repository_or_its_working_tree() {
    let mut w = window("since-writes");
    write(&w, "a.rs", &std::fs::read_to_string(w.wt.join("a.rs")).unwrap().replace("line_20()", "line_twenty()"));
    write(&w, "new.rs", "fn n() {}\n");
    // The repository of a linked worktree keeps its own `.git` under the main one's `worktrees/`: both are looked at.
    let git_dir = PathBuf::from(git(&w.wt, &["rev-parse", "--git-dir"]).trim());
    let git_dir = if git_dir.is_absolute() { git_dir } else { w.wt.join(git_dir) };
    let common = PathBuf::from(git(&w.wt, &["rev-parse", "--git-common-dir"]).trim());
    let common = if common.is_absolute() { common } else { w.wt.join(common) };
    let tree = |w: &Win| {
        let mut t = state(&w.wt);
        t.retain(|k, _| k != ".git");
        t
    };
    let (before_git, before_common, before_tree) = (state(&git_dir), state(&common), tree(&w));
    take(&mut w, Kind::Stopped, 1_000);
    take(&mut w, Kind::Look, 2_000);
    write(&w, "new.rs", "fn n() {}\nfn m() {}\n");
    let (mid_tree, mid_git, mid_common) = (tree(&w), state(&git_dir), state(&common));
    pick(&mut w, Kind::Stopped);
    assert_eq!(state(&git_dir), mid_git, "the worktree's git folder is the same, byte for byte and time for time");
    assert_eq!(state(&common), mid_common, "so is the main repository's");
    assert_eq!(tree(&w), mid_tree, "no file of the working tree was made, changed or touched by reading it");
    assert_eq!(mid_git, before_git, "taking the snapshots changed nothing either");
    assert_eq!(mid_common, before_common);
    let mut changed: Vec<&String> = mid_tree.keys().filter(|k| mid_tree.get(*k) != before_tree.get(*k)).collect();
    changed.sort();
    assert_eq!(changed, ["new.rs"], "only the edit the test made");
    assert!(state(&home()).keys().any(|k| k.starts_with("snapshots/")), "what was written is under rundr's own folder");
}

#[test]
fn with_the_setting_off_no_snapshot_is_taken_and_a_space_on_another_machine_has_none() {
    let mut w = window("since-off");
    w.s.settings.change_snapshots = false;
    w.s.since_take("sp1", Kind::Stopped);
    w.s.since_looked("sp1");
    assert!(w.s.since.is_idle(), "nothing is out");
    w.s.settings.change_snapshots = true;
    w.s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
    w.s.since_take("sp1", Kind::Stopped);
    assert!(w.s.since.is_idle(), "snapshots are of this computer's trees");
}

#[test]
fn it_is_in_the_palette_and_the_settings_page_and_the_command_names_both_sources() {
    let entries = crate::commands::palette_entries();
    for action in ["change.commit:since-stopped", "change.commit:since-look"] {
        assert!(entries.iter().any(|(_, a)| a == action), "{action}");
        crate::commands::parse_action(action).unwrap();
    }
    assert!(crate::settings_page::registry().iter().any(|e| e.fields.contains(&"change_snapshots")), "a row on the Settings page");
}

#[test]
fn the_overviews_commit_list_does_not_list_the_snapshot_sources_as_commits() {
    let s = scene("since-overview", "since-menu");
    let rows = s.changes["sp1"].overview_commits(rundr_core::model::now_ms());
    assert!(!rows.is_empty() && rows.iter().all(|e| since::kind_of_id(&e.id).is_none()), "{:?}", rows.iter().map(|e| &e.subject).collect::<Vec<_>>());
}
