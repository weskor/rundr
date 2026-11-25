//! Port of `tests/unit/gen/generate.test.ts`: one generator run against the fake `claude` and a real repository.
mod common;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use rundr_explain::diff;
use rundr_explain::generator::llm::{Cancel, Reason};
use rundr_explain::generator::{GenError, GenOpts, Outcome, Phase, Progress, Status, generate};
use rundr_explain::model::*;
use serde_json::{Value, json};

const EXISTING: &str = "{\"version\":1,\"kind\":\"walkthrough\",\"title\":\"The walkthrough Wes already has\"}\n  trailing bytes\n";
const BAD_REASON: &str = "step 2: hunk \"H99\" does not exist in the diff";

struct World {
    repo: GenRepo,
    bin: Bin,
    diff: DiffIndex,
    good: String,
    bad: String,
}

fn world(calls: impl FnOnce(&str, &str) -> Vec<Call>) -> World {
    let repo = gen_repo();
    let (_, diff) = diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let good = answer.to_string();
    let mut broken = answer.clone();
    broken["steps"][1]["hunk"] = json!("H99");
    let bad = broken.to_string();
    let bin = make_bin(&repo.work, Claude::Fake);
    bin.set(&Scenario { calls: calls(&good, &bad), ..Scenario::default() });
    World { repo, bin, diff, good, bad }
}

fn target(world: &World, existing: bool) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let path = world.repo.work.path.join(format!("out-{}", COUNT.fetch_add(1, Ordering::Relaxed))).join("walkthrough.json");
    if existing {
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, EXISTING).expect("existing file");
    }
    path
}

fn opts(world: &World, out: &Path) -> GenOpts {
    let mut opts = GenOpts::new(world.repo.change.clone());
    opts.out = Some(out.to_path_buf());
    opts.timeout = Duration::from_secs(20);
    opts.env = world.bin.env(&[]);
    opts.home = world.repo.work.path.join("home");
    opts.tmp = world.bin.tmp();
    opts
}

/// What a run against the fake claude says it did: claude answered, and said no more about the choice.
fn claude_outcome(status: Status, out: &Path, attempts: u32, reasons: Vec<String>) -> Outcome {
    Outcome { status, path: out.display().to_string(), attempts, reasons, cli: Cli::Claude, model: Some("claude-fake-1".into()), tools_off: None, notes: vec![] }
}

fn run(world: &World, out: &Path, force: bool) -> Result<Outcome, GenError> {
    let mut o = opts(world, out);
    o.force = force;
    generate(o, &|_| {})
}

fn phases(o: GenOpts) -> (Result<Outcome, GenError>, Vec<Progress>) {
    let seen = RefCell::new(Vec::new());
    let result = generate(o, &|p| seen.borrow_mut().push(p));
    (result, seen.into_inner())
}

fn written(path: &Path) -> Walkthrough {
    serde_json::from_slice(&fs::read(path).expect("file")).expect("a walkthrough")
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).expect("dir").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// The existing file is byte-identical and nothing else (a temp file) was left beside it.
fn expect_untouched(path: &Path) {
    assert_eq!(fs::read(path).expect("file"), EXISTING.as_bytes());
    assert_eq!(names(path.parent().expect("parent")), ["walkthrough.json"]);
}

fn model_error(result: Result<Outcome, GenError>) -> Reason {
    match result {
        Err(GenError::Model(err)) => err.reason,
        other => panic!("expected a model CLI error, got {other:?}"),
    }
}

fn phase_names(seen: &[Progress]) -> Vec<Phase> {
    seen.iter().map(|p| p.phase).collect()
}

// ---- a good answer ----

#[test]
fn a_good_answer_writes_a_checked_walkthrough_after_one_call() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, false);
    let mut o = opts(&w, &out);
    o.force = false;
    let (result, seen) = phases(o);
    let outcome = result.expect("outcome");

    assert_eq!(outcome, claude_outcome(Status::Walkthrough, &out, 1, vec![]));
    assert_eq!(w.bin.kinds(), ["help", "auth", "print"]);
    assert_eq!(phase_names(&seen), [Phase::Diff, Phase::Call, Phase::Validate, Phase::Write]);
    assert_eq!(names(out.parent().expect("parent")), ["walkthrough.json"]);

    let t = written(&out);
    assert_eq!(t.kind, WalkthroughKind::Walkthrough);
    assert_eq!(t.title, "Retry failed jobs");
    assert_eq!(t.steps.len(), 3);
    assert_eq!((t.meta.cli, t.meta.model.as_deref(), t.meta.attempts), (Cli::Claude, Some("claude-fake-1"), 1));
    assert_eq!((t.meta.base.as_str(), t.meta.head.as_str()), (w.repo.base.as_str(), w.repo.head.as_str()));
    assert_eq!(t.meta.fallback_reasons, None);
    let raw: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    assert!(raw["meta"].get("fallbackReasons").is_none());
    let hunks: Vec<&Hunk> = w.diff.files.iter().flat_map(|f| &f.hunks).collect();
    for step in &t.steps {
        let hunk = hunks.iter().find(|h| h.id == step.hunk_id).expect("hunk");
        assert_eq!(hunk.ref_, step.hunk_ref);
        let lines = &hunk.lines[step.line_start as usize..=step.line_end as usize];
        assert_eq!(step.excerpt, lines.iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n"));
    }
}

#[test]
fn sends_the_diff_in_the_prompt_without_the_lockfile_and_deleted_hunks_and_reads_a_fenced_answer() {
    let w = world(|good, _| answers(&[&format!("Here it is:\n```json\n{good}\n```\n")]));
    let out = target(&w, false);
    let mut o = opts(&w, &out);
    o.model = Some("sonnet".to_string());
    assert_eq!(generate(o, &|_| {}).expect("outcome").status, Status::Walkthrough);
    let call = &w.bin.prints()[0];
    assert_eq!(call.argv.last().map(String::as_str), Some("--model=sonnet"));
    for text in [
        "+import { retry } from './retry';",
        "+      await retry(() => job.run(), 3);",
        "package-lock.json [lockfile, hunks not shown]",
        "src/old.ts [deleted file, hunks not shown]",
        "Three tries, then the error is thrown.",
    ] {
        assert!(call.stdin.contains(text), "{text}");
    }
    assert!(!call.stdin.contains("lockfileVersion"));
    assert!(!call.stdin.contains("legacy = true"));
}

#[test]
fn writes_to_the_session_folder_when_no_target_is_given() {
    let w = world(|good, _| answers(&[good]));
    let mut o = opts(&w, Path::new("unused"));
    o.out = None;
    let outcome = generate(o, &|_| {}).expect("outcome");
    let expected = w
        .repo
        .work
        .path
        .join("home/sessions")
        .join(&w.repo.change.repo_key)
        .join(format!("{}..{}", &w.repo.base[..12], &w.repo.head[..12]))
        .join("walkthrough.json");
    assert_eq!((outcome.status, outcome.path.as_str()), (Status::Walkthrough, expected.to_str().expect("utf-8")));
    assert_eq!(written(&expected).kind, WalkthroughKind::Walkthrough);
    // The second run finds it there and refuses without force.
    let mut again = opts(&w, Path::new("unused"));
    again.out = None;
    assert!(matches!(generate(again, &|_| {}), Err(GenError::Existing { .. })));
}

// ---- failed checks ----

#[test]
fn bad_then_good_one_retry_whose_prompt_carries_the_reasons_and_the_previous_answer() {
    let w = world(|good, bad| answers(&[bad, good]));
    let out = target(&w, false);
    let (result, seen) = phases(opts(&w, &out));
    let outcome = result.expect("outcome");

    assert_eq!(outcome, claude_outcome(Status::Walkthrough, &out, 2, vec![]));
    assert_eq!(
        phase_names(&seen),
        [Phase::Diff, Phase::Call, Phase::Validate, Phase::Retry, Phase::Call, Phase::Validate, Phase::Write]
    );
    let calls: Vec<Option<u32>> = seen.iter().filter(|p| p.phase == Phase::Call).map(|p| p.attempt).collect();
    assert_eq!(calls, [Some(1), Some(2)]);
    let prints = w.bin.prints();
    assert_eq!(prints.len(), 2);
    assert!(!prints[0].stdin.contains("second and last attempt"));
    assert!(prints[1].stdin.contains("second and last attempt"));
    assert!(prints[1].stdin.split('\n').any(|l| l == format!("- {BAD_REASON}")));
    assert!(prints[1].stdin.contains(&w.bad));
    assert!(prints[1].stdin.contains("+import { retry } from './retry';"));
    assert_eq!(written(&out).meta.attempts, 2);
}

#[test]
fn an_answer_with_no_json_object_is_a_failed_check_and_goes_to_the_retry() {
    let w = world(|good, _| answers(&["I am sorry, I cannot summarise this change.", good]));
    let outcome = run(&w, &target(&w, false), false).expect("outcome");
    assert_eq!((outcome.status, outcome.attempts), (Status::Walkthrough, 2));
    assert!(w.bin.prints()[1].stdin.split('\n').any(|l| l == "- no JSON object was found in the answer"));
}

#[test]
fn bad_twice_with_no_existing_file_writes_a_summary_with_no_third_call() {
    let w = world(|good, bad| answers(&[bad, bad, good]));
    let out = target(&w, false);
    let outcome = run(&w, &out, false).expect("outcome");

    assert_eq!(outcome, claude_outcome(Status::Summary, &out, 2, vec![BAD_REASON.to_string()]));
    assert_eq!(w.bin.prints().len(), 2);
    let s = written(&out);
    assert_eq!(s.kind, WalkthroughKind::Summary);
    // The model's own title and summary parsed, so they are used.
    assert_eq!(s.title, "Retry failed jobs");
    assert_eq!(s.summary, "The queue retries a failing job up to three times.");
    assert!(s.nodes.is_empty() && s.edges.is_empty() && s.steps.is_empty());
    assert_eq!((s.meta.cli, s.meta.model.as_deref(), s.meta.attempts), (Cli::Claude, Some("claude-fake-1"), 2));
    assert_eq!(s.meta.fallback_reasons, Some(vec![BAD_REASON.to_string()]));
}

#[test]
fn bad_twice_with_nothing_usable_in_the_answers_falls_back_to_the_change_itself() {
    let w = world(|_, _| answers(&["no json here", "{\"steps\": []}"]));
    let out = target(&w, false);
    assert_eq!(run(&w, &out, false).expect("outcome").status, Status::Summary);
    let s = written(&out);
    assert_eq!(s.title, w.repo.change.title);
    for text in ["Jobs that fail are now retried before the queue gives up.", "- Retry failed jobs", "- added src/retry.ts (+11 -0)"] {
        assert!(s.summary.contains(text), "{text}");
    }
    assert_eq!((s.meta.cli, s.meta.model, s.meta.attempts), (Cli::None, None, 2));
}

#[test]
fn bad_twice_with_an_existing_file_keeps_it_byte_identical_even_with_force() {
    let w = world(|_, bad| answers(&[bad, bad]));
    let out = target(&w, true);
    let outcome = run(&w, &out, true).expect("outcome");
    assert_eq!(outcome, claude_outcome(Status::KeptExisting, &out, 2, vec![BAD_REASON.to_string()]));
    assert_eq!(w.bin.prints().len(), 2);
    expect_untouched(&out);
}

#[test]
fn bad_twice_a_file_that_appeared_during_the_run_is_kept_too() {
    let w = world(|_, bad| answers(&[bad, bad]));
    let out = target(&w, false);
    let o = opts(&w, &out);
    let appear = out.clone();
    let result = generate(o, &|p| {
        if p.phase == Phase::Validate && p.attempt == Some(2) {
            fs::create_dir_all(appear.parent().expect("parent")).expect("dir");
            fs::write(&appear, EXISTING).expect("file");
        }
    });
    assert_eq!(result.expect("outcome").status, Status::KeptExisting);
    expect_untouched(&out);
}

/// A file that is made at the moment the write is announced: after the last look at the target, before the publish.
fn appears_at_write(path: &Path) -> impl Fn(Progress) + '_ {
    move |p| {
        if p.phase == Phase::Write {
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(path, EXISTING).expect("file");
        }
    }
}

#[test]
fn review_9_a_file_that_appears_between_the_last_check_and_the_publish_is_not_replaced_by_a_walkthrough() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, false);
    match generate(opts(&w, &out), &appears_at_write(&out)) {
        Err(GenError::Existing { path, .. }) => assert_eq!(path, out),
        other => panic!("expected Existing, got {other:?}"),
    }
    expect_untouched(&out);
}

#[test]
fn review_9_nor_by_the_fallback_summary_which_keeps_what_came_instead() {
    let w = world(|_, bad| answers(&[bad, bad]));
    let out = target(&w, false);
    let result = generate(opts(&w, &out), &appears_at_write(&out));
    assert_eq!(result.expect("outcome").status, Status::KeptExisting);
    expect_untouched(&out);
}

#[test]
fn review_9_with_force_the_walkthrough_still_replaces_what_appeared() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, false);
    let mut o = opts(&w, &out);
    o.force = true;
    assert_eq!(generate(o, &appears_at_write(&out)).expect("outcome").status, Status::Walkthrough);
    assert_eq!(written(&out).kind, WalkthroughKind::Walkthrough);
}

#[test]
fn a_change_with_no_hunk_to_quote_gets_one_call_and_then_the_summary() {
    let w = world(|_, _| {
        answers(&["{\"title\":\"Nothing to walk through\",\"summary\":\"No lines to show.\",\"nodes\":[],\"edges\":[],\"steps\":[]}"])
    });
    let out = target(&w, false);
    let mut o = opts(&w, &out);
    o.change.base = w.repo.head.clone();
    let outcome = generate(o, &|_| {}).expect("outcome");
    assert_eq!((outcome.status, outcome.attempts), (Status::Summary, 1));
    assert_eq!(w.bin.prints().len(), 1);
    assert!(w.bin.prints()[0].stdin.contains("leave \"nodes\", \"edges\" and \"steps\" as empty lists"));
    let s = written(&out);
    assert_eq!((s.kind, s.title.as_str(), s.summary.as_str()), (WalkthroughKind::Summary, "Nothing to walk through", "No lines to show."));
}

// ---- an existing walkthrough ----

#[test]
fn an_existing_file_without_force_is_refused_before_anything_is_spawned() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, true);
    match run(&w, &out, false) {
        Err(GenError::Existing { path, .. }) => assert_eq!(path, out),
        other => panic!("expected Existing, got {other:?}"),
    }
    assert!(w.bin.records().is_empty());
    expect_untouched(&out);
}

#[test]
fn with_force_a_checked_walkthrough_replaces_it() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, true);
    assert_eq!(run(&w, &out, true).expect("outcome").status, Status::Walkthrough);
    assert_eq!(written(&out).title, "Retry failed jobs");
    assert_eq!(names(out.parent().expect("parent")), ["walkthrough.json"]);
}

#[test]
fn a_file_that_appears_while_the_model_runs_is_not_replaced_without_force() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, false);
    let appear = out.clone();
    let result = generate(opts(&w, &out), &|p| {
        if p.phase == Phase::Validate {
            fs::create_dir_all(appear.parent().expect("parent")).expect("dir");
            fs::write(&appear, EXISTING).expect("file");
        }
    });
    assert!(matches!(result, Err(GenError::Existing { .. })));
    expect_untouched(&out);
}

// ---- model CLI failures write nothing ----

fn failures() -> Vec<(&'static str, Call, Reason)> {
    vec![
        ("a non-zero exit", exit_with(1, "boom\n", ""), Reason::Exit),
        ("an error envelope", error_envelope("Credit balance is too low"), Reason::Envelope),
        ("empty output", empty(), Reason::Empty),
        ("output that is not the envelope", raw("not json\n"), Reason::Envelope),
        ("a timeout", hang(), Reason::Timeout),
    ]
}

fn short(call: &Call) -> Duration {
    if matches!(call, Call::Hang { .. }) { Duration::from_millis(1500) } else { Duration::from_secs(20) }
}

#[test]
fn model_failures_on_the_first_call_with_force_leave_the_existing_file_byte_identical() {
    for (name, call, reason) in failures() {
        let timeout = short(&call);
        let w = world(|_, _| vec![call]);
        let out = target(&w, true);
        let mut o = opts(&w, &out);
        o.force = true;
        o.timeout = timeout;
        assert_eq!(model_error(generate(o, &|_| {})), reason, "{name}");
        assert_eq!(w.bin.prints().len(), 1, "{name}");
        expect_untouched(&out);
    }
}

#[test]
fn model_failures_on_the_retry_write_no_fallback_summary_and_nothing_else() {
    for (name, call, reason) in failures() {
        let timeout = short(&call);
        let w = world(|_, bad| vec![answer(bad), call]);
        let out = target(&w, false);
        let mut o = opts(&w, &out);
        o.timeout = timeout;
        assert_eq!(model_error(generate(o, &|_| {})), reason, "{name}");
        assert_eq!(w.bin.prints().len(), 2, "{name}");
        assert!(!out.exists() && !out.parent().expect("parent").exists(), "{name}");
    }
}

#[test]
fn exit_0_with_a_good_answer_after_the_timeout_fired_is_still_a_failure() {
    let w = world(|good, _| vec![Call::Hang { grandchild: None, on_sigterm: Some(envelope_of(good)) }]);
    let out = target(&w, true);
    let mut o = opts(&w, &out);
    o.force = true;
    o.timeout = Duration::from_millis(1500);
    assert_eq!(model_error(generate(o, &|_| {})), Reason::Timeout);
    assert_eq!(w.bin.kinds(), ["help", "auth", "print", "sigterm"]);
    expect_untouched(&out);
}

#[test]
fn a_cli_that_cannot_be_started_is_a_spawn_failure() {
    let w = world(|_, _| vec![]);
    let broken = make_bin(&w.repo.work, Claude::Broken);
    let out = target(&w, true);
    let mut o = opts(&w, &out);
    o.force = true;
    o.env = broken.env(&[]);
    assert_eq!(model_error(generate(o, &|_| {})), Reason::Spawn);
    expect_untouched(&out);
}

#[test]
fn no_cli_on_path_is_not_found_and_leaves_the_existing_walkthrough_intact() {
    let w = world(|_, _| vec![]);
    let none = make_bin(&w.repo.work, Claude::None);
    assert!(!none.dir.join("claude").exists());
    let out = target(&w, true);
    let mut o = opts(&w, &out);
    o.force = true;
    o.env = none.env(&[]);
    assert_eq!(model_error(generate(o, &|_| {})), Reason::NotFound);
    expect_untouched(&out);

    let fresh = target(&w, false);
    let mut o = opts(&w, &fresh);
    o.env = none.env(&[]);
    assert_eq!(model_error(generate(o, &|_| {})), Reason::NotFound);
    assert!(!fresh.exists());
}

#[test]
fn a_cli_without_tools_or_without_a_subscription_login_never_gets_a_prompt() {
    let w = world(|good, _| answers(&[good]));
    let out = target(&w, true);
    for (scenario, reason) in [
        (Scenario { help_without_tools: true, calls: answers(&[&w.good]), ..Scenario::default() }, Reason::NoToolsFlag),
        (Scenario { auth: "api-key", calls: answers(&[&w.good]), ..Scenario::default() }, Reason::NotSubscription),
    ] {
        w.bin.set(&scenario);
        assert_eq!(model_error(run(&w, &out, true)), reason);
        assert!(w.bin.prints().is_empty());
        expect_untouched(&out);
        let _ = fs::remove_dir_all(w.bin.dir.join("rec"));
    }
}

#[test]
fn a_cancel_during_the_call_kills_the_grandchild_reports_cancelled_and_writes_nothing() {
    let w = world(|_, _| vec![]);
    let pid_file = w.repo.work.path.join("grandchild.pid");
    w.bin.set(&Scenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }], ..Scenario::default() });
    let out = target(&w, true);
    let cancel = Cancel::new();
    let mut o = opts(&w, &out);
    o.force = true;
    o.timeout = Duration::from_secs(60);
    o.cancel = cancel.clone();
    let worker = std::thread::spawn(move || generate(o, &|_| {}));
    assert!(wait_for(Duration::from_secs(20), || read_pid(&pid_file).is_some()), "no grandchild pid");
    let pid = read_pid(&pid_file).expect("pid");
    cancel.cancel();
    assert_eq!(model_error(worker.join().expect("worker")), Reason::Cancelled);
    assert!(wait_for(Duration::from_secs(3), || !is_alive(pid)));
    expect_untouched(&out);
}


