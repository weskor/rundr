//! The must-pass rules of ARCHITECTURE.md section 9 that concern the generator, one named test each. Rules 1, 2, 3
//! and 5 run the `rundr explain generate` command in-process against the fake `claude`; rule 4 runs the checks.
use crate::common;

use std::fs;
use std::path::{Path, PathBuf};

use common::fake::*;
use common::fixtures::*;
use rundr_explain::generator::llm::Cancel;
use rundr_explain::generator::prompt::RefSet;
use rundr_explain::generator::validate::validate;
use serde_json::{Value, json};

const EXISTING: &str = "{\"version\":1,\"kind\":\"walkthrough\",\"title\":\"The walkthrough Wes already has\"}\n";
const SECRETS: [(&str, &str); 7] = [
    ("ANTHROPIC_API_KEY", "sk-ant-secret-1"),
    ("OPENAI_API_KEY", "sk-secret-2"),
    ("GEMINI_API_KEY", "secret-3"),
    ("GOOGLE_API_KEY", "secret-4"),
    ("OPENROUTER_API_KEY", "secret-5"),
    ("ANTHROPIC_AUTH_TOKEN", "secret-6"),
    ("AWS_SECRET_ACCESS_KEY", "secret-7"),
];

struct World {
    repo: GenRepo,
    bin: Bin,
    good: String,
    /// An answer whose step 2 quotes a line that is in no hunk: exit 0 from the CLI, but it fails the checks.
    bad: String,
}

fn world() -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let mut broken = answer.clone();
    broken["steps"][1]["excerpt"] = json!("+this line is in no hunk");
    let bin = make_bin(&repo.work, Claude::Fake);
    World { repo, bin, good: answer.to_string(), bad: broken.to_string() }
}

impl World {
    fn scenario(&self, calls: Vec<Call>) {
        self.bin.set(&Scenario { calls, ..Scenario::default() });
    }

    fn target(&self, existing: bool) -> PathBuf {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = self.repo.work.path.join(format!("out-{n}")).join("walkthrough.json");
        if existing {
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(&path, EXISTING).expect("existing");
        }
        path
    }

    fn generate(&self, env: Vec<(String, String)>, out: &Path, extra: &[&str]) -> Ran {
        let change = format!("--change={}", self.repo.change_file().display());
        let out = format!("--out={}", out.display());
        let mut args = vec!["generate", change.as_str(), out.as_str(), "--json"];
        args.extend_from_slice(extra);
        run_cli(&args, env, &self.repo.work.path, Cancel::new())
    }
}

fn expect_untouched(path: &Path) {
    assert_eq!(fs::read(path).expect("file"), EXISTING.as_bytes());
    assert_eq!(fs::read_dir(path.parent().expect("parent")).expect("dir").count(), 1);
}

#[test]
fn must_pass_1_no_overwrite_without_force() {
    let w = world();
    w.scenario(answers(&[&w.good]));
    let out = w.target(true);
    let ran = w.generate(w.bin.env(&[]), &out, &[]);

    assert_eq!(ran.code, 3);
    assert_eq!(ran.stdout, "");
    assert!(w.bin.records().is_empty(), "the fake CLI was invoked");
    expect_untouched(&out);
    assert_eq!(
        ran.last_error(),
        json!({
            "phase": "error", "code": 3, "reason": "exists",
            "message": format!("A walkthrough already exists at {}. Pass --force to replace it.", out.display()),
        })
    );

    // Only --force replaces it, and then only with a checked walkthrough.
    let forced = w.generate(w.bin.env(&[]), &out, &["--force"]);
    assert_eq!(forced.code, 0, "{}", forced.stderr);
    assert_eq!(Ran::json_lines(&forced.stdout)[0]["status"], "walkthrough");
    let written: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    assert_eq!(written["title"], "Retry failed jobs");
}

#[test]
fn must_pass_3_env_stripped() {
    let w = world();
    w.scenario(answers(&[&w.good]));
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    extra.push(("CLAUDE_CODE_USE_BEDROCK", "1"));
    let env = w.bin.env(&extra);
    let ran = w.generate(env.clone(), &w.target(false), &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);

    let records = w.bin.records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["help", "auth", "print"]);
    for record in &records {
        for (name, value) in SECRETS {
            assert!(!record.env.contains_key(name), "{} reached the {} call", name, record.kind);
            assert!(!record.env.values().any(|v| v == value), "the value of {name} reached the {} call", record.kind);
        }
        assert!(!record.env.contains_key("CLAUDE_CODE_USE_BEDROCK"));
    }
    // They were stripped for the child, not removed from the parent's environment.
    assert!(SECRETS.iter().all(|(name, _)| env.iter().any(|(k, _)| k == name)));
}

#[test]
fn must_pass_4_excerpt_contiguous_in_order() {
    // H1, by index: 0 context, 1 removed, 2 added, 3 context.
    let hunk = hunk_of("H1", &[" async function drain() {", "-  await job.run();", "+  await retry(job.run);", " }"]);
    let diff = diff_of(vec![file_of("src/queue.ts", vec![hunk])]);
    let included: RefSet = ["H1"].into_iter().collect();
    let answer = |excerpt: &str| {
        let step = |title: &str| json!({ "title": title, "narration": NARRATION, "hunk": "H1", "excerpt": excerpt, "focus": ["queue"], "edges": [] });
        json!({
            "title": "T", "summary": "S",
            "nodes": [{ "id": "queue", "label": "Queue", "kind": "module" }, { "id": "retry", "label": "Retry", "kind": "function" }],
            "edges": [],
            "steps": [step("one"), step("two"), step("three")],
        })
    };
    let reasons = |excerpt: &str| -> Vec<String> { validate(&answer(excerpt), &diff, &included).err().map(|r| r.reasons).unwrap_or_default() };
    let not_a_run = |n: usize| format!("step {n}: excerpt is not a run of consecutive lines of H1; copy the lines exactly, in order, with their markers, skipping none");

    // A contiguous, ordered run with its markers passes.
    assert!(reasons("-  await job.run();\n+  await retry(job.run);").is_empty());
    // Reordered, a skipped line, and the right text under the wrong marker are each rejected (in all three steps).
    for (what, excerpt) in [
        ("reordered", "+  await retry(job.run);\n-  await job.run();"),
        ("skipped line", " async function drain() {\n+  await retry(job.run);"),
        ("wrong marker", "+  await job.run();"),
        ("wrong marker on context", "   await retry(job.run);"),
    ] {
        assert_eq!(reasons(excerpt), [not_a_run(1), not_a_run(2), not_a_run(3)], "{what}");
    }
}

#[test]
fn must_pass_5_tools_disabled() {
    let w = world();
    w.scenario(answers(&[&w.good]));
    let ran = w.generate(w.bin.env(&[]), &w.target(false), &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let prints = w.bin.prints();
    assert_eq!(prints.len(), 1);
    let argv = &prints[0].argv;
    let at = argv.iter().position(|a| a == "--tools").expect("--tools is in argv");
    assert_eq!(argv[at + 1], "", "--tools must be followed by an empty argument");
    assert_eq!(argv[0], "-p");

    // A claude whose --help does not list --tools aborts the run with exit 2, and no prompt is sent.
    let bare = make_bin(&w.repo.work, Claude::Fake);
    bare.set(&Scenario { help_without_tools: true, calls: answers(&[&w.good]), ..Scenario::default() });
    let out = w.target(false);
    let ran = w.generate(bare.env(&[]), &out, &[]);
    assert_eq!(ran.code, 2);
    assert_eq!(ran.last_error()["reason"], "no-tools-flag");
    assert!(bare.prints().is_empty(), "a prompt was sent to a claude without --tools");
    assert!(!out.exists());
}

// ---- the same rules with omp as the model CLI (`--cli=omp --model=anthropic/claude-fake-1`) ----

const OMP_MODEL: &str = "anthropic/claude-fake-1";

/// A world whose only model CLI is the fake `omp`.
fn omp_world() -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let mut broken = answer.clone();
    broken["steps"][1]["excerpt"] = json!("+this line is in no hunk");
    let bin = make_bin_with(&repo.work, Claude::None, OmpBin::Fake);
    World { repo, bin, good: answer.to_string(), bad: broken.to_string() }
}

impl World {
    fn omp_scenario(&self, calls: Vec<Call>) {
        self.bin.set_omp(&OmpScenario { calls, ..OmpScenario::default() });
    }

    fn generate_omp(&self, env: Vec<(String, String)>, out: &Path, extra: &[&str]) -> Ran {
        let model = format!("--model={OMP_MODEL}");
        let mut args = vec!["--cli=omp", model.as_str()];
        args.extend_from_slice(extra);
        self.generate(env, out, &args)
    }
}

#[test]
fn must_pass_1_no_overwrite_without_force_omp() {
    let w = omp_world();
    w.omp_scenario(vec![omp_answer(&w.good)]);
    let out = w.target(true);
    let ran = w.generate_omp(w.bin.env(&[]), &out, &[]);
    assert_eq!((ran.code, ran.stdout.as_str()), (3, ""));
    assert!(w.bin.omp_records().is_empty(), "omp was started for a run that cannot write");
    expect_untouched(&out);
    assert_eq!(ran.last_error()["reason"], "exists");

    let forced = w.generate_omp(w.bin.env(&[]), &out, &["--force"]);
    assert_eq!(forced.code, 0, "{}", forced.stderr);
    let written: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    assert_eq!((written["title"].as_str(), written["meta"]["cli"].as_str(), written["meta"]["model"].as_str()), (Some("Retry failed jobs"), Some("omp"), Some(OMP_MODEL)));
}

#[test]
fn must_pass_3_env_stripped_omp() {
    let w = omp_world();
    w.omp_scenario(vec![omp_answer(&w.good)]);
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    extra.extend([("CLAUDE_CODE_USE_BEDROCK", "1"), ("PI_PROFILE", "other"), ("OMP_PROFILE", "other")]);
    // A profile in the parent's environment is where the login is looked for; the child never sees it.
    let profile = w.bin.dir.join(".omp").join("profiles").join("other").join("agent");
    fs::create_dir_all(&profile).expect("profile");
    fs::write(profile.join("agent.db"), "a login").expect("agent.db");
    let env = w.bin.env(&extra);
    let ran = w.generate_omp(env.clone(), &w.target(false), &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);

    let records = w.bin.omp_records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["help", "version", "token", "probe", "print"]);
    for record in &records {
        for (name, value) in SECRETS {
            assert!(!record.env.contains_key(name), "{name} reached the {} call", record.kind);
            assert!(!record.env.values().any(|v| v == value), "the value of {name} reached the {} call", record.kind);
        }
        for name in ["CLAUDE_CODE_USE_BEDROCK", "PI_PROFILE", "OMP_PROFILE"] {
            assert!(!record.env.contains_key(name), "{name}");
        }
        assert!(record.env.get("PI_CODING_AGENT_DIR").is_some_and(|d| d.starts_with(record.cwd.parent().expect("scratch").to_str().expect("utf-8"))));
        assert!(record.agent.iter().any(|l| l.starts_with(&format!("agent.db -> {}", profile.display()))), "the profile's login: {:?}", record.agent);
    }
    assert!(SECRETS.iter().all(|(name, _)| env.iter().any(|(k, _)| k == name)), "stripped for the child, not removed from the parent's environment");
}

#[test]
fn must_pass_5_tools_disabled_omp() {
    let w = omp_world();
    w.omp_scenario(vec![omp_answer(&w.good)]);
    let ran = w.generate_omp(w.bin.env(&[]), &w.target(false), &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let records = w.bin.omp_records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["help", "version", "token", "probe", "print"], "the probe is first");
    let (probe, print) = (&records[3], &records[4]);
    assert_eq!(probe.stdin, "Reply with exactly: ok", "the probe holds no repository data");
    assert!(print.stdin.contains("src/queue.ts"), "the diff prompt is the one after it");
    for run in [probe, print] {
        assert_eq!(run.argv[0], "-p");
        assert!(run.argv.iter().any(|a| a == "--no-tools"));
        let at = run.argv.iter().position(|a| a == "--mode").expect("--mode is in argv");
        assert_eq!(run.argv[at + 1], "json");
        assert!(!run.argv.iter().any(|a| a == "--tools" || a == "--api-key"));
    }

    // An omp whose --help lacks any one of the three flags aborts the run with exit 2, and no prompt is sent.
    for missing in ["--no-tools", "--mode", "--config"] {
        let bare = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
        bare.set_omp(&OmpScenario { missing_flags: vec![missing], calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
        let out = w.target(false);
        let ran = w.generate_omp(bare.env(&[]), &out, &[]);
        assert_eq!(ran.code, 2, "{missing}");
        assert_eq!(ran.last_error()["reason"], "no-tools-flag", "{missing}");
        assert_eq!(bare.omp_kinds(), ["help"], "{missing}");
        assert!(!out.exists());
    }

    // A probe that finds a tool declared: exit 2, reason tools-not-off, the tools named, and the fake records zero diff prompts.
    let tools = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
    let probe = Stream::new("ok").declaring(&["report_issue", "goal"]).call();
    tools.set_omp(&OmpScenario { probes: vec![probe], calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let out = w.target(false);
    let ran = w.generate_omp(tools.env(&[]), &out, &[]);
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    let error = ran.last_error();
    assert_eq!(error["reason"], "tools-not-off");
    let message = error["message"].as_str().expect("message");
    assert!(message.contains("omp still offers tools: report_issue, goal"), "{message}");
    assert_eq!(tools.omp_prints().len(), 0, "no diff prompt was sent");
    assert!(tools.omp_records().iter().all(|r| r.stdin != print.stdin && !r.stdin.contains("src/queue.ts")));
    assert!(!out.exists());

    // A real run that reports a tool, or calls one, over an existing file: discarded, the file as it was.
    for stream in [Stream::new(&w.good).declaring(&["report_issue"]), Stream::new(&w.good).calling_a_tool()] {
        let bin = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
        bin.set_omp(&OmpScenario { calls: vec![stream.call()], ..OmpScenario::default() });
        let out = w.target(true);
        let ran = w.generate_omp(bin.env(&[]), &out, &["--force"]);
        assert_eq!((ran.code, ran.last_error()["reason"].as_str()), (2, Some("tools-not-off")), "{}", ran.stderr);
        expect_untouched(&out);
    }
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn must_pass_2_failures_never_overwrite() {
        let w = world();
        let hang_then_good = Call::Hang { grandchild: None, on_sigterm: Some(envelope_of(&w.good)) };
        // (name, how the fake behaves, the claude binary on PATH, reason in the error line)
        let cases: Vec<(&str, Vec<Call>, Claude, &str)> = vec![
            ("a spawn failure", vec![], Claude::Broken, "spawn"),
            ("a timeout", vec![hang()], Claude::Fake, "timeout"),
            ("a non-zero exit", vec![exit_with(1, "boom\n", "")], Claude::Fake, "exit"),
            ("an error envelope", vec![error_envelope("Credit balance is too low")], Claude::Fake, "envelope"),
            ("empty output", vec![empty()], Claude::Fake, "empty"),
            ("exit 0 with a good answer after the timeout", vec![hang_then_good], Claude::Fake, "timeout"),
            ("no CLI on PATH", vec![], Claude::None, "not-found"),
        ];
        for (name, calls, claude, reason) in cases {
            let bin = make_bin(&w.repo.work, claude);
            if claude == Claude::Fake {
                bin.set(&Scenario { calls, ..Scenario::default() });
            }
            let out = w.target(true);
            let ran = w.generate(bin.env(&[]), &out, &["--force", "--timeout=1.5"]);
            assert_eq!(ran.code, 2, "{name}: {}", ran.stderr);
            assert_eq!(ran.stdout, "", "{name}");
            let error = ran.last_error();
            assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(2), Some(reason)), "{name}");
            expect_untouched(&out);
        }

        // Exit 0 of the model CLI with invalid output, twice: the file is kept even with --force, and the run exits 4.
        let bin = make_bin(&w.repo.work, Claude::Fake);
        bin.set(&Scenario { calls: answers(&[&w.bad, &w.bad]), ..Scenario::default() });
        let out = w.target(true);
        let ran = w.generate(bin.env(&[]), &out, &["--force"]);
        assert_eq!(ran.code, 4, "{}", ran.stderr);
        let result = &Ran::json_lines(&ran.stdout)[0];
        assert_eq!((result["status"].as_str(), result["attempts"].as_u64()), (Some("kept-existing"), Some(2)));
        let error = ran.last_error();
        assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(4), Some("invalid-output")));
        let message = error["message"].as_str().expect("message");
        assert!(message.contains("was kept") && message.contains(&out.display().to_string()), "{message}");
        assert_eq!(bin.prints().len(), 2);
        expect_untouched(&out);
    }

    #[test]
    fn must_pass_2_failures_never_overwrite_omp() {
        let w = omp_world();
        let tool_probe = Stream::new("ok").declaring(&["report_issue"]).call();
        let hang_then_good = Call::Hang { grandchild: None, on_sigterm: Some(Stream::new(&w.good).events()) };
        let calls = |c: Call| OmpScenario { calls: vec![c], ..OmpScenario::default() };
        // (name, how the fake behaves, the omp binary on PATH, the seconds per attempt, reason in the error line)
        let cases: Vec<(&str, OmpScenario, OmpBin, &str, &str)> = vec![
            ("a spawn failure", OmpScenario::default(), OmpBin::Broken, "1.5", "spawn"),
            ("no omp on PATH", OmpScenario::default(), OmpBin::None, "1.5", "not-found"),
            ("a timeout", calls(hang()), OmpBin::Fake, "1.5", "timeout"),
            ("a non-zero exit", calls(exit_with(1, "boom\n", "")), OmpBin::Fake, "1.5", "exit"),
            ("an error event", calls(Stream::new("x").with_error_event("Credit balance is too low").call()), OmpBin::Fake, "1.5", "envelope"),
            ("an answer that stopped on an error", calls(Stream::new("x").stopping("error", "529 overloaded").call()), OmpBin::Fake, "1.5", "envelope"),
            ("empty output", calls(empty()), OmpBin::Fake, "1.5", "empty"),
            ("more than 4 MB of output", calls(Call::Flood { bytes: 4 * 1024 * 1024 + 64 * 1024 }), OmpBin::Fake, "30", "too-large"),
            ("exit 0 with a good answer after the timeout", calls(hang_then_good), OmpBin::Fake, "1.5", "timeout"),
            ("a good answer from a request that declared a tool", calls(Stream::new(&w.good).declaring(&["bash"]).call()), OmpBin::Fake, "1.5", "tools-not-off"),
            ("a good answer with a tool call in the events", calls(Stream::new(&w.good).calling_a_tool().call()), OmpBin::Fake, "1.5", "tools-not-off"),
            ("a good answer whose request controls are missing", calls(Stream::new(&w.good).without_controls().call()), OmpBin::Fake, "1.5", "tools-not-off"),
            ("a probe that declares a tool", OmpScenario { probes: vec![tool_probe], calls: omp_answers(&[&w.good]), ..OmpScenario::default() }, OmpBin::Fake, "1.5", "tools-not-off"),
            ("no subscription login", OmpScenario { accounts: "none", calls: omp_answers(&[&w.good]), ..OmpScenario::default() }, OmpBin::Fake, "1.5", "not-subscription"),
            ("a help without --no-tools", OmpScenario { missing_flags: vec!["--no-tools"], calls: omp_answers(&[&w.good]), ..OmpScenario::default() }, OmpBin::Fake, "1.5", "no-tools-flag"),
        ];
        for (name, scenario, omp, timeout, reason) in cases {
            let bin = make_bin_with(&w.repo.work, Claude::None, omp);
            if omp == OmpBin::Fake {
                bin.set_omp(&scenario);
            }
            let out = w.target(true);
            let timeout = format!("--timeout={timeout}");
            let ran = w.generate_omp(bin.env(&[]), &out, &["--force", &timeout]);
            assert_eq!(ran.code, 2, "{name}: {}", ran.stderr);
            assert_eq!(ran.stdout, "", "{name}");
            let error = ran.last_error();
            assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(2), Some(reason)), "{name}");
            expect_untouched(&out);
        }

        // A hang with a grandchild that holds stdout: the timeout kills the whole group.
        let pid_file = w.repo.work.path.join("grandchild.pid");
        let bin = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
        bin.set_omp(&calls(Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }));
        let out = w.target(true);
        let ran = w.generate_omp(bin.env(&[]), &out, &["--force", "--timeout=2"]);
        assert_eq!((ran.code, ran.last_error()["reason"].as_str()), (2, Some("timeout")), "{}", ran.stderr);
        let pid = read_pid(&pid_file).expect("the grandchild wrote its pid");
        assert!(wait_for(std::time::Duration::from_secs(3), || !is_alive(pid)), "grandchild {pid} is still alive");
        expect_untouched(&out);

        // A cancel while omp runs (a grandchild that ignores SIGTERM): exit 2, reason cancelled, everything gone, the file as it was.
        let pid_file = w.repo.work.path.join("grandchild-cancel.pid");
        let bin = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
        bin.set_omp(&calls(Call::Hang { grandchild: Some((pid_file.clone(), true)), on_sigterm: None }));
        let out = w.target(true);
        let cancel = Cancel::new();
        let worker = {
            let cancel = cancel.clone();
            let args: Vec<String> = ["generate".to_string(), format!("--change={}", w.repo.change_file().display()), format!("--out={}", out.display()), "--json".to_string(), "--cli=omp".to_string(), format!("--model={OMP_MODEL}"), "--force".to_string()].into();
            let (env, cwd) = (bin.env(&[]), w.repo.work.path.clone());
            std::thread::spawn(move || {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                run_cli(&args, env, &cwd, cancel)
            })
        };
        assert!(wait_for(std::time::Duration::from_secs(20), || read_pid(&pid_file).is_some()), "no grandchild pid");
        let pid = read_pid(&pid_file).expect("pid");
        cancel.cancel();
        let ran = worker.join().expect("worker");
        assert_eq!((ran.code, ran.last_error()["reason"].as_str()), (2, Some("cancelled")), "{}", ran.stderr);
        assert!(wait_for(std::time::Duration::from_secs(3), || !is_alive(pid)));
        assert!(bin.omp_prints().iter().all(|r| !is_alive(r.pid)));
        expect_untouched(&out);

        // Exit 0 of omp with a clean stream and invalid output, twice: the file is kept even with --force, and the run exits 4.
        let bin = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
        bin.set_omp(&OmpScenario { calls: omp_answers(&[&w.bad, &w.bad]), ..OmpScenario::default() });
        let out = w.target(true);
        let ran = w.generate_omp(bin.env(&[]), &out, &["--force"]);
        assert_eq!(ran.code, 4, "{}", ran.stderr);
        let result = &Ran::json_lines(&ran.stdout)[0];
        assert_eq!((result["status"].as_str(), result["attempts"].as_u64()), (Some("kept-existing"), Some(2)));
        assert_eq!(ran.last_error()["reason"], "invalid-output");
        assert_eq!(bin.omp_prints().len(), 2);
        expect_untouched(&out);
    }
}
