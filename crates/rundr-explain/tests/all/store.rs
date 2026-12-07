//! Port of `tests/unit/core/store.test.ts` (the paths and the store).
use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use common::{Temp, commit_all, make_repo, temp_dir, write};
use rundr_explain::change::resolve;
use rundr_explain::model::*;
use rundr_explain::paths::{rundr_home_from, session_dir_in, session_id};
use rundr_explain::store::*;

struct Fixture {
    home: Temp,
    _repo: Temp,
    first: ResolvedChange,
    second: ResolvedChange,
}

fn fixture() -> Fixture {
    let home = temp_dir();
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "base");
    write(&repo.path, "a.txt", "one\ntwo\n");
    let c2 = commit_all(&repo.path, "add two");
    write(&repo.path, "b.txt", "bee\n");
    let c3 = commit_all(&repo.path, "add b");
    let spec = |commit: &str| ChangeSpec { repo: repo.path.clone(), title: None, description: None, target: Target::Commit(commit.into()) };
    let first = resolve(&spec(&c2)).expect("first");
    let second = resolve(&spec(&c3)).expect("second");
    Fixture { home, _repo: repo, first, second }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).expect("read dir").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn data_home_is_rundr_home_slash_explain_with_the_apps_default() {
    let home = Path::new("/home/wes");
    assert_eq!(rundr_home_from(Some("/custom".as_ref()), home), PathBuf::from("/custom"));
    assert_eq!(rundr_home_from(Some("".as_ref()), home), PathBuf::from("/home/wes/.config/rundr"));
    assert_eq!(rundr_home_from(None, home), PathBuf::from("/home/wes/.config/rundr"));
}

#[test]
fn a_session_is_keyed_by_repository_and_the_first_12_hex_of_base_and_head() {
    let f = fixture();
    let span = format!("{}..{}", &f.first.base[..12], &f.first.head[..12]);
    assert_eq!(session_id(&f.first).expect("id"), format!("{}/{span}", f.first.repo_key));
    assert_eq!(session_dir_in(&f.home.path, &f.first).expect("dir"), f.home.path.join("sessions").join(&f.first.repo_key).join(span));
}

#[test]
fn refuses_a_key_that_could_leave_the_sessions_directory() {
    let f = fixture();
    let with = |c: ResolvedChange| session_dir_in(&f.home.path, &c);
    assert!(with(ResolvedChange { repo_key: "..".into(), ..f.first.clone() }).is_err());
    assert!(with(ResolvedChange { repo_key: "a/b".into(), ..f.first.clone() }).is_err());
    assert!(with(ResolvedChange { repo_key: String::new(), ..f.first.clone() }).is_err());
    assert!(with(ResolvedChange { head: "../../etc".into(), ..f.first.clone() }).is_err());
    assert!(session_id(&ResolvedChange { base: "abc".into(), ..f.first.clone() }).is_err());
}

#[test]
fn atomic_write_creates_the_parent_directory_and_leaves_only_the_file() {
    let root = temp_dir();
    let dir = root.path.join("deep").join("er");
    write_json_atomic(&dir.join("v.json"), &serde_json::json!({ "a": 1 })).expect("write");
    assert_eq!(names(&dir), ["v.json"]);
    let text = fs::read_to_string(dir.join("v.json")).expect("read");
    assert_eq!(text, "{\n  \"a\": 1\n}\n");
}

#[test]
fn atomic_write_replaces_an_existing_file_and_leaves_no_temp_file() {
    let dir = temp_dir();
    let path = dir.path.join("v.txt");
    write_atomic(&path, b"old").expect("write");
    write_atomic(&path, b"new and longer").expect("write");
    assert_eq!(fs::read(&path).expect("read"), b"new and longer");
    assert_eq!(names(&dir.path), ["v.txt"]);
}

#[test]
fn atomic_write_on_a_failed_rename_removes_the_temp_file_and_writes_nothing() {
    let dir = temp_dir();
    let target = dir.path.join("target.json");
    fs::create_dir(&target).expect("mkdir"); // a file cannot be renamed over a directory
    assert!(write_json_atomic(&target, &serde_json::json!({ "a": 1 })).is_err());
    assert_eq!(names(&dir.path), ["target.json"]);
    assert!(names(&target).is_empty());
}

#[test]
fn a_value_that_cannot_be_serialised_leaves_the_existing_file_byte_for_byte() {
    use std::collections::BTreeMap;
    let dir = temp_dir();
    let path = dir.path.join("keep.json");
    write_json_atomic(&path, &serde_json::json!({ "good": true })).expect("write");
    let before = fs::read(&path).expect("read");
    // JSON object keys must be strings: a map keyed by a pair cannot be written.
    let bad: BTreeMap<(u8, u8), u8> = BTreeMap::from([((1, 2), 3)]);
    assert!(write_json_atomic(&path, &bad).is_err());
    assert_eq!(fs::read(&path).expect("read"), before);
    assert_eq!(names(&dir.path), ["keep.json"]);
}

#[test]
fn a_reader_never_sees_a_partial_file_while_writes_race() {
    let dir = temp_dir();
    let path = dir.path.join("race.json");
    let value = |n: u32| serde_json::json!({ "n": n, "pad": "x".repeat(50_000) });
    write_json_atomic(&path, &value(0)).expect("seed");
    thread::scope(|s| {
        for n in 0..12 {
            let path = &path;
            s.spawn(move || write_json_atomic(path, &value(n)).expect("write"));
        }
        for i in 0..12u64 {
            let path = &path;
            s.spawn(move || {
                thread::sleep(Duration::from_millis(i));
                let text = fs::read_to_string(path).expect("read");
                let parsed: serde_json::Value = serde_json::from_str(&text).expect("never partial");
                assert_eq!(parsed["pad"].as_str().map(str::len), Some(50_000));
            });
        }
    });
    assert_eq!(names(&dir.path), ["race.json"]);
}

#[test]
fn read_json_of_a_missing_file_is_none() {
    let dir = temp_dir();
    assert_eq!(read_json::<serde_json::Value>(&dir.path.join("nope.json")).expect("read"), None);
}

#[test]
fn read_json_renames_a_corrupt_file_aside_instead_of_overwriting_it() {
    let dir = temp_dir();
    let path = dir.path.join("coverage.json");
    fs::write(&path, "{ \"version\": 1, \"hunks\": { tru").expect("write");
    assert_eq!(read_json::<CoverageFile>(&path).expect("read"), None);
    let all = names(&dir.path);
    assert_eq!(all.len(), 1);
    assert!(all[0].starts_with("coverage.json.corrupt-"), "{all:?}");
    assert_eq!(fs::read_to_string(dir.path.join(&all[0])).expect("read"), "{ \"version\": 1, \"hunks\": { tru");

    write_json_atomic(&path, &CoverageFile::default()).expect("write");
    assert_eq!(names(&dir.path).len(), 2);
    assert_eq!(fs::read_to_string(dir.path.join(&all[0])).expect("read"), "{ \"version\": 1, \"hunks\": { tru");
}

#[test]
fn read_json_renames_aside_a_file_whose_shape_is_wrong() {
    let dir = temp_dir();
    let path = dir.path.join("n.json");
    fs::write(&path, "{\"version\":2,\"notes\":[]}").expect("write");
    assert_eq!(read_json::<NotesFile>(&path).expect("read"), None);
    assert!(!path.exists());
    assert!(names(&dir.path)[0].starts_with("n.json.corrupt-"));
}

#[test]
fn read_json_returns_the_value_of_a_good_file_and_leaves_it_alone() {
    let dir = temp_dir();
    let path = dir.path.join("ok.json");
    fs::write(&path, "{\"version\":1,\"notes\":[]}").expect("write");
    assert_eq!(read_json::<NotesFile>(&path).expect("read"), Some(NotesFile::default()));
    assert_eq!(names(&dir.path), ["ok.json"]);
}

fn index_of(change: &ResolvedChange) -> DiffIndex {
    rundr_explain::diff::load(Path::new(&change.repo_root), &change.base, &change.head).expect("diff").1
}

#[test]
fn open_session_writes_session_json_and_starts_empty() {
    let f = fixture();
    let data = open_session(&f.home.path, &f.first, &index_of(&f.first)).expect("session");
    assert_eq!(data.dir, session_dir_in(&f.home.path, &f.first).expect("dir"));
    assert!(data.walkthrough.is_none());
    assert_eq!(data.coverage, CoverageFile::default());
    assert_eq!(data.notes, NotesFile::default());

    let file = data.dir.join("session.json");
    assert_eq!(read_change_file(&file).expect("change file"), f.first);
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&file).expect("read")).expect("json");
    assert!(value["openedAt"].as_str().is_some_and(|s| s.ends_with('Z') && s.len() == 24));
}

#[test]
fn open_session_gives_back_saved_coverage_and_notes() {
    let f = fixture();
    let index = index_of(&f.first);
    let data = open_session(&f.home.path, &f.first, &index).expect("session");
    let hunk_id = index.files[0].hunks[0].id.clone();
    let mut coverage = CoverageFile::default();
    coverage.hunks.insert(hunk_id.clone(), HunkCoverage { seen: vec![1], marked: false, via: Via { review: true, ..Via::default() } });
    let notes = NotesFile {
        notes: vec![Note {
            id: "n1".into(),
            hunk_id,
            path: "a.txt".into(),
            scope: NoteScope::Line,
            line_idx: Some(1),
            line_end: None,
            old_no: None,
            new_no: Some(2),
            quote: Some("+two".into()),
            body: "Why two?".into(),
            created_at: "2026-11-18T22:00:00.000Z".into(),
            updated_at: "2026-11-18T22:00:00.000Z".into(),
            told: None,
        }],
        ..NotesFile::default()
    };
    save_coverage(&data.dir, &coverage).expect("save");
    save_notes(&data.dir, &notes).expect("save");
    let again = open_session(&f.home.path, &f.first, &index).expect("session");
    assert_eq!(again.coverage, coverage);
    assert_eq!(again.notes, notes);
    assert_eq!(names(&data.dir), ["coverage.json", "notes.json", "session.json"]);
}

/// Notes written while rundr could post a review stamp the notes it sent with `posted`: such a `notes.json` still reads as notes (the stamp is ignored).
#[test]
fn a_notes_file_with_a_posted_stamp_still_loads_as_notes() {
    let f = fixture();
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    fs::create_dir_all(&dir).expect("dir");
    let note = |posted: &str| format!(r#"{{"id":"n1","hunkId":"h","path":"a.txt","scope":"line","lineIdx":1,"oldNo":null,"newNo":2,"quote":"+two","body":"Why two?","createdAt":"2026-11-18T22:00:00.000Z","updatedAt":"2026-11-18T23:00:00.000Z"{posted}}}"#);
    let stamp = r#","posted":{"at":"2026-11-18T22:30:00.000Z","url":"https://gitlab.com/a/b/-/merge_requests/7","requestNumber":7,"headSha":"abc"}"#;
    for posted in [stamp, ""] {
        fs::write(dir.join("notes.json"), format!(r#"{{"version":1,"notes":[{}]}}"#, note(posted))).expect("write");
        let loaded = load_notes(&dir).expect("loads");
        assert_eq!(loaded.notes.len(), 1);
        assert_eq!(loaded.notes[0].body, "Why two?");
        assert!(loaded.notes[0].told.is_none());
    }
}

#[test]
fn open_session_starts_empty_from_a_corrupt_coverage_file_and_keeps_the_bytes_aside() {
    let f = fixture();
    let index = index_of(&f.second);
    let dir = session_dir_in(&f.home.path, &f.second).expect("dir");
    open_session(&f.home.path, &f.second, &index).expect("session");
    fs::write(dir.join("coverage.json"), "not json at all").expect("write");
    let data = open_session(&f.home.path, &f.second, &index).expect("session");
    assert_eq!(data.coverage, CoverageFile::default());
    let aside: Vec<String> = names(&dir).into_iter().filter(|n| n.starts_with("coverage.json.corrupt-")).collect();
    assert_eq!(aside.len(), 1);
    assert_eq!(fs::read_to_string(dir.join(&aside[0])).expect("read"), "not json at all");
    assert!(!dir.join("coverage.json").exists());
}

fn summary_walkthrough() -> Walkthrough {
    Walkthrough {
        version: Version,
        kind: WalkthroughKind::Summary,
        title: "T".into(),
        summary: "S".into(),
        nodes: vec![],
        edges: vec![],
        steps: vec![],
        rest: vec![],
        meta: WalkthroughMeta {
            generated_at: "2026-11-18T22:00:00.000Z".into(),
            cli: Cli::None,
            model: None,
            attempts: 2,
            base: "a".repeat(40),
            head: "b".repeat(40),
            tools_off: None,
            fallback_reasons: None,
            omitted_hunks: None,
            cut_hunks: None,
            appended_files: None,
            stale_from: None,
            instructions: None,
        },
    }
}

fn no_diff() -> DiffIndex {
    DiffIndex { base: "a".repeat(40), head: "b".repeat(40), files: vec![] }
}

#[test]
fn read_walkthrough_is_none_when_there_is_none() {
    assert_eq!(read_walkthrough(&temp_dir().path, &no_diff()).expect("read"), None);
}

#[test]
fn read_walkthrough_returns_a_stored_summary_as_it_is_and_open_session_carries_it() {
    let f = fixture();
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    save_walkthrough(&dir, &summary_walkthrough()).expect("save");
    assert_eq!(read_walkthrough(&dir, &no_diff()).expect("read"), Some(summary_walkthrough()));
    assert_eq!(open_session(&f.home.path, &f.first, &index_of(&f.first)).expect("session").walkthrough, Some(summary_walkthrough()));
}

#[test]
fn read_walkthrough_moves_aside_a_file_that_is_json_but_not_a_walkthrough() {
    let dir = temp_dir();
    let mut value = serde_json::to_value(summary_walkthrough()).expect("value");
    value["steps"] = serde_json::json!([{ "title": "no fields" }]);
    fs::write(dir.path.join("walkthrough.json"), value.to_string()).expect("write");
    assert_eq!(read_walkthrough(&dir.path, &no_diff()).expect("read"), None);
    assert!(names(&dir.path)[0].starts_with("walkthrough.json.corrupt-"));
}

#[test]
fn review_1_what_the_generator_calls_a_file_the_read_cannot_call_nothing() {
    let dir = temp_dir();
    let path = dir.path.join("walkthrough.json");
    // A link to nothing: `fs::read` says NotFound, the generator's check says there is something.
    std::os::unix::fs::symlink(dir.path.join("nowhere.json"), &path).expect("link");
    assert!(present(&path));
    let err = read_walkthrough(&dir.path, &no_diff()).expect_err("a dangling link is an error, not 'no walkthrough'");
    assert!(err.to_string().contains("link to a file that is not there"), "{err}");
    fs::remove_file(&path).expect("rm");
    // A directory.
    fs::create_dir(&path).expect("mkdir");
    assert!(present(&path));
    assert!(read_walkthrough(&dir.path, &no_diff()).is_err());
    fs::remove_dir(&path).expect("rmdir");
    // Nothing at all.
    assert!(!present(&path));
    assert_eq!(read_walkthrough(&dir.path, &no_diff()).expect("read"), None);
}

#[test]
fn review_1_a_session_opens_with_no_walkthrough_and_says_why_when_the_file_cannot_be_read() {
    let f = fixture();
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    fs::create_dir_all(&dir).expect("dir");
    std::os::unix::fs::symlink(dir.join("nowhere.json"), dir.join("walkthrough.json")).expect("link");
    let mut coverage = CoverageFile::default();
    coverage.hunks.insert("0123456789ab".into(), HunkCoverage { seen: vec![1], marked: false, via: Via { review: true, ..Via::default() } });
    save_coverage(&dir, &coverage).expect("save");
    let session = open_session(&f.home.path, &f.first, &index_of(&f.first)).expect("coverage and notes do not depend on the walkthrough");
    assert!(session.walkthrough.is_none());
    assert_eq!(session.coverage, coverage);
    let said = session.walkthrough_problem.expect("it says why");
    assert!(said.contains(&dir.join("walkthrough.json").display().to_string()) && said.contains("link to a file that is not there"), "{said}");
}

fn step_on(hunk: &Hunk, path: &str, id: &str, start: u32, end: u32) -> Step {
    Step {
        id: id.into(),
        title: format!("Step {id}"),
        narration: "n".into(),
        hunk_id: hunk.id.clone(),
        hunk_ref: hunk.ref_.clone(),
        path: path.into(),
        line_start: start,
        line_end: end,
        excerpt: String::new(),
        focus: vec![],
        edges: vec![],
        look: None,
        ..Step::default()
    }
}

#[test]
fn review_8_a_walkthrough_read_from_disk_loses_the_steps_that_do_not_fit_the_diff_and_becomes_a_summary_when_none_is_left() {
    let f = fixture();
    let index = index_of(&f.first);
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    let hunk = &index.files[0].hunks[0];
    let len = hunk.lines.len() as u32;
    let mut walkthrough = Walkthrough { kind: WalkthroughKind::Walkthrough, ..summary_walkthrough() };
    let mut unknown = step_on(hunk, "a.txt", "s3", 0, 0);
    unknown.hunk_id = "0123456789ab".into();
    walkthrough.steps = vec![
        step_on(hunk, "a.txt", "s1", 0, len - 1),
        step_on(hunk, "a.txt", "s2", 0, u32::MAX),
        unknown,
        step_on(hunk, "a.txt", "s4", 2, 1),
        step_on(hunk, "other.txt", "s5", 0, 0),
    ];
    save_walkthrough(&dir, &walkthrough).expect("save");
    let read = read_walkthrough(&dir, &index).expect("read").expect("a walkthrough");
    assert_eq!(read.kind, WalkthroughKind::Walkthrough);
    assert_eq!(read.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s1"], "only the step that fits stays");

    // Nothing left: a summary that says why.
    walkthrough.steps.remove(0);
    save_walkthrough(&dir, &walkthrough).expect("save");
    let read = read_walkthrough(&dir, &index).expect("read").expect("a summary");
    assert_eq!((read.kind, read.steps.len(), read.nodes.len()), (WalkthroughKind::Summary, 0, 0));
    let reasons = read.meta.fallback_reasons.expect("reasons");
    assert_eq!(reasons.len(), 4, "{reasons:?}");
    assert!(reasons[0].starts_with("step s2:") && reasons[0].contains("4294967295"), "{reasons:?}");
    assert!(reasons[1].contains("not in this diff") && reasons[3].contains("other.txt"), "{reasons:?}");
}

#[test]
fn a_stored_walkthrough_is_held_to_the_diff_for_rest_too_and_keeps_look_as_it_is() {
    let f = fixture();
    let index = index_of(&f.first);
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    let hunk = &index.files[0].hunks[0];
    let mut walkthrough = Walkthrough { kind: WalkthroughKind::Walkthrough, ..summary_walkthrough() };
    let mut step = step_on(hunk, "a.txt", "s1", 0, 0);
    step.look = Some(Look::new("Any reason of ten or more."));
    walkthrough.steps = vec![step.clone()];
    let group = |title: &str, files: &[&str]| RestGroup { title: title.into(), note: "n".into(), files: files.iter().map(|f| f.to_string()).collect() };
    walkthrough.rest = vec![group("Mixed", &["gone.txt", "a.txt"]), group("Gone", &["gone.txt", "other.txt"]), group("Kept", &["a.txt"])];
    save_walkthrough(&dir, &walkthrough).expect("save");
    let read = read_walkthrough(&dir, &index).expect("read").expect("a walkthrough");
    assert_eq!(read.kind, WalkthroughKind::Walkthrough);
    assert_eq!(read.steps, vec![step]);
    assert_eq!(read.rest, vec![group("Mixed", &["a.txt"]), group("Kept", &["a.txt"])]);

    // A walkthrough with no step left is a summary with no rest groups.
    walkthrough.steps.clear();
    save_walkthrough(&dir, &walkthrough).expect("save");
    let read = read_walkthrough(&dir, &index).expect("read").expect("a summary");
    assert_eq!((read.kind, read.rest.len()), (WalkthroughKind::Summary, 0));
}

// ---- steps with several excerpts, held to the diff -----------------------------------------------------------------------------

fn excerpt_on(hunk: &Hunk, path: &str, from: u32, to: u32) -> Excerpt {
    Excerpt {
        hunk_id: hunk.id.clone(),
        hunk_ref: hunk.ref_.clone(),
        path: path.into(),
        line_start: from,
        line_end: to,
        excerpt: String::new(),
        caption: "Why".into(),
        notes: vec![],
        stale: false,
    }
}

fn step_of(id: &str, list: Vec<Excerpt>) -> Step {
    let mut step = Step { id: id.into(), title: format!("Step {id}"), narration: "n".into(), ..Step::default() };
    step.set_excerpts(list);
    step
}

/// The diff of the first commit: `a.txt` with one hunk of two lines (`one` unchanged, `two` added) and, in the second, `b.txt`.
#[test]
fn a_step_with_several_excerpts_stays_when_each_fits_and_its_flat_fields_are_made_to_mirror_the_first() {
    let f = fixture();
    let index = index_of(&f.first);
    let hunk = &index.files[0].hunks[0];
    assert_eq!(hunk.lines.len(), 2);
    let walkthrough = |steps: Vec<Step>| Walkthrough { kind: WalkthroughKind::Walkthrough, steps, ..summary_walkthrough() };
    let mut good = step_of("s1", vec![excerpt_on(hunk, "a.txt", 0, 0), excerpt_on(hunk, "a.txt", 1, 1)]);
    good.also = vec![AlsoFile { path: "a.txt".into(), note: None }, AlsoFile { path: "gone.txt".into(), note: Some("Not in the diff.".into()) }];
    // A file that says something else in its flat fields than its first excerpt does is read as the first excerpt says.
    good.path = "elsewhere.txt".into();
    good.line_start = 9;
    let read = fit_walkthrough(walkthrough(vec![good]), &index);
    assert_eq!(read.kind, WalkthroughKind::Walkthrough);
    let step = &read.steps[0];
    assert_eq!((step.path.as_str(), step.line_start, step.line_end, step.hunk_ref.as_str()), ("a.txt", 0, 0, hunk.ref_.as_str()));
    assert_eq!(step.excerpts.len(), 2);
    assert_eq!(step.also, vec![AlsoFile { path: "a.txt".into(), note: None }], "an `also` file that is not in the diff is dropped");
}

#[test]
fn a_step_with_an_excerpt_that_does_not_fit_the_diff_is_dropped_and_the_reason_names_the_excerpt() {
    let f = fixture();
    let index = index_of(&f.first);
    let hunk = &index.files[0].hunks[0];
    let first = excerpt_on(hunk, "a.txt", 0, 0);
    let mut gone = excerpt_on(hunk, "a.txt", 1, 1);
    gone.hunk_id = "0123456789ab".into();
    let mut note_out = excerpt_on(hunk, "a.txt", 1, 1);
    note_out.notes = vec![ExcerptNote { line: 1, title: "T".into(), body: "B".into() }];
    let mut note_in = excerpt_on(hunk, "a.txt", 1, 1);
    note_in.notes = vec![ExcerptNote { line: 0, title: "T".into(), body: "B".into() }];
    let past = excerpt_on(hunk, "a.txt", 1, 2);
    let other_file = excerpt_on(hunk, "b.txt", 1, 1);
    let steps = vec![
        step_of("s1", vec![first.clone(), gone]),
        step_of("s2", vec![first.clone(), note_out]),
        step_of("s3", vec![first.clone(), past]),
        step_of("s4", vec![first.clone(), other_file]),
        step_of("s5", vec![first.clone(), excerpt_on(hunk, "a.txt", 0, 1)]),
        step_of("s6", vec![first.clone(), note_in]),
    ];
    let read = fit_walkthrough(Walkthrough { kind: WalkthroughKind::Walkthrough, steps, ..summary_walkthrough() }, &index);
    assert_eq!(read.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s6"], "only the step whose excerpts all fit stays");
    // With nothing left the file is a summary that says why, naming the excerpt.
    let none = fit_walkthrough(
        Walkthrough {
            kind: WalkthroughKind::Walkthrough,
            steps: vec![step_of("s1", vec![first.clone(), excerpt_on(hunk, "a.txt", 1, 2)]), step_of("s2", vec![first.clone(), excerpt_on(hunk, "a.txt", 0, 1)]), step_of("s3", vec![first, excerpt_on(hunk, "b.txt", 1, 1)])],
            ..summary_walkthrough()
        },
        &index,
    );
    let reasons = none.meta.fallback_reasons.expect("reasons");
    assert_eq!(none.kind, WalkthroughKind::Summary);
    assert_eq!(reasons.len(), 3, "{reasons:?}");
    assert!(reasons[0].starts_with("step s1: excerpt 2: lines 1 to 2 are not inside its hunk of 2 lines"), "{reasons:?}");
    assert!(reasons[1].starts_with("step s2: excerpt 2: it shares lines of ") && reasons[1].contains("with an earlier excerpt"), "{reasons:?}");
    assert!(reasons[2].starts_with("step s3: excerpt 2: its hunk is in a.txt, not b.txt"), "{reasons:?}");
}

#[test]
fn a_file_with_several_excerpts_is_saved_and_read_back_whole_and_one_without_is_untouched_by_the_hold() {
    let f = fixture();
    let index = index_of(&f.first);
    let dir = session_dir_in(&f.home.path, &f.first).expect("dir");
    let hunk = &index.files[0].hunks[0];
    let mut rich = step_of("s1", vec![excerpt_on(hunk, "a.txt", 0, 0), excerpt_on(hunk, "a.txt", 1, 1)]);
    rich.look = Some(Look { reason: "Any reason of ten or more.".into(), kind: Some(LookKind::Product) });
    rich.questions = vec!["Is it enough?".into()];
    let plain = step_of("s2", vec![Excerpt { caption: String::new(), ..excerpt_on(hunk, "a.txt", 0, 1) }]);
    assert!(plain.excerpts.is_empty());
    let walkthrough = Walkthrough { kind: WalkthroughKind::Walkthrough, steps: vec![rich, plain], ..summary_walkthrough() };
    save_walkthrough(&dir, &walkthrough).expect("save");
    let read = read_walkthrough(&dir, &index).expect("read").expect("a walkthrough");
    assert_eq!(read, walkthrough);
}

#[test]
fn review_9_a_write_that_must_not_replace_leaves_a_file_that_is_there_and_a_dangling_link_alone() {
    let dir = temp_dir();
    let path = dir.path.join("walkthrough.json");
    write_atomic_new(&path, b"first").expect("nothing there: written");
    assert_eq!(fs::read(&path).expect("read"), b"first");
    let err = write_atomic_new(&path, b"second").expect_err("a file is there");
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path).expect("read"), b"first");
    fs::remove_file(&path).expect("rm");
    std::os::unix::fs::symlink(dir.path.join("nowhere"), &path).expect("link");
    assert_eq!(write_atomic_new(&path, b"third").expect_err("a link is there").kind(), std::io::ErrorKind::AlreadyExists);
    assert!(fs::symlink_metadata(&path).expect("still the link").file_type().is_symlink());
    assert_eq!(names(&dir.path), ["walkthrough.json"], "no temp file is left behind");
    // The replacing write still replaces.
    fs::remove_file(&path).expect("rm");
    write_atomic(&path, b"a").expect("write");
    write_atomic(&path, b"b").expect("replace");
    assert_eq!(fs::read(&path).expect("read"), b"b");
}

fn file_with(text: &str) -> (Temp, PathBuf) {
    let dir = temp_dir();
    let path = dir.path.join("session.json");
    fs::write(&path, text).expect("write");
    (dir, path)
}

#[test]
fn read_change_file_returns_the_change_and_drops_fields_that_are_not_part_of_it() {
    let f = fixture();
    let mut value = serde_json::to_value(&f.first).expect("value");
    value["openedAt"] = "x".into();
    value["extra"] = 1.into();
    let (_dir, path) = file_with(&value.to_string());
    assert_eq!(read_change_file(&path).expect("change"), f.first);
}

#[test]
fn read_change_file_fails_for_a_missing_file_and_for_text_that_is_not_json_leaving_the_file_in_place() {
    assert!(read_change_file(&temp_dir().path.join("missing.json")).is_err());
    let (_dir, path) = file_with("{ nope");
    assert!(read_change_file(&path).is_err());
    assert_eq!(fs::read_to_string(&path).expect("read"), "{ nope");
}

#[test]
fn read_change_file_refuses_what_it_could_not_trust() {
    let f = fixture();
    let base = serde_json::to_value(&f.first).expect("value");
    let with = |key: &str, value: serde_json::Value| {
        let mut v = base.clone();
        v[key] = value;
        v
    };
    let cases = [
        ("a short base", with("base", f.first.base[..12].into())),
        ("a head that is not hex", with("head", "HEAD".into())),
        ("an option as head", with("head", "--output=/tmp/x".into())),
        ("a relative repoRoot", with("repoRoot", "some/repo".into())),
        ("an unsafe repoKey", with("repoKey", "../up".into())),
        ("a short commit sha", with("commits", serde_json::json!([{ "sha": "abc", "subject": "s", "body": "" }]))),
        ("a text pr", with("pr", "12".into())),
        ("a zero pr", with("pr", 0.into())),
        ("an unknown forge", with("forge", "bitbucket".into())),
        ("a missing title", with("title", serde_json::Value::Null)),
        ("an array", serde_json::json!([])),
        ("null", serde_json::Value::Null),
    ];
    for (name, value) in cases {
        let (_dir, path) = file_with(&value.to_string());
        assert!(read_change_file(&path).is_err(), "{name}");
    }
}

#[test]
fn now_iso_has_the_shape_of_to_iso_string() {
    let s = now_iso();
    assert_eq!(s.len(), 24, "{s}");
    assert!(s.starts_with("20") && s.ends_with('Z') && s.as_bytes()[10] == b'T');
}

#[test]
fn load_coverage_reads_file_views_and_ignores_unknown_keys_without_setting_the_file_aside() {
    let dir = temp_dir();
    let text = r#"{ "version": 1, "hunks": {}, "later": 1,
        "files": { "a.ts": { "viewed": true, "digest": "0123456789ab", "extra": [1] } } }"#;
    fs::write(dir.path.join(COVERAGE_FILE), text).expect("write");
    let c = load_coverage(&dir.path).expect("load");
    assert_eq!(c.files["a.ts"], FileView { viewed: true, digest: "0123456789ab".into() });
    assert_eq!(names(&dir.path), vec![COVERAGE_FILE.to_string()], "nothing was moved aside");

    save_coverage(&dir.path, &c).expect("save");
    assert_eq!(load_coverage(&dir.path).expect("load"), c);
}

#[test]
fn an_old_coverage_file_without_files_loads_and_saves_back_without_the_key() {
    let dir = temp_dir();
    fs::write(dir.path.join(COVERAGE_FILE), r#"{"version":1,"hunks":{}}"#).expect("write");
    let c = load_coverage(&dir.path).expect("load");
    assert!(c.files.is_empty());
    save_coverage(&dir.path, &c).expect("save");
    assert!(!fs::read_to_string(dir.path.join(COVERAGE_FILE)).expect("read").contains("files"));
}
