//! What the generator records of the lines the model did not see whole: `meta.omittedHunks`, `meta.cutHunks`, `meta.appendedFiles`,
//! and `WalkthroughMeta::unseen_hunks`, which resolves the first two through the diff.
mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use common::*;
use rundr_explain::diff;
use rundr_explain::generator::{GenOpts, Status, generate};
use rundr_explain::model::*;
use serde_json::{Value, json};

fn meta_with(omitted: Option<Vec<&str>>, cut: Option<Vec<&str>>) -> WalkthroughMeta {
    let list = |l: Option<Vec<&str>>| l.map(|l| l.into_iter().map(String::from).collect());
    WalkthroughMeta {
        generated_at: "2026-11-25T10:00:00.000Z".into(),
        cli: Cli::Claude,
        model: None,
        attempts: 1,
        base: "a".repeat(40),
        head: "b".repeat(40),
        tools_off: None,
        fallback_reasons: None,
        omitted_hunks: list(omitted),
        cut_hunks: list(cut),
        appended_files: None,
        stale_from: None,
        instructions: None,
    }
}

fn two_files() -> DiffIndex {
    diff_of(vec![
        file_of("src/a.rs", vec![hunk_of("H1", &["+a"]), hunk_of("H2", &["+b"])]),
        file_of("src/b.rs", vec![hunk_of("H3", &["+c"])]),
    ])
}

#[test]
fn unseen_hunks_resolves_refs_through_the_diff_in_the_order_given_and_skips_unknown_ones() {
    let meta = meta_with(Some(vec!["H3", "H9", "H1"]), Some(vec!["H2", "H0"]));
    let unseen = meta.unseen_hunks(&two_files());
    let note = |path: &str, r: &str, id: &str| HunkNote { path: path.into(), hunk_ref: r.into(), hunk_id: id.into() };
    assert_eq!(unseen.omitted, vec![note("src/b.rs", "H3", "id-h3"), note("src/a.rs", "H1", "id-h1")]);
    assert_eq!(unseen.cut, vec![note("src/a.rs", "H2", "id-h2")]);
}

#[test]
fn unseen_hunks_is_empty_when_nothing_is_recorded() {
    assert_eq!(meta_with(None, None).unseen_hunks(&two_files()), Unseen::default());
}

#[test]
fn the_new_meta_keys_round_trip_and_an_old_file_without_them_loads_and_saves_unchanged() {
    let mut meta = meta_with(Some(vec!["H2"]), Some(vec!["H1"]));
    meta.appended_files = Some(vec!["src/a.rs".into()]);
    let value = serde_json::to_value(&meta).expect("json");
    assert_eq!(value["omittedHunks"], json!(["H2"]));
    assert_eq!(value["cutHunks"], json!(["H1"]));
    assert_eq!(value["appendedFiles"], json!(["src/a.rs"]));
    let back: WalkthroughMeta = serde_json::from_value(value).expect("loads");
    assert_eq!(back, meta);

    let old = json!({ "generatedAt": "x", "cli": "claude", "model": null, "attempts": 1, "base": "a".repeat(40), "head": "b".repeat(40) });
    let loaded: WalkthroughMeta = serde_json::from_value(old.clone()).expect("an old meta loads");
    assert_eq!((loaded.omitted_hunks, loaded.cut_hunks, loaded.appended_files), (None, None, None));
    assert_eq!(serde_json::to_value(meta_with(None, None).clone()).expect("json").get("omittedHunks"), None);
}

// ---- the generator records them ----

struct Run {
    out: PathBuf,
    _work: Temp,
    meta: Value,
    walkthrough: Walkthrough,
}

fn generate_with(repo: &Temp, change: ResolvedChange, work: Temp, answer: impl FnOnce(&DiffIndex) -> Value) -> Run {
    let (_, diff) = diff::load(&repo.path, &change.base, &change.head).expect("diff");
    let bin = make_bin(&work, Claude::Fake);
    bin.set(&Scenario { calls: answers(&[&answer(&diff).to_string()]), ..Scenario::default() });
    let out = work.path.join("out/walkthrough.json");
    let mut opts = GenOpts::new(change);
    opts.out = Some(out.clone());
    opts.timeout = Duration::from_secs(60);
    opts.env = bin.env(&[]);
    opts.home = work.path.join("home");
    opts.tmp = bin.tmp();
    let outcome = generate(opts, &|_| {}).expect("outcome");
    assert_eq!(outcome.status, Status::Walkthrough);
    let raw: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    let walkthrough: Walkthrough = serde_json::from_value(raw.clone()).expect("a walkthrough");
    Run { out, _work: work, meta: raw["meta"].clone(), walkthrough }
}

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().expect("a list").iter().map(|v| v.as_str().expect("text")).collect()
}

#[test]
fn a_diff_over_the_budget_records_the_omitted_hunk_and_the_cut_one() {
    // `a.ts` is small; `b.ts` and `c.ts` each have 200 lines of 900 characters, so each is cut at 160 lines and together they are over the budget:
    // the first of the two equal blocks goes, and the other is shown cut.
    let repo = make_repo();
    write(&repo.path, "README.md", "base\n");
    let base = commit_all(&repo.path, "base");
    let long = |name: &str| (0..200).map(|i| format!("// {name} {i} {}\n", "x".repeat(900))).collect::<String>();
    write(&repo.path, "a.ts", lines("const a =", 20));
    write(&repo.path, "b.ts", long("b"));
    write(&repo.path, "c.ts", long("c"));
    let head = commit_all(&repo.path, "head");
    let mut change = change_of();
    change.repo_root = repo.path.display().to_string();
    change.base = base;
    change.head = head;

    let run = generate_with(&repo, change, temp_dir(), |diff| {
        let only_a = DiffIndex { files: diff.files.iter().filter(|f| f.path == "a.ts").cloned().collect(), ..diff.clone() };
        good_answer(&only_a)
    });
    let (_, diff) = diff::load(&repo.path, &run.walkthrough.meta.base, &run.walkthrough.meta.head).expect("diff");
    let ref_of = |path: &str| diff.files.iter().find(|f| f.path == path).expect("file").hunks[0].ref_.clone();
    assert_eq!(strings(&run.meta["omittedHunks"]), [ref_of("b.ts")]);
    assert_eq!(strings(&run.meta["cutHunks"]), [ref_of("c.ts")]);
    // Both files were left off the tour: the omitted one is "too large", the cut one is simply not placed; both are named, in diff order.
    assert_eq!(strings(&run.meta["appendedFiles"]), ["b.ts", "c.ts"]);

    let unseen = run.walkthrough.meta.unseen_hunks(&diff);
    assert_eq!(unseen.omitted.iter().map(|n| (n.path.as_str(), n.hunk_ref.as_str())).collect::<Vec<_>>(), [("b.ts", ref_of("b.ts").as_str())]);
    assert_eq!(unseen.cut.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), ["c.ts"]);
    let _ = &run.out;
}

#[test]
fn a_walkthrough_that_leaves_files_out_records_the_appended_ones_and_no_hunks() {
    let w = gen_repo();
    let work = temp_dir();
    let run = generate_with(&w.repo, w.change.clone(), work, good_answer);
    // The lockfile and the deleted file are never shown to the model and the answer places neither.
    assert_eq!(strings(&run.meta["appendedFiles"]), ["package-lock.json", "src/old.ts"]);
    assert!(run.meta.get("omittedHunks").is_none() && run.meta.get("cutHunks").is_none(), "{}", run.meta);
}

#[test]
fn a_clean_run_writes_none_of_the_keys() {
    let w = gen_repo();
    let run = generate_with(&w.repo, w.change.clone(), temp_dir(), |diff| {
        let mut answer = good_answer(diff);
        answer["rest"] = json!([{ "title": "Mechanical", "note": "Not reviewed line by line.", "files": ["package-lock.json", "src/old.ts"] }]);
        answer
    });
    let text = fs::read_to_string(&run.out).expect("file");
    for key in ["omittedHunks", "cutHunks", "appendedFiles"] {
        assert!(!text.contains(key), "{key} in {text}");
    }
    assert_eq!(run.walkthrough.meta.unseen_hunks(&diff::load(&w.repo.path, &w.base, &w.head).expect("diff").1), Unseen::default());
}
