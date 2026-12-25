//! Full coverage: a file the model placed nowhere is completed into a rest group, by `rest::complete` and by a whole run.
use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use rundr_git::diff;
use rundr_explain::generator::prompt::RefSet;
use rundr_explain::generator::rest::{NOT_PLACED_NOTE, NOT_PLACED_TITLE, NOT_SHOWN_TITLE, complete};
use rundr_explain::generator::{GenOpts, Status, generate};
use rundr_explain::model::*;
use rundr_git::model::*;
use rundr_explain::store::read_walkthrough;
use serde_json::{Value, json};

// ---- rest::complete ----

fn step_in(path: &str) -> Step {
    Step {
        id: "s1".into(),
        title: "T".into(),
        narration: "N".into(),
        hunk_id: "0123456789ab".into(),
        hunk_ref: "H1".into(),
        path: path.into(),
        line_start: 0,
        line_end: 0,
        excerpt: "+x".into(),
        focus: vec![],
        edges: vec![],
        look: None,
        ..Step::default()
    }
}

fn group(title: &str, files: &[&str]) -> RestGroup {
    RestGroup { title: title.into(), note: "Nothing to read.".into(), files: files.iter().map(|f| f.to_string()).collect() }
}

fn hunk(n: usize) -> Hunk {
    hunk_of(&format!("H{n}"), &["+x;"])
}

/// One file of each kind, in this order.
fn kinds() -> DiffIndex {
    diff_of(vec![
        file_of("a-placed.ts", vec![hunk(1)]),
        with(file_of("b-lock.json", vec![hunk(2)]), |f| f.is_lock = true),
        file_of("c-left.ts", vec![hunk(3)]),
        with(file_of("d-image.png", vec![]), |f| f.binary = true),
        with(file_of("e-gone.ts", vec![hunk(4)]), |f| f.status = FileStatus::Deleted),
        file_of("f-big.ts", vec![hunk(5)]),
        with(file_of("g-link", vec![]), |f| f.typechange = true),
        file_of("h-left.ts", vec![hunk(6)]),
        file_of("i-model.ts", vec![hunk(7)]),
        file_of("j-empty.ts", vec![]),
    ])
}

fn shown() -> RefSet {
    ["H1", "H3", "H6", "H7"].into_iter().collect()
}

#[test]
fn complete_appends_what_was_not_shown_then_what_was_left_out_in_diff_order() {
    let rest = complete(vec![group("Mine", &["i-model.ts"])], &[step_in("a-placed.ts")], &kinds(), &shown());
    assert_eq!(
        rest,
        vec![
            group("Mine", &["i-model.ts"]),
            RestGroup {
                title: NOT_SHOWN_TITLE.into(),
                note: "The model was not shown the lines of these files (lockfile, binary file, type change, deleted file, too large).".into(),
                files: vec!["b-lock.json".into(), "d-image.png".into(), "e-gone.ts".into(), "f-big.ts".into(), "g-link".into()],
            },
            RestGroup { title: NOT_PLACED_TITLE.into(), note: NOT_PLACED_NOTE.into(), files: vec!["c-left.ts".into(), "h-left.ts".into(), "j-empty.ts".into()] },
        ]
    );
    assert_eq!(NOT_PLACED_NOTE, "The walkthrough did not place these files.");
}

#[test]
fn complete_names_only_the_kinds_present_in_a_fixed_order() {
    let diff = diff_of(vec![with(file_of("x-gone.ts", vec![hunk(1)]), |f| f.status = FileStatus::Deleted), with(file_of("y-lock.json", vec![hunk(2)]), |f| f.is_lock = true)]);
    let rest = complete(vec![], &[], &diff, &RefSet::new());
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].note, "The model was not shown the lines of these files (lockfile, deleted file).");
    assert_eq!(rest[0].files, ["x-gone.ts", "y-lock.json"]);
}

#[test]
fn complete_appends_nothing_when_every_file_is_placed_and_never_an_empty_group() {
    let diff = diff_of(vec![file_of("a.ts", vec![hunk(1)]), with(file_of("b.json", vec![hunk(2)]), |f| f.is_lock = true)]);
    let mine = vec![group("Lock", &["b.json"])];
    assert_eq!(complete(mine.clone(), &[step_in("a.ts")], &diff, &shown()), mine);
    assert_eq!(complete(vec![], &[], &diff_of(vec![]), &shown()), vec![]);
    // Only one of the two appended groups is needed.
    let only_left = complete(mine.clone(), &[], &diff, &shown());
    assert_eq!(only_left.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Lock", NOT_PLACED_TITLE]);
}

#[test]
fn complete_leaves_a_file_the_model_placed_where_it_put_it_even_when_it_was_not_shown() {
    let diff = diff_of(vec![with(file_of("b.json", vec![hunk(2)]), |f| f.is_lock = true), file_of("big.ts", vec![hunk(9)])]);
    let mine = vec![group("Mine", &["b.json", "big.ts"])];
    assert_eq!(complete(mine.clone(), &[], &diff, &RefSet::new()), mine);
}

#[test]
fn complete_counts_a_file_with_one_shown_hunk_as_shown() {
    let diff = diff_of(vec![file_of("two.ts", vec![hunk(1), hunk(2)])]);
    let rest = complete(vec![], &[], &diff, &["H2"].into_iter().collect());
    assert_eq!((rest[0].title.as_str(), rest.len()), (NOT_PLACED_TITLE, 1));
}

// ---- a run ----

struct World {
    repo: GenRepo,
    bin: Bin,
    diff: DiffIndex,
    answer: Value,
}

fn world(answers_of: impl FnOnce(&Value, &DiffIndex) -> Vec<Value>) -> World {
    let repo = gen_repo();
    let (_, diff) = diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let texts: Vec<String> = answers_of(&answer, &diff).iter().map(Value::to_string).collect();
    let bin = make_bin(&repo.work, Claude::Fake);
    bin.set(&Scenario { calls: answers(&texts.iter().map(String::as_str).collect::<Vec<_>>()), ..Scenario::default() });
    World { repo, bin, diff, answer }
}

fn target(world: &World) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    world.repo.work.path.join(format!("rest-{}", COUNT.fetch_add(1, Ordering::Relaxed))).join("walkthrough.json")
}

fn run(world: &World, out: &Path) -> Walkthrough {
    let mut opts = GenOpts::new(world.repo.change.clone());
    opts.out = Some(out.to_path_buf());
    opts.timeout = Duration::from_secs(20);
    opts.env = world.bin.env(&[]);
    opts.home = world.repo.work.path.join("home");
    opts.tmp = world.bin.tmp();
    let outcome = generate(opts, &|_| {}).expect("outcome");
    assert_eq!(outcome.status, Status::Walkthrough, "{outcome:?}");
    serde_json::from_slice(&fs::read(out).expect("file")).expect("a walkthrough")
}

/// The file of the first step, and the file the visible changes have besides it.
fn tour_file_and_other(answer: &Value, diff: &DiffIndex) -> (String, String) {
    let reference = answer["steps"][0]["hunk"].as_str().expect("ref");
    let tour = diff.files.iter().find(|f| f.hunks.iter().any(|h| h.ref_ == reference)).expect("file").path.clone();
    let other = if tour == "src/queue.ts" { "src/retry.ts" } else { "src/queue.ts" };
    (tour, other.to_string())
}

/// Every step of the answer is the first one: one file only is on the tour.
fn one_file(answer: &Value) -> Value {
    let mut one = answer.clone();
    let first = one["steps"][0].clone();
    one["steps"] = json!([first.clone(), first.clone(), first]);
    one
}

#[test]
fn a_file_the_model_left_out_is_appended_and_lockfile_and_deleted_files_go_to_not_shown() {
    let w = world(|answer, _| vec![one_file(answer)]);
    let out = target(&w);
    let t = run(&w, &out);
    let (_, other) = tour_file_and_other(&w.answer, &w.diff);
    assert_eq!(
        t.rest,
        vec![
            RestGroup {
                title: NOT_SHOWN_TITLE.into(),
                note: "The model was not shown the lines of these files (lockfile, deleted file).".into(),
                files: vec!["package-lock.json".into(), "src/old.ts".into()],
            },
            RestGroup { title: NOT_PLACED_TITLE.into(), note: NOT_PLACED_NOTE.into(), files: vec![other] },
        ]
    );
}

#[test]
fn the_file_written_with_look_and_rest_loads_through_the_store() {
    let w = world(|answer, _| {
        let mut one = one_file(answer);
        one["steps"][0]["look"] = json!({ "reason": "Callers relied on endless retries." });
        vec![one]
    });
    let out = target(&w);
    let written = run(&w, &out);
    assert_eq!(written.steps[0].look, Some(Look::new("Callers relied on endless retries.")));
    assert!(written.steps[1].look.is_none());
    let raw: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    assert_eq!(raw["steps"][0]["look"], json!({ "reason": "Callers relied on endless retries." }));
    assert!(raw["rest"].is_array());
    let loaded = read_walkthrough(out.parent().expect("dir"), &w.diff).expect("read").expect("a walkthrough");
    assert_eq!(loaded, written);
}
