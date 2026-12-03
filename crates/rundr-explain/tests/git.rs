//! Port of `tests/unit/core/git.test.ts`.
#[path = "all/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::time::{Duration, Instant};

use rundr_explain::git::{Flow, GitErrorCode, Overflow, RunOptions, clean_env, run_git, run_tool};

fn os(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
}

#[test]
fn clean_env_removes_the_variables_that_redirect_git_and_sets_the_no_prompt_no_lock_ones() {
    let env = clean_env(os(&[("PATH", "/bin"), ("GIT_DIR", "/x/.git"), ("GIT_WORK_TREE", "/x"), ("GIT_INDEX_FILE", "/x/i"), ("KEEP", "1")]));
    let expected: BTreeMap<OsString, OsString> = os(&[
        ("PATH", "/bin"),
        ("KEEP", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_OPTIONAL_LOCKS", "0"),
        ("GH_PROMPT_DISABLED", "1"),
    ])
    .into_iter()
    .collect();
    assert_eq!(env, expected);
}

#[test]
fn clean_env_removes_the_object_store_and_namespace_overrides_too() {
    let env = clean_env(os(&[
        ("GIT_COMMON_DIR", "x"),
        ("GIT_OBJECT_DIRECTORY", "x"),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", "x"),
        ("GIT_NAMESPACE", "x"),
        ("GIT_PREFIX", "x"),
    ]));
    assert_eq!(env.len(), 3, "only the three settings remain: {env:?}");
}

#[test]
fn run_git_resolves_with_stdout() {
    let cwd = common::temp_dir();
    let out = run_git(&["--version"], RunOptions::new(&cwd.path)).expect("git --version");
    assert!(out.text().starts_with("git version "));
    assert!(!out.truncated);
}

#[test]
fn run_git_fails_with_the_exit_code_and_stderr() {
    let cwd = common::temp_dir();
    let err = run_git(&["rev-parse", "--verify", "HEAD"], RunOptions::new(&cwd.path)).expect_err("not a repository");
    assert!(matches!(err.code, GitErrorCode::Exit(c) if c != 0), "{:?}", err.code);
    assert!(!err.stderr.is_empty());
    assert!(err.message.starts_with("git rev-parse: "), "{}", err.message);
}

#[test]
fn run_tool_fails_with_not_found_when_the_binary_is_missing() {
    let cwd = common::temp_dir();
    let err = run_tool("rundr-no-such-tool", &["x"], RunOptions::new(&cwd.path)).expect_err("missing");
    assert_eq!(err.code, GitErrorCode::NotFound);
}

#[test]
fn the_child_gets_the_cleaned_environment() {
    let cwd = common::temp_dir();
    // SAFETY: the only other readers in this binary are this crate's own spawns, which read the environment through std.
    unsafe { std::env::set_var("GIT_DIR", "/nowhere/.git") };
    let script = r#"printf "%s|%s|%s|%s" "$GIT_DIR" "$GIT_TERMINAL_PROMPT" "$GIT_OPTIONAL_LOCKS" "$GH_PROMPT_DISABLED""#;
    let out = run_tool("sh", &["-c", script], RunOptions::new(&cwd.path));
    unsafe { std::env::remove_var("GIT_DIR") };
    assert_eq!(out.expect("sh").text(), "|0|0|1");
}

#[test]
fn arguments_pass_as_they_are_with_no_shell_in_between() {
    let cwd = common::temp_dir();
    let out = run_tool("printf", &["%s\n", "$(id)", "; ls", "`id`"], RunOptions::new(&cwd.path)).expect("printf");
    assert_eq!(out.text(), "$(id)\n; ls\n`id`\n");
}

#[test]
fn input_is_written_to_stdin() {
    let cwd = common::temp_dir();
    let out = run_tool::<&str>("cat", &[], RunOptions::new(&cwd.path).input("from stdin")).expect("cat");
    assert_eq!(out.text(), "from stdin");
}

#[test]
fn a_child_that_never_reads_its_stdin_does_not_break_the_caller() {
    let cwd = common::temp_dir();
    let big = vec![b'x'; 4 * 1024 * 1024];
    let out = run_tool("sh", &["-c", "echo done"], RunOptions::new(&cwd.path).input(big)).expect("sh");
    assert_eq!(out.text(), "done\n");
}

#[test]
fn stdout_over_the_cap_fails() {
    let cwd = common::temp_dir();
    let err = run_tool("sh", &["-c", "head -c 300000 /dev/zero"], RunOptions::new(&cwd.path).max_bytes(1000)).expect_err("cap");
    assert_eq!(err.code, GitErrorCode::MaxBytes);
}

#[test]
fn stdout_is_cut_at_the_cap_when_asked_to_truncate() {
    let cwd = common::temp_dir();
    let opts = RunOptions::new(&cwd.path).max_bytes(1000).overflow(Overflow::Truncate);
    let out = run_tool("sh", &["-c", "head -c 300000 /dev/zero"], opts).expect("truncate");
    assert!(out.truncated);
    assert_eq!(out.stdout.len(), 1000);
}

#[test]
fn on_data_can_stop_the_child() {
    let cwd = common::temp_dir();
    let started = Instant::now();
    let opts = RunOptions::new(&cwd.path).on_data(|_| Flow::Stop);
    let out = run_tool("sh", &["-c", "echo one; sleep 5; echo two"], opts).expect("stop");
    assert!(out.truncated);
    assert_eq!(out.text(), "one\n");
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_timeout_kills_the_child_and_fails() {
    let cwd = common::temp_dir();
    let started = Instant::now();
    let err = run_tool("sleep", &["5"], RunOptions::new(&cwd.path).timeout(Duration::from_millis(100))).expect_err("timeout");
    assert_eq!(err.code, GitErrorCode::Timeout);
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_child_ended_by_a_signal_is_reported_as_such() {
    let cwd = common::temp_dir();
    let err = run_tool("sh", &["-c", "kill -9 $$"], RunOptions::new(&cwd.path)).expect_err("signal");
    assert_eq!(err.code, GitErrorCode::Signal);
}
