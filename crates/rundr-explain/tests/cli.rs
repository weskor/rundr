//! Port of `tests/unit/gen/cli.test.ts` (without the Electron `open` command) plus `import`: the commands run
//! in-process against the fake `claude` and a real repository.
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::fake::*;
use common::fixtures::*;
use rundr_explain::cli::USAGE;
use rundr_explain::generator::llm::Cancel;
use serde_json::{Value, json};

const EXISTING: &str = "{\"version\":1,\"kind\":\"summary\",\"title\":\"The walkthrough Wes already has\"}\n\n";

struct World {
    repo: GenRepo,
    bin: Bin,
    good: String,
}

fn world(calls: impl FnOnce(&str, &str) -> Vec<Call>) -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let mut broken = answer.clone();
    broken["steps"][1]["excerpt"] = json!("+this line is in no hunk");
    let (good, bad) = (answer.to_string(), broken.to_string());
    let bin = make_bin(&repo.work, Claude::Fake);
    bin.set(&Scenario { calls: calls(&good, &bad), ..Scenario::default() });
    World { repo, bin, good }
}

impl World {
    fn env(&self) -> Vec<(String, String)> {
        self.bin.env(&[("RUNDR_HOME", self.repo.work.path.join("home").to_str().expect("utf-8"))])
    }

    fn cli(&self, args: &[&str]) -> Ran {
        run_cli(args, self.env(), &self.repo.work.path, Cancel::new())
    }

    fn target(&self, existing: bool) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = self.repo.work.path.join(format!("cli-out-{}", COUNT.fetch_add(1, Ordering::Relaxed))).join("walkthrough.json");
        if existing {
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(&path, EXISTING).expect("existing");
        }
        path
    }

    /// `generate --change=<session.json> --out=<out> --json` plus `extra`, the way the app calls it.
    fn generate(&self, out: &Path, extra: &[&str]) -> Ran {
        let change = format!("--change={}", self.repo.change_file().display());
        let out = format!("--out={}", out.display());
        let mut args = vec!["generate", change.as_str(), out.as_str(), "--json"];
        args.extend_from_slice(extra);
        self.cli(&args)
    }
}

fn expect_untouched(path: &Path) {
    assert_eq!(fs::read(path).expect("file"), EXISTING.as_bytes());
    assert_eq!(fs::read_dir(path.parent().expect("parent")).expect("dir").count(), 1);
}

fn walkthrough(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).expect("file")).expect("json")
}

#[test]
fn writes_the_walkthrough_prints_one_json_result_on_stdout_and_json_progress_lines_on_stderr() {
    let w = world(|good, _| answers(&[good]));
    let out = w.target(false);
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(ran.stdout.ends_with('\n'));
    assert_eq!(
        Ran::json_lines(&ran.stdout),
        [json!({ "status": "walkthrough", "path": out.display().to_string(), "attempts": 1, "reasons": [], "cli": "claude", "model": "claude-fake-1" })]
    );
    assert_eq!(ran.phases(), ["resolve", "diff", "call", "validate", "write"]);
    assert_eq!(walkthrough(&out)["kind"], "walkthrough");
    assert_eq!(w.bin.prints().len(), 1);
}

#[test]
fn resolves_repo_with_ref_as_one_commit_or_as_a_range_through_git() {
    let w = world(|good, _| answers(&[good]));
    let single = w.target(false);
    let one = w.cli(&["generate", &format!("--repo={}", w.repo.repo.path.display()), &format!("--ref={}", w.repo.head), &format!("--out={}", single.display()), "--json"]);
    assert_eq!(one.code, 0, "{}", one.stderr);
    let meta = &walkthrough(&single)["meta"];
    assert_eq!((meta["base"].as_str(), meta["head"].as_str()), (Some(w.repo.base.as_str()), Some(w.repo.head.as_str())));

    let ranged = w.target(false);
    let range = format!("--ref={}..{}", w.repo.base, w.repo.head);
    let two = w.cli(&["generate", &format!("--repo={}", w.repo.repo.path.display()), &range, &format!("--out={}", ranged.display()), "--title=A title from the flag", "--json"]);
    assert_eq!(two.code, 0, "{}", two.stderr);
    assert!(w.bin.prints()[1].stdin.contains("A title from the flag"));
}

#[test]
fn bad_twice_with_no_existing_file_is_status_summary_with_the_reasons_and_exit_4() {
    let w = world(|_, bad| answers(&[bad, bad]));
    let out = w.target(false);
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 4, "{}", ran.stderr);
    let error = ran.last_error();
    assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(4), Some("invalid-output")));
    let message = error["message"].as_str().expect("message");
    assert!(message.contains("plain summary was written") && message.contains(&out.display().to_string()), "{message}");
    let result = &Ran::json_lines(&ran.stdout)[0];
    assert_eq!((result["status"].as_str(), result["attempts"].as_u64()), (Some("summary"), Some(2)));
    assert_eq!(result["reasons"], json!(["step 2: excerpt is not a run of consecutive lines of H4; copy the lines exactly, in order, with their markers, skipping none"]));
    let summary = walkthrough(&out);
    assert_eq!((&summary["kind"], &summary["nodes"], &summary["steps"]), (&json!("summary"), &json!([]), &json!([])));
    assert_eq!(summary["meta"]["fallbackReasons"], result["reasons"]);
}

#[test]
fn a_change_with_no_hunk_to_quote_ends_in_its_summary_with_exit_0() {
    let w = world(|_, _| {
        answers(&["{\"title\":\"Nothing to walk through\",\"summary\":\"No lines to show.\",\"nodes\":[],\"edges\":[],\"steps\":[]}"])
    });
    let mut change = w.repo.change.clone();
    change.base = w.repo.head.clone();
    let file = w.repo.work.path.join("empty-change.json");
    fs::write(&file, serde_json::to_string(&change).expect("change json")).expect("write change file");
    let out = w.target(false);
    let ran = w.cli(&["generate", &format!("--change={}", file.display()), &format!("--out={}", out.display()), "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let result = &Ran::json_lines(&ran.stdout)[0];
    assert_eq!((result["status"].as_str(), result["attempts"].as_u64()), (Some("summary"), Some(1)));
    assert_ne!(ran.last_error()["phase"], "error", "{}", ran.stderr);
    assert_eq!(walkthrough(&out)["kind"], "summary");
}

#[test]
fn without_json_it_prints_a_sentence_and_a_failure_still_ends_with_the_json_error_line() {
    let w = world(|good, _| answers(&[good]));
    let out = w.target(false);
    let args = [format!("--change={}", w.repo.change_file().display()), format!("--out={}", out.display())];
    let [change, out_arg] = &args;
    let ok = w.cli(&["generate", change, out_arg]);
    assert_eq!((ok.code, ok.stdout.as_str()), (0, format!("Walkthrough written to {} (1 model call to claude, model claude-fake-1).\n", out.display()).as_str()));
    let again = w.cli(&["generate", change, out_arg]);
    assert_eq!((again.code, again.stdout.as_str()), (3, ""));
    assert_eq!(again.last_error()["reason"], "exists");
}

#[test]
fn help_prints_the_usage() {
    let w = world(|_, _| vec![]);
    for args in [vec!["--help"], vec!["generate", "--help"], vec![]] {
        let ran = w.cli(&args);
        assert_eq!((ran.code, ran.stdout.as_str(), ran.stderr.as_str()), (0, USAGE, ""));
    }
    assert!(USAGE.contains("--cli=auto|claude|omp") && USAGE.contains("--model=<provider/name>"));
}

#[test]
fn preflight_failures_and_a_no_tools_cli_are_exit_2_before_any_prompt() {
    let w = world(|good, _| answers(&[good]));
    let out = w.target(false);
    w.bin.set(&Scenario { auth: "api-key", calls: answers(&[&w.good]), ..Scenario::default() });
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 2);
    let error = ran.last_error();
    assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(2), Some("not-subscription")));
    assert!(error["message"].as_str().is_some_and(|m| m.contains("claude login")));
    assert!(w.bin.prints().is_empty() && !out.exists());
}

#[test]
fn prompt_is_on_stdin_only_and_the_scratch_directory_is_empty_and_outside_the_repository() {
    let w = world(|good, _| answers(&[good]));
    assert_eq!(w.generate(&w.target(false), &[]).code, 0);
    let call = &w.bin.prints()[0];
    assert_eq!(call.argv[0], "-p");
    assert!(call.stdin.contains("<<DATA-"));
    assert!(!call.argv.join("\n").contains("DATA"));
    assert!(!call.cwd.starts_with(&w.repo.repo.path));
    assert!(call.cwd_entries.is_empty());
}

#[test]
fn a_cancel_stops_the_model_exits_2_and_leaves_the_existing_walkthrough() {
    let w = world(|_, _| vec![]);
    let pid_file = w.repo.work.path.join("cancel.pid");
    w.bin.set(&Scenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }], ..Scenario::default() });
    let out = w.target(true);
    let cancel = Cancel::new();
    let (env, cwd) = (w.env(), w.repo.work.path.clone());
    let change = format!("--change={}", w.repo.change_file().display());
    let out_arg = format!("--out={}", out.display());
    let worker = {
        let cancel = cancel.clone();
        std::thread::spawn(move || run_cli(&["generate", &change, &out_arg, "--json", "--force"], env, &cwd, cancel))
    };
    assert!(wait_for(std::time::Duration::from_secs(20), || read_pid(&pid_file).is_some()));
    let pid = read_pid(&pid_file).expect("pid");
    cancel.cancel();
    let ran = worker.join().expect("worker");
    assert_eq!(ran.code, 2);
    assert_eq!(ran.last_error()["reason"], "cancelled");
    assert!(wait_for(std::time::Duration::from_secs(3), || !is_alive(pid)));
    assert!(!w.bin.prints()[0].cwd.exists());
    expect_untouched(&out);
}

mod usage {
    use super::*;

    #[test]
    fn usage_errors_are_exit_1_with_the_json_error_line_and_start_nothing() {
        let w = world(|good, _| answers(&[good]));
        let out = w.target(true);
        let change = format!("--change={}", w.repo.change_file().display());
        let out_arg = format!("--out={}", out.display());
        let repo = format!("--repo={}", w.repo.repo.path.display());
        let head = format!("--ref={}", w.repo.head);
        let missing = format!("--change={}", w.repo.work.path.join("missing.json").display());
        let not_a_change = format!("--change={}", w.repo.repo.path.join("package-lock.json").display());
        let not_a_repo = format!("--repo={}", w.repo.work.path.display());
        let cases: Vec<(&str, Vec<&str>)> = vec![
            ("an unknown command", vec!["explain"]),
            ("an unknown flag", vec!["generate", &change, &out_arg, "--json", "--unknown-flag"]),
            ("omp with a Claude model name", vec!["generate", &change, &out_arg, "--cli=omp", "--model=sonnet"]),
            ("claude with an omp model", vec!["generate", &change, &out_arg, "--cli=claude", "--model=anthropic/claude-sonnet-5-5"]),
            ("a timeout that is not a number", vec!["generate", &change, &out_arg, "--timeout=soon"]),
            ("a timeout of zero", vec!["generate", &change, &out_arg, "--timeout=0"]),
            ("a timeout without a value", vec!["generate", &change, &out_arg, "--timeout"]),
            ("a model name that is an option", vec!["generate", &change, &out_arg, "--model=--dangerously-skip-permissions"]),
            ("an empty --out", vec!["generate", &change, "--out="]),
            ("a bare --", vec!["generate", &change, &out_arg, "--", "--force"]),
            ("--change together with --ref", vec!["generate", &change, &out_arg, &head]),
            ("a change file that does not exist", vec!["generate", &missing, &out_arg]),
            ("a change file that is not a change", vec!["generate", &not_a_change, &out_arg]),
            ("a PR number that is not digits", vec!["generate", &repo, "--pr=12;id", &out_arg]),
            ("no change at all", vec!["generate", &out_arg, "--json"]),
            ("a repository that is not one", vec!["generate", &not_a_repo, &head, &out_arg]),
        ];
        for (name, args) in cases {
            let ran = w.cli(&args);
            assert_eq!(ran.code, 1, "{name}: {}", ran.stderr);
            assert_eq!(ran.stdout, "", "{name}");
            assert_eq!(ran.last_error()["phase"], "error", "{name}");
            assert!(w.bin.records().is_empty(), "{name}");
            expect_untouched(&out);
        }
    }

    #[test]
    fn a_revision_that_is_not_a_plain_commit_is_exit_1_and_runs_nothing() {
        let w = world(|good, _| answers(&[good]));
        let marker = |name: &str| w.repo.work.path.join(format!("pwned-{name}"));
        let range = |end: &str| format!("{}..{end}", w.repo.base);
        let refs = vec![
            "-x".to_string(),
            format!("--upload-pack=touch {}", marker("upload-pack").display()),
            format!("{}..{}..{}", w.repo.base, w.repo.head, w.repo.base),
            "$(id)".to_string(),
            format!("$(touch {})", marker("subshell").display()),
            format!("; rm -rf {}", marker("rm").display()),
            format!("HEAD;touch${{IFS}}{}", marker("semicolon").display()),
            w.repo.blob.clone(),
            range(&w.repo.blob),
            "no-such-branch".to_string(),
            range(&format!("--output={}", marker("range").display())),
        ];
        for reference in refs {
            let out = w.target(false);
            let ran = w.cli(&["generate", &format!("--repo={}", w.repo.repo.path.display()), &format!("--ref={reference}"), &format!("--out={}", out.display()), "--json"]);
            assert_eq!(ran.code, 1, "{reference}: {}", ran.stderr);
            assert_eq!(ran.stdout, "", "{reference}");
            assert!(w.bin.records().is_empty() && !out.exists(), "{reference}");
        }
        let pwned: Vec<String> = fs::read_dir(&w.repo.work.path)
            .expect("dir")
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| n.starts_with("pwned-"))
            .collect();
        assert!(pwned.is_empty(), "{pwned:?}");
    }
}

mod import {
    use super::*;

    /// An Electron-style data folder with two sessions.
    fn electron_tree(root: &Path) -> PathBuf {
        let dir = root.join("electron");
        let a = dir.join("sessions/repo-aaaaaaaa/111111111111..222222222222");
        let b = dir.join("sessions/repo-aaaaaaaa/333333333333..444444444444");
        fs::create_dir_all(&a).expect("a");
        fs::create_dir_all(&b).expect("b");
        fs::write(a.join("walkthrough.json"), "{\"from\":\"electron\"}\n").expect("w");
        fs::write(a.join("coverage.json"), "{\"version\":1,\"hunks\":{}}\n").expect("c");
        fs::write(b.join("notes.json"), "{\"version\":1,\"notes\":[]}\n").expect("n");
        fs::write(dir.join("unrelated.txt"), "not in sessions\n").expect("u");
        dir
    }

    #[test]
    fn copies_the_sessions_tree_into_the_data_home_and_reports_counts() {
        let w = world(|_, _| vec![]);
        let src = electron_tree(&w.repo.work.path);
        let ran = w.cli(&["import", src.to_str().expect("utf-8"), "--json"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let home = w.repo.work.path.join("home/explain/sessions");
        let result = &Ran::json_lines(&ran.stdout)[0];
        assert_eq!(
            (&result["copied"], &result["existing"], &result["ignored"], &result["sessions"]),
            (&json!(3), &json!(0), &json!(0), &json!(2))
        );
        assert_eq!(result["to"], home.display().to_string());
        assert_eq!(fs::read_to_string(home.join("repo-aaaaaaaa/111111111111..222222222222/walkthrough.json")).expect("copied"), "{\"from\":\"electron\"}\n");
        assert!(home.join("repo-aaaaaaaa/333333333333..444444444444/notes.json").is_file());
        assert!(!home.parent().expect("parent").join("unrelated.txt").exists());
    }

    #[test]
    fn never_overwrites_a_file_that_is_already_there() {
        let w = world(|_, _| vec![]);
        let src = electron_tree(&w.repo.work.path);
        let mine = w.repo.work.path.join("home/explain/sessions/repo-aaaaaaaa/111111111111..222222222222");
        fs::create_dir_all(&mine).expect("mine");
        fs::write(mine.join("walkthrough.json"), "MINE, newer than the Electron one\n").expect("mine file");

        let ran = w.cli(&["import", src.to_str().expect("utf-8"), "--json"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let result = &Ran::json_lines(&ran.stdout)[0];
        assert_eq!((&result["copied"], &result["existing"]), (&json!(2), &json!(1)));
        assert_eq!(fs::read_to_string(mine.join("walkthrough.json")).expect("kept"), "MINE, newer than the Electron one\n");
        assert!(mine.join("coverage.json").is_file());

        // A second import changes nothing and says so.
        let again = w.cli(&["import", src.to_str().expect("utf-8"), "--json"]);
        let result = &Ran::json_lines(&again.stdout)[0];
        assert_eq!((&result["copied"], &result["existing"]), (&json!(0), &json!(3)));
        assert_eq!(fs::read_to_string(mine.join("walkthrough.json")).expect("kept"), "MINE, newer than the Electron one\n");
    }

    #[test]
    fn links_are_left_alone_and_counted() {
        let w = world(|_, _| vec![]);
        let src = electron_tree(&w.repo.work.path);
        let outside = w.repo.work.path.join("secret.txt");
        fs::write(&outside, "secret\n").expect("secret");
        std::os::unix::fs::symlink(&outside, src.join("sessions/repo-aaaaaaaa/link.json")).expect("link");
        let ran = w.cli(&["import", src.to_str().expect("utf-8"), "--json"]);
        let result = &Ran::json_lines(&ran.stdout)[0];
        assert_eq!((&result["copied"], &result["ignored"]), (&json!(3), &json!(1)));
        assert!(!w.repo.work.path.join("home/explain/sessions/repo-aaaaaaaa/link.json").exists());
    }

    #[test]
    fn a_folder_without_sessions_and_a_bad_command_line_are_exit_1() {
        let w = world(|_, _| vec![]);
        let empty = w.repo.work.path.join("empty");
        fs::create_dir(&empty).expect("empty");
        for args in [vec!["import", empty.to_str().expect("utf-8")], vec!["import"], vec!["import", "a", "b"], vec!["import", "--bogus"]] {
            let ran = w.cli(&args);
            assert_eq!(ran.code, 1, "{args:?}");
            assert_eq!(ran.last_error()["phase"], "error");
        }
        assert!(!w.repo.work.path.join("home").exists());
    }
}
