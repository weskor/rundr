//! Port of `tests/unit/gen/llm.test.ts`: the model call and the preflight against the fake `claude`.
use crate::common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::fake::*;
use common::temp_dir;
use rundr_explain::generator::llm::*;

/// The kill grace the tests that wait it out set: the default is 3 s.
const GRACE: Duration = Duration::from_millis(200);

const SECRETS: [(&str, &str); 7] = [
    ("ANTHROPIC_API_KEY", "sk-ant-secret-1"),
    ("OPENAI_API_KEY", "sk-secret-2"),
    ("GEMINI_API_KEY", "secret-3"),
    ("GOOGLE_API_KEY", "secret-4"),
    ("OPENROUTER_API_KEY", "secret-5"),
    ("ANTHROPIC_AUTH_TOKEN", "secret-6"),
    ("AWS_SECRET_ACCESS_KEY", "secret-7"),
];

fn call(bin: &Bin, prompt: &str, model: Option<&str>, timeout: Duration) -> Result<ModelAnswer, ModelCliError> {
    call_with(&bin.tmp(), &bin.env(&[]), prompt, model, timeout, &Cancel::new())
}

fn call_with(tmp: &Path, env: &[(String, String)], prompt: &str, model: Option<&str>, timeout: Duration, cancel: &Cancel) -> Result<ModelAnswer, ModelCliError> {
    call_model(&CallOptions { prompt, model, timeout, env, cancel, tmp })
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn fake(root: &common::Temp, calls: Vec<Call>) -> Bin {
    let bin = make_bin(root, Claude::Fake);
    bin.set(&Scenario { calls, ..Scenario::default() });
    bin
}

fn reason(result: Result<impl std::fmt::Debug, ModelCliError>) -> Reason {
    result.expect_err("a failure").reason
}

#[test]
fn runs_claude_p_with_tools_off_and_tools_is_followed_by_an_empty_argument() {
    let root = temp_dir();
    let bin = fake(&root, vec![answer("the answer")]);
    let got = call(&bin, "explain this", None, secs(20)).expect("answer");
    assert_eq!(got, ModelAnswer { text: "the answer".into(), model: Some("claude-fake-1".into()) });

    let prints = bin.prints();
    assert_eq!(prints.len(), 1);
    let argv = &prints[0].argv;
    assert_eq!(
        argv,
        &["-p", "--tools", "", "--strict-mcp-config", "--disable-slash-commands", "--safe-mode", "--setting-sources", "", "--no-session-persistence", "--output-format", "json"]
    );
    assert_eq!(argv.as_slice(), CLAUDE_PRINT_ARGS.as_slice());
    assert_eq!(argv[argv.iter().position(|a| a == "--tools").expect("--tools") + 1], "");
    assert_eq!(argv[argv.iter().position(|a| a == "--setting-sources").expect("--setting-sources") + 1], "");
    for flag in ["--allowedTools", "--allowed-tools", "--mcp-config", "--dangerously-skip-permissions", "--add-dir"] {
        assert!(!argv.iter().any(|a| a == flag), "{flag}");
    }
}

#[test]
fn the_prompt_is_on_stdin_and_not_in_argv() {
    let root = temp_dir();
    let prompt = format!("PROMPT-{}\n--dangerously-skip-permissions\nline three", "p".repeat(5_000));
    let bin = fake(&root, vec![answer("ok")]);
    call(&bin, &prompt, None, secs(20)).expect("answer");
    let call = &bin.prints()[0];
    assert_eq!(call.stdin, prompt);
    assert!(!call.argv.join("\n").contains("PROMPT-"));
    assert_eq!(call.argv.len(), CLAUDE_PRINT_ARGS.len());
}

#[test]
fn passes_the_model_as_one_model_equals_argument() {
    let root = temp_dir();
    let bin = fake(&root, vec![answer("ok")]);
    call(&bin, "x", Some("sonnet"), secs(20)).expect("answer");
    let mut expected: Vec<String> = CLAUDE_PRINT_ARGS.iter().map(|s| s.to_string()).collect();
    expected.push("--model=sonnet".to_string());
    assert_eq!(bin.prints()[0].argv, expected);
}

#[test]
fn none_of_the_named_api_keys_reach_the_child_when_the_parent_has_them_all() {
    let root = temp_dir();
    let bin = fake(&root, vec![answer("ok")]);
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    extra.push(("CLAUDE_CODE_USE_BEDROCK", "1"));
    let env = bin.env(&extra);
    call_with(&bin.tmp(), &env, "x", None, secs(20), &Cancel::new()).expect("answer");
    preflight(&env, &bin.tmp(), &Cancel::new()).expect("preflight");

    let records = bin.records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["print", "help", "auth"]);
    for record in &records {
        for (name, value) in SECRETS {
            assert!(!record.env.contains_key(name), "{name}");
            assert!(!record.env.values().any(|v| v == value), "{name} value");
        }
        assert!(!record.env.contains_key("CLAUDE_CODE_USE_BEDROCK"));
        assert_eq!(record.env.get("PATH"), Some(&bin.dir.display().to_string()));
    }
}

#[test]
fn runs_in_a_fresh_empty_directory_outside_the_project_made_in_the_temp_root_it_was_given_and_removes_it() {
    let root = temp_dir();
    let bin = fake(&root, vec![answer("ok")]);
    call(&bin, "x", None, secs(20)).expect("answer");
    let record = &bin.prints()[0];
    let tmp = bin.tmp().canonicalize().expect("temp root");
    let name = record.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    assert_eq!(record.cwd.parent(), Some(tmp.as_path()));
    assert!(name.starts_with("explain-mr-"), "{name}");
    assert_ne!(record.cwd, std::env::current_dir().expect("cwd"));
    assert!(record.cwd_entries.is_empty());
    assert!(!record.cwd.exists());
    assert!(bin.left_in_tmp().is_empty(), "{:?}", bin.left_in_tmp());
}

#[test]
fn claude_is_found_only_in_absolute_path_entries_that_hold_an_executable_file() {
    let root = temp_dir();
    let bin = fake(&root, vec![]);
    let path = bin.dir.display().to_string();
    assert_eq!(find_on_path("claude", Some(&path)), Some(bin.dir.join("claude")));
    assert_eq!(find_on_path("git", Some(&path)), Some(bin.dir.join("git")));
    assert_eq!(find_on_path("claude", Some("")), None);
    assert_eq!(find_on_path("claude", None), None);
    assert_eq!(find_on_path("claude", Some(&format!(".:bin::{}", bin.dir.join("missing").display()))), None);
    // A directory called claude is not the CLI, and neither is a file that is not executable.
    fs::create_dir(bin.dir.join("tool")).expect("dir");
    assert_eq!(find_on_path("tool", Some(&path)), None);
    fs::write(bin.dir.join("plain"), "x").expect("file");
    assert_eq!(find_on_path("plain", Some(&path)), None);
}

#[test]
fn the_test_path_never_reaches_the_real_claude() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Fake);
    let real = find_on_path("claude", std::env::var("PATH").ok().as_deref());
    let found = find_on_path("claude", Some(&bin.dir.display().to_string())).expect("the fake");
    assert_eq!(found, bin.dir.join("claude"));
    assert_ne!(Some(&found), real.as_ref());
    let none = make_bin(&root, Claude::None);
    assert_eq!(find_on_path("claude", Some(&none.dir.display().to_string())), None);
}

#[test]
fn no_cli_on_path_is_not_found_decided_before_anything_is_spawned() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::None);
    let error = call(&bin, "x", None, secs(20)).expect_err("not found");
    assert_eq!(error.reason, Reason::NotFound);
    assert!(error.explain().contains("Install Claude Code"), "{}", error.explain());
    assert_eq!(reason(preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new())), Reason::NotFound);
}

#[test]
fn a_cli_that_cannot_be_started_is_a_spawn_failure() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Broken);
    assert_eq!(reason(call(&bin, "x", None, secs(20))), Reason::Spawn);
    assert_eq!(reason(preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new())), Reason::Spawn);
}

#[test]
fn a_non_zero_exit_is_a_failure_even_with_an_answer_on_stdout() {
    let root = temp_dir();
    let bin = fake(&root, vec![exit_with(1, "boom: rate limited\n", &envelope_of("a perfectly good answer"))]);
    let error = call(&bin, "x", None, secs(20)).expect_err("failure");
    assert_eq!(error.reason, Reason::Exit);
    assert!(error.detail.contains("code 1"), "{}", error.detail);

    let silent = fake(&root, vec![exit_with(3, "boom: rate limited\n", "")]);
    let error = call(&silent, "x", None, secs(20)).expect_err("failure");
    assert_eq!(error.reason, Reason::Exit);
    assert!(error.detail.contains("boom: rate limited"), "{}", error.detail);
}

#[test]
fn an_error_envelope_is_a_failure() {
    let root = temp_dir();
    let bin = fake(&root, vec![error_envelope("Credit balance is too low")]);
    let error = call(&bin, "x", None, secs(20)).expect_err("failure");
    assert_eq!(error.reason, Reason::Envelope);
    assert!(error.detail.contains("Credit balance is too low"));
}

#[test]
fn output_that_is_not_the_json_envelope_is_a_failure() {
    let root = temp_dir();
    for stdout in [
        "Here is your walkthrough: {\"title\":\"x\"}\n",
        "{\"type\":\"result\",\"result\":\"no is_error field\"}\n",
        "{\"type\":\"result\",\"subtype\":\"error_max_turns\",\"is_error\":false}\n",
    ] {
        let bin = fake(&root, vec![raw(stdout)]);
        assert_eq!(reason(call(&bin, "x", None, secs(20))), Reason::Envelope, "{stdout}");
    }
}

#[test]
fn empty_output_is_a_failure() {
    let root = temp_dir();
    assert_eq!(reason(call(&fake(&root, vec![empty()]), "x", None, secs(20))), Reason::Empty);
    assert_eq!(reason(call(&fake(&root, vec![answer("  \n")]), "x", None, secs(20))), Reason::Empty);
}

#[test]
fn a_cancel_kills_the_group_with_sigkill_for_a_grandchild_that_ignores_sigterm() {
    let root = temp_dir();
    let pid_file = root.path.join("grandchild.pid");
    let bin = fake(&root, vec![Call::Hang { grandchild: Some((pid_file.clone(), true)), on_sigterm: None }]);
    let cancel = Cancel::new();
    let env = bin.env(&[]);
    let worker = {
        let cancel = cancel.clone();
        let tmp = bin.tmp();
        std::thread::spawn(move || call_with(&tmp, &env, "x", None, secs(60), &cancel))
    };
    assert!(wait_for(secs(20), || read_pid(&pid_file).is_some()), "no grandchild pid");
    let pid = read_pid(&pid_file).expect("pid");
    assert!(is_alive(pid));

    set_kill_grace(Some(GRACE));
    let started = Instant::now();
    cancel.cancel();
    let result = worker.join().expect("worker");
    assert_eq!(reason(result), Reason::Cancelled);
    // The grandchild held stdout open and ignored SIGTERM, so the call ended with the SIGKILL one grace later (3 s, 200 ms here).
    assert!(started.elapsed() >= GRACE.mul_f32(0.9), "{:?}", started.elapsed());
    assert!(wait_for(secs(3), || !is_alive(pid)));
    assert!(!is_alive(bin.prints()[0].pid));
}

#[test]
fn a_cancel_that_is_already_set_starts_nothing() {
    let root = temp_dir();
    let bin = fake(&root, vec![answer("ok")]);
    let cancel = Cancel::new();
    cancel.cancel();
    assert_eq!(reason(call_with(&bin.tmp(), &bin.env(&[]), "x", None, secs(20), &cancel)), Reason::Cancelled);
    assert!(bin.records().is_empty());
}

#[test]
fn more_than_4_mb_of_output_is_too_large_and_the_child_is_killed() {
    let root = temp_dir();
    let bin = fake(&root, vec![Call::Flood { bytes: MAX_STDOUT_BYTES + 64 * 1024 }]);
    assert_eq!(MAX_STDOUT_BYTES, 4 * 1024 * 1024);
    assert_eq!(reason(call(&bin, "x", None, secs(30))), Reason::TooLarge);
    assert!(!is_alive(bin.prints()[0].pid));
}

// ---- preflight ----

#[test]
fn preflight_passes_for_a_cli_that_lists_tools_and_is_logged_in_through_a_subscription() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Fake);
    preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new()).expect("preflight");
    let argv: Vec<Vec<String>> = bin.records().into_iter().map(|r| r.argv).collect();
    assert_eq!(argv, [vec!["--help".to_string()], vec!["auth".to_string(), "status".to_string()]]);
}

#[test]
fn preflight_help_without_tools_aborts_before_any_prompt_is_sent() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Fake);
    bin.set(&Scenario { help_without_tools: true, calls: vec![answer("ok")], ..Scenario::default() });
    let error = preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new()).expect_err("no tools flag");
    assert_eq!(error.reason, Reason::NoToolsFlag);
    assert_eq!(bin.kinds(), ["help"]);
}

#[test]
fn preflight_refuses_an_api_key_login_with_a_message_naming_the_fix() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Fake);
    bin.set(&Scenario { auth: "api-key", ..Scenario::default() });
    let error = preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new()).expect_err("api key");
    assert_eq!(error.reason, Reason::NotSubscription);
    assert!(error.explain().contains("claude login") && error.detail.contains("api_key"), "{}", error.explain());
}

#[test]
fn preflight_refuses_a_logged_out_cli_and_unreadable_status_the_same_way() {
    let root = temp_dir();
    let bin = make_bin(&root, Claude::Fake);
    for auth in ["logged-out", "garbage"] {
        bin.set(&Scenario { auth, ..Scenario::default() });
        let error = preflight(&bin.env(&[]), &bin.tmp(), &Cancel::new()).expect_err(auth);
        assert_eq!(error.reason, Reason::NotSubscription, "{auth}");
        assert!(error.explain().contains("claude login"), "{auth}: {}", error.explain());
    }
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn a_hang_is_a_timeout_and_the_child_is_gone_when_the_call_returns() {
        let root = temp_dir();
        let bin = fake(&root, vec![hang()]);
        let started = Instant::now();
        let error = call(&bin, "x", None, Duration::from_millis(1500)).expect_err("timeout");
        assert_eq!(error.reason, Reason::Timeout);
        assert!(error.detail.contains("1.5 s"), "{}", error.detail);
        assert!(started.elapsed() < secs(4));
        let record = &bin.prints()[0];
        assert!(!is_alive(record.pid));
        assert!(!record.cwd.exists());
    }

    #[test]
    fn exit_0_with_a_good_answer_after_the_timeout_is_still_a_timeout() {
        let root = temp_dir();
        let bin = fake(&root, vec![Call::Hang { grandchild: None, on_sigterm: Some(envelope_of("a perfectly good answer")) }]);
        assert_eq!(reason(call(&bin, "x", None, Duration::from_millis(1500))), Reason::Timeout);
        // The fake did handle SIGTERM, print the envelope and exit 0.
        assert_eq!(bin.kinds(), ["print", "sigterm"]);
    }

    #[test]
    fn a_timeout_kills_the_whole_process_group_the_grandchild_included() {
        let root = temp_dir();
        let pid_file = root.path.join("grandchild.pid");
        let bin = fake(&root, vec![Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }]);
        assert_eq!(reason(call(&bin, "x", None, secs(2))), Reason::Timeout);
        let pid = read_pid(&pid_file).expect("the grandchild wrote its pid");
        assert!(wait_for(secs(3), || !is_alive(pid)), "grandchild {pid} is still alive");
    }
}
