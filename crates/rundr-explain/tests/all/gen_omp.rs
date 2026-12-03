//! omp as the model CLI against the fake `omp`: what is run and how, the scratch agent directory, the environment, the login, the verified
//! tools-off (preflight, probe, its cache, the real run's events), the subscription check and the failure taxonomy of `gen_llm.rs`.
use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::fake::*;
use common::temp_dir;
use rundr_explain::generator::llm::{self, Cancel, MAX_STDOUT_BYTES, ModelAnswer, ModelCliError, Reason, find_on_path};
use rundr_explain::generator::omp::{self, OMP_ARGS, OVERLAY, PROBE_CACHE, PROBE_PROMPT, PreflightOptions, Ready};
use serde_json::{Value, json};

/// The kill grace the test that waits it out sets: the default is 3 s.
const GRACE: Duration = Duration::from_millis(200);

const MODEL: &str = "anthropic/claude-fake-1";
const SECRETS: [(&str, &str); 7] = [
    ("ANTHROPIC_API_KEY", "sk-ant-secret-1"),
    ("OPENAI_API_KEY", "sk-secret-2"),
    ("GEMINI_API_KEY", "secret-3"),
    ("GOOGLE_API_KEY", "secret-4"),
    ("OPENROUTER_API_KEY", "secret-5"),
    ("ANTHROPIC_AUTH_TOKEN", "secret-6"),
    ("AWS_SECRET_ACCESS_KEY", "secret-7"),
];

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A bin directory with only the fake omp, over a data root of its own.
struct Setup {
    root: common::Temp,
    bin: Bin,
    data: PathBuf,
    /// The temp root of every scratch directory this setup's runs make: nothing may be left in it.
    tmp: PathBuf,
}

fn setup(scenario: OmpScenario) -> Setup {
    let root = temp_dir();
    let bin = make_bin_with(&root, Claude::None, OmpBin::Fake);
    bin.set_omp(&scenario);
    let data = root.path.join("data");
    let tmp = root.path.join("tmp");
    fs::create_dir(&tmp).expect("tmp root");
    Setup { root, bin, data, tmp }
}

fn with_calls(calls: Vec<Call>) -> Setup {
    setup(OmpScenario { calls, ..OmpScenario::default() })
}

impl Setup {
    fn preflight_with(&self, env: &[(String, String)], model: Option<&str>, cancel: &Cancel) -> Result<Ready, ModelCliError> {
        omp::preflight(&PreflightOptions { model, auto: false, env, explain_env: &[], home: &self.data, tmp: &self.tmp, cancel })
    }

    fn preflight(&self) -> Result<Ready, ModelCliError> {
        self.preflight_with(&self.bin.env(&[]), Some(MODEL), &Cancel::new())
    }

    fn ready(&self) -> Ready {
        self.preflight().expect("preflight")
    }

    fn ready_for(&self, model: Option<&str>) -> Ready {
        self.preflight_with(&self.bin.env(&[]), model, &Cancel::new()).expect("preflight")
    }

    fn call_with(&self, ready: &Ready, env: &[(String, String)], prompt: &str, timeout: Duration, cancel: &Cancel) -> Result<ModelAnswer, ModelCliError> {
        omp::call_model(ready, &omp::CallOptions { prompt, timeout, env, cancel, tmp: &self.tmp })
    }

    fn call(&self, ready: &Ready, prompt: &str) -> Result<ModelAnswer, ModelCliError> {
        self.call_with(ready, &self.bin.env(&[]), prompt, secs(20), &Cancel::new())
    }

    /// Preflight, then one call: the error of either.
    fn run(&self, prompt: &str) -> Result<ModelAnswer, ModelCliError> {
        self.call(&self.preflight()?, prompt)
    }
}

fn reason(result: Result<impl std::fmt::Debug, ModelCliError>) -> Reason {
    result.expect_err("a failure").reason
}

fn sorted(mut lines: Vec<String>) -> Vec<String> {
    lines.sort();
    lines
}

// ---- what is run ----

#[test]
fn runs_omp_p_with_tools_off_json_events_the_model_and_the_overlay_and_the_prompt_is_on_stdin_only() {
    let s = with_calls(omp_answers(&["the answer"]));
    let prompt = format!("PROMPT-{}\n--dangerously-skip-permissions\nline three", "p".repeat(5_000));
    let got = s.run(&prompt).expect("answer");
    assert_eq!(got, ModelAnswer { text: "the answer".into(), model: Some("anthropic/claude-fake-1".into()) });

    let prints = s.bin.omp_prints();
    assert_eq!(prints.len(), 1);
    let call = &prints[0];
    let scratch = call.cwd.parent().expect("the scratch directory");
    let mut expected: Vec<String> = OMP_ARGS.iter().map(|a| a.to_string()).collect();
    expected.push(format!("--model={MODEL}"));
    expected.push(format!("--config={}", scratch.join("agent").join("overlay.yml").display()));
    assert_eq!(call.argv, expected);
    for flag in ["--no-tools", "--no-session", "--no-extensions", "--no-skills", "--no-rules", "--no-context-files", "--no-title", "--no-lsp", "--offline"] {
        assert!(call.argv.iter().any(|a| a == flag), "{flag}");
    }
    assert_eq!(call.argv[call.argv.iter().position(|a| a == "--mode").expect("--mode") + 1], "json");
    for flag in ["--tools", "--api-key", "--add-dir", "--hook", "-e", "--extension", "--auto-approve"] {
        assert!(!call.argv.iter().any(|a| a == flag), "{flag}");
    }
    assert_eq!(call.stdin, prompt);
    assert!(!call.argv.join("\n").contains("PROMPT-"), "the prompt is in no argument");
}

#[test]
fn the_probe_runs_the_same_flags_with_a_fixed_prompt_that_holds_no_repository_data_before_the_prompt() {
    let s = with_calls(omp_answers(&["the answer"]));
    s.run("THE DIFF").expect("answer");
    let records = s.bin.omp_records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["help", "version", "token", "probe", "print"]);
    let (probe, call) = (&records[3], &records[4]);
    assert_eq!(probe.stdin, PROBE_PROMPT);
    assert_eq!(probe.argv.len(), call.argv.len());
    assert_eq!(probe.argv[..OMP_ARGS.len()], call.argv[..OMP_ARGS.len()], "the same flags");
    assert_eq!(probe.overlay, call.overlay);
    assert_eq!(probe.agent.iter().map(|l| l.split(" -> ").next().unwrap_or("")).collect::<Vec<_>>(), call.agent.iter().map(|l| l.split(" -> ").next().unwrap_or("")).collect::<Vec<_>>());
    assert_eq!(call.stdin, "THE DIFF");
    assert_eq!(records[2].argv, ["token", "anthropic", "--list"]);
    assert_eq!(records[0].argv, ["--help"]);
    assert_eq!(records[1].argv, ["--version"]);
}

#[test]
fn every_call_gets_a_scratch_agent_directory_of_its_own_with_only_links_to_the_login_and_the_overlay() {
    let s = with_calls(omp_answers(&["one", "two"]));
    let ready = s.ready();
    s.call(&ready, "x").expect("first");
    s.call(&ready, "y").expect("second");
    let login = s.bin.login_dir();
    let want = sorted(vec![
        format!("agent.db -> {}", login.join("agent.db").display()),
        format!("models.db -> {}", login.join("models.db").display()),
        format!("models.db-wal -> {}", login.join("models.db-wal").display()),
        "overlay.yml".to_string(),
    ]);
    let tmp = s.tmp.canonicalize().expect("temp root");
    let mut scratches = Vec::new();
    for record in s.bin.omp_records() {
        // The links are the login and the catalogue; no mcp.json, config.yml or extensions folder is linked (the login directory holds them).
        assert_eq!(sorted(record.agent.clone()), want, "{} run", record.kind);
        assert_eq!(record.overlay, OVERLAY);
        assert!(record.cwd_entries.is_empty() && record.home_entries.is_empty(), "the working directory and HOME start empty: {record:?}");
        let scratch = record.cwd.parent().expect("scratch").to_path_buf();
        assert_eq!(record.cwd, scratch.join("cwd"));
        assert_eq!(scratch.parent(), Some(tmp.as_path()));
        assert!(scratch.file_name().is_some_and(|n| n.to_string_lossy().starts_with("explain-mr-")));
        assert_eq!(record.env.get("PI_CODING_AGENT_DIR"), Some(&scratch.join("agent").display().to_string()));
        assert_eq!(record.env.get("HOME"), Some(&scratch.join("home").display().to_string()));
        assert!(!scratch.exists(), "removed afterwards");
        assert_eq!(record.modes, ["drwx------"; 3], "the working directory, the scratch directory (the links to the login are in it) and the agent directory are the owner's alone");
        scratches.push(scratch);
    }
    scratches.sort();
    scratches.dedup();
    assert_eq!(scratches.len(), s.bin.omp_records().len(), "one scratch directory per omp call");
    assert!(login.join("mcp.json").is_file() && login.join("config.yml").is_file(), "they are in the login directory, and never reached");
}

#[test]
fn no_secret_of_the_login_reaches_the_output_the_arguments_the_environment_or_the_data_root_and_omp_auth_is_never_run() {
    let s = with_calls(omp_answers(&["the answer"]));
    let mut env = s.bin.env(&[]);
    env.extend(SECRETS.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let ready = s.preflight_with(&env, Some(MODEL), &Cancel::new()).expect("preflight");
    let answer = s.call_with(&ready, &env, "the diff", secs(20), &Cancel::new()).expect("answer");
    assert!(!answer.text.contains(LOGIN_SECRET) && !format!("{ready:?}").contains(LOGIN_SECRET));
    for record in s.bin.omp_records() {
        let seen = format!("{:?} {} {:?} {:?}", record.argv, record.stdin, record.env, record.agent);
        assert!(!seen.contains(LOGIN_SECRET), "{} run: {seen}", record.kind);
        for (name, value) in SECRETS {
            assert!(!record.env.contains_key(name) && !record.env.values().any(|v| v == value), "{name} reached the {} call", record.kind);
        }
    }
    // Only the account list (no secret in it) and never `omp auth export`, nor `omp token` without `--list`.
    assert_eq!(s.bin.omp_kinds(), ["help", "version", "token", "probe", "print"]);
    for entry in fs::read_dir(&s.data).expect("data root") {
        let text = fs::read_to_string(entry.expect("entry").path()).expect("file");
        assert!(!text.contains(LOGIN_SECRET));
    }
}

#[test]
fn the_environment_is_the_allowlist_plus_the_runs_own_directories_and_nothing_that_moves_omp_s_files() {
    let s = with_calls(omp_answers(&["ok"]));
    let login = s.bin.login_dir().display().to_string();
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    // Names that would move omp's files, choose another profile or hand it a key from a dotenv, and the parent's own agent directory.
    extra.extend([
        ("XDG_DATA_HOME", "/elsewhere"),
        ("XDG_CONFIG_HOME", "/elsewhere"),
        ("CLAUDE_CONFIG_DIR", "/elsewhere"),
        ("PI_CODING_AGENT_DIR", login.as_str()),
        ("PI_CONFIG_DIR", ".omp"),
        ("PI_AUTO_QA", "1"),
        ("PI_PROXY", "http://proxy.invalid"),
        ("LANG", "C.UTF-8"),
    ]);
    let env = s.bin.env(&extra);
    let ready = s.preflight_with(&env, Some(MODEL), &Cancel::new()).expect("preflight");
    s.call_with(&ready, &env, "x", secs(20), &Cancel::new()).expect("answer");
    for record in s.bin.omp_records() {
        let scratch = record.cwd.parent().expect("scratch").display().to_string();
        for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "CLAUDE_CONFIG_DIR", "PI_CONFIG_DIR", "PI_AUTO_QA", "PI_PROXY", "OMP_PROFILE", "PI_PROFILE"] {
            assert!(!record.env.contains_key(name), "{name} reached the {} call", record.kind);
        }
        for (name, _) in SECRETS {
            assert!(!record.env.contains_key(name), "{name}");
        }
        assert_eq!(record.env.get("LANG").map(String::as_str), Some("C.UTF-8"), "what the allowlist passes still passes");
        assert_eq!(record.env.get("PATH"), Some(&s.bin.dir.display().to_string()));
        assert_ne!(record.env.get("PI_CODING_AGENT_DIR"), Some(&login), "never the parent's, whatever it names");
        assert!(record.env.get("PI_CODING_AGENT_DIR").is_some_and(|d| d.starts_with(&scratch)));
        assert!(record.env.get("HOME").is_some_and(|d| d.starts_with(&scratch) && *d != s.bin.dir.display().to_string()));
    }
}

#[test]
fn omp_s_native_add_on_is_shared_only_when_it_is_the_user_s_and_nobody_else_can_write_it() {
    let s = with_calls(omp_answers(&["ok"]));
    let natives = s.bin.dir.join(".omp").join("natives");
    fs::create_dir_all(&natives).expect("natives");
    fs::set_permissions(&natives, fs::Permissions::from_mode(0o755)).expect("chmod");
    s.run("x").expect("answer");
    let seen: Vec<Option<String>> = s.bin.omp_records().iter().map(|r| r.env.get("PI_NATIVES_DIR").cloned()).collect();
    assert!(seen.iter().all(|n| n.as_deref() == Some(natives.to_str().expect("utf-8"))), "{seen:?}");

    let shared = with_calls(omp_answers(&["ok"]));
    let natives = shared.bin.dir.join(".omp").join("natives");
    fs::create_dir_all(&natives).expect("natives");
    fs::set_permissions(&natives, fs::Permissions::from_mode(0o777)).expect("chmod");
    shared.run("x").expect("answer");
    assert!(shared.bin.omp_records().iter().all(|r| !r.env.contains_key("PI_NATIVES_DIR")), "a directory others can write is not used");

    let none = with_calls(omp_answers(&["ok"]));
    none.run("x").expect("answer");
    assert!(none.bin.omp_records().iter().all(|r| !r.env.contains_key("PI_NATIVES_DIR")));
}

// ---- finding the login as omp does ----

fn env_of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn login_in(home: &Path, relative: &str) -> PathBuf {
    let dir = home.join(relative);
    fs::create_dir_all(&dir).expect("agent dir");
    fs::write(dir.join("agent.db"), "db").expect("agent.db");
    dir
}

#[test]
fn the_login_directory_is_where_omp_would_look_for_it() {
    let root = temp_dir();
    let home_text = root.path.display().to_string();
    let home = home_text.as_str();
    let default = login_in(&root.path, ".omp/agent");
    let profile = login_in(&root.path, ".omp/profiles/work/agent");
    let other = login_in(&root.path, ".omp-other/agent");
    let named = login_in(&root.path, "elsewhere/agent");
    let named_text = named.display().to_string();
    let named_text = named_text.as_str();
    let find = |pairs: &[(&str, &str)]| omp::login_dir(&env_of(pairs));

    assert_eq!(find(&[("HOME", home)]).expect("default"), default);
    assert_eq!(find(&[("HOME", home), ("PI_CODING_AGENT_DIR", named_text)]).expect("agent dir"), named);
    assert_eq!(find(&[("HOME", home), ("PI_PROFILE", "work")]).expect("profile"), profile);
    assert_eq!(find(&[("HOME", home), ("OMP_PROFILE", "work")]).expect("profile"), profile);
    // A named profile ignores PI_CODING_AGENT_DIR, as omp does; OMP_PROFILE wins over PI_PROFILE even when it is empty.
    assert_eq!(find(&[("HOME", home), ("PI_PROFILE", "work"), ("PI_CODING_AGENT_DIR", named_text)]).expect("profile wins"), profile);
    assert_eq!(find(&[("HOME", home), ("OMP_PROFILE", ""), ("PI_PROFILE", "work")]).expect("empty wins"), default);
    assert_eq!(find(&[("HOME", home), ("PI_CONFIG_DIR", ".omp-other")]).expect("config dir"), other);

    for (what, pairs) in [
        ("no HOME", vec![]),
        ("a relative HOME", vec![("HOME", "relative")]),
        ("a profile that climbs", vec![("HOME", home), ("PI_PROFILE", "../x")]),
        ("a profile with a slash", vec![("HOME", home), ("OMP_PROFILE", "a/b")]),
        ("a config dir with a slash", vec![("HOME", home), ("PI_CONFIG_DIR", "a/b")]),
        ("a relative agent dir", vec![("HOME", home), ("PI_CODING_AGENT_DIR", "agent")]),
        ("a profile with no login", vec![("HOME", home), ("PI_PROFILE", "nobody")]),
    ] {
        let error = find(&pairs).expect_err(what);
        assert_eq!(error.reason, Reason::NotSubscription, "{what}");
    }
    let error = find(&[("HOME", home), ("PI_PROFILE", "nobody")]).expect_err("no login");
    assert!(error.explain().contains("omp login") && error.detail.contains("nobody") && error.detail.contains("profile nobody"), "{}", error.explain());
}

#[test]
fn a_profile_s_login_is_what_gets_linked_and_nothing_runs_without_a_login() {
    let s = with_calls(omp_answers(&["ok"]));
    let profile = login_in(&s.bin.dir, ".omp/profiles/work/agent");
    fs::write(profile.join("models.db"), "its catalogue").expect("models.db");
    s.preflight_with(&s.bin.env(&[("PI_PROFILE", "work")]), Some(MODEL), &Cancel::new()).expect("preflight");
    let help = &s.bin.omp_records()[0];
    assert!(help.agent.iter().any(|l| l == &format!("agent.db -> {}", profile.join("agent.db").display())), "{:?}", help.agent);
    assert!(!help.agent.iter().any(|l| l.contains(&s.bin.login_dir().display().to_string())), "the default login is not linked");

    let bare = with_calls(vec![]);
    fs::remove_file(bare.bin.login_dir().join("agent.db")).expect("remove the login");
    let error = bare.preflight().expect_err("no login");
    assert_eq!(error.reason, Reason::NotSubscription);
    assert!(error.explain().contains("omp login"), "{}", error.explain());
    assert!(bare.bin.omp_records().is_empty(), "omp was not started");
}

// ---- tools off is verified ----

#[test]
fn the_help_must_list_no_tools_mode_and_config_as_flag_lines_and_nothing_else_runs_when_one_is_missing() {
    for missing in ["--no-tools", "--mode", "--config"] {
        let s = setup(OmpScenario { missing_flags: vec![missing], calls: omp_answers(&["ok"]), ..OmpScenario::default() });
        let error = s.preflight().expect_err(missing);
        assert_eq!(error.reason, Reason::NoToolsFlag, "{missing}");
        assert!(error.detail.contains(missing) && error.explain().contains("omp update"), "{}", error.explain());
        // The help still mentions the flag in an example, which is not a flag line.
        assert_eq!(s.bin.omp_kinds(), ["help"], "{missing}");
    }
}

#[test]
fn a_probe_that_reports_a_declared_tool_fails_with_tools_not_off_naming_them_and_no_prompt_is_sent() {
    let probe = Stream::new("ok").declaring(&["report_issue", "mcp__basic_memory_delete_note"]).call();
    let s = setup(OmpScenario { probes: vec![probe], calls: omp_answers(&["the answer"]), ..OmpScenario::default() });
    let error = s.run("THE DIFF").expect_err("tools");
    assert_eq!((error.reason, error.cli), (Reason::ToolsNotOff, rundr_explain::model::Cli::Omp));
    assert!(error.detail.contains("omp still offers tools: report_issue, mcp__basic_memory_delete_note"), "{}", error.detail);
    assert_eq!(s.bin.omp_kinds(), ["help", "version", "token", "probe"]);
    assert!(s.bin.omp_prints().is_empty(), "the diff was never sent");
    assert!(s.bin.omp_records().iter().all(|r| !r.stdin.contains("THE DIFF")));
    assert!(!s.data.join(PROBE_CACHE).exists(), "a failing probe is not remembered");
}

#[test]
fn a_probe_that_calls_a_tool_or_does_not_say_what_was_declared_fails_the_same_way() {
    for (what, probe) in [
        ("a tool call", Stream::new("ok").calling_a_tool().call()),
        ("no requestControls", Stream::new("ok").without_controls().call()),
        ("a deferred tool", {
            let events = Stream::new("ok").events().replace("\"deferred\":[]", "\"deferred\":[\"goal\"]");
            Call::Output { stdout: events, stderr: String::new(), code: 0 }
        }),
    ] {
        let s = setup(OmpScenario { probes: vec![probe], calls: omp_answers(&["x"]), ..OmpScenario::default() });
        assert_eq!(reason(s.preflight()), Reason::ToolsNotOff, "{what}");
        assert!(s.bin.omp_prints().is_empty(), "{what}");
    }
}

#[test]
fn a_probe_that_fails_for_another_reason_is_that_reason_and_sends_no_prompt() {
    for (what, probe, want) in [
        ("exit 1", exit_with(1, "error: boom\n", ""), Reason::Exit),
        ("an error event", Stream::new("ok").with_error_event("overloaded").call(), Reason::Envelope),
        ("another provider", Stream::new("ok").provider("openai").call(), Reason::Envelope),
        ("no answer", empty(), Reason::Empty),
    ] {
        let s = setup(OmpScenario { probes: vec![probe], calls: omp_answers(&["x"]), ..OmpScenario::default() });
        assert_eq!(reason(s.preflight()), want, "{what}");
        assert!(s.bin.omp_prints().is_empty(), "{what}");
    }
}

fn cache_of(s: &Setup) -> Value {
    serde_json::from_slice(&fs::read(s.data.join(PROBE_CACHE)).expect("the probe cache")).expect("json")
}

#[test]
fn a_passing_probe_is_remembered_per_omp_version_flags_and_overlay_so_it_runs_once_per_version() {
    let s = with_calls(omp_answers(&["a", "b", "c", "d", "e"]));
    let probes = |s: &Setup| s.bin.omp_kinds().iter().filter(|k| *k == "probe").count();
    s.ready();
    assert_eq!(probes(&s), 1);
    let cache = cache_of(&s);
    assert_eq!(cache["version"], "omp/19.1.0");
    assert_eq!(cache["flags"], json!(OMP_ARGS));
    assert_eq!(cache["overlay"], OVERLAY);

    s.ready();
    assert_eq!(probes(&s), 1, "the second run used the cache");
    assert_eq!(s.bin.omp_kinds().iter().filter(|k| *k == "help").count(), 2, "the cheap checks still run every time");

    // Another omp version is another probe, and the cache then names it.
    s.bin.set_omp(&OmpScenario { version: "omp/19.2.0", calls: omp_answers(&["x"]), ..OmpScenario::default() });
    s.ready();
    assert_eq!(probes(&s), 2);
    assert_eq!(cache_of(&s)["version"], "omp/19.2.0");
    s.ready();
    assert_eq!(probes(&s), 2);

    // A cache made for other flags or another overlay, or one that is not a cache, counts for nothing.
    for (what, damaged) in [
        ("other flags", json!({ "version": "omp/19.2.0", "flags": ["-p"], "overlay": OVERLAY }).to_string()),
        ("another overlay", json!({ "version": "omp/19.2.0", "flags": OMP_ARGS, "overlay": "dev:\n  autoqa: true\n" }).to_string()),
        ("not json", "{ not json".to_string()),
        ("empty", String::new()),
    ] {
        fs::write(s.data.join(PROBE_CACHE), damaged).expect("damage the cache");
        let before = probes(&s);
        s.ready();
        assert_eq!(probes(&s), before + 1, "{what}");
        assert_eq!(cache_of(&s)["overlay"], OVERLAY, "{what}: and it is made again");
    }
}

#[test]
fn a_real_run_that_declares_a_tool_calls_one_or_does_not_say_what_was_declared_is_discarded() {
    for (what, stream) in [
        ("a declared tool", Stream::new("a perfectly good answer").declaring(&["bash"])),
        ("a tool call with nothing declared", Stream::new("a perfectly good answer").calling_a_tool()),
        ("no requestControls", Stream::new("a perfectly good answer").without_controls()),
    ] {
        let s = with_calls(vec![stream.call()]);
        let error = s.run("x").expect_err(what);
        assert_eq!(error.reason, Reason::ToolsNotOff, "{what}: {}", error.detail);
        assert!(error.detail.contains("discarded"), "{what}: {}", error.detail);
    }
    let s = with_calls(vec![Stream::new("answer").declaring(&["bash", "read"]).call()]);
    assert!(s.run("x").expect_err("tools").detail.contains("bash, read"));
}

// ---- the subscription ----

#[test]
fn a_provider_with_no_oauth_login_or_an_account_list_that_cannot_be_read_is_not_a_subscription() {
    for accounts in ["none", "garbage"] {
        let s = setup(OmpScenario { accounts, calls: omp_answers(&["x"]), ..OmpScenario::default() });
        let error = s.preflight().expect_err(accounts);
        assert_eq!(error.reason, Reason::NotSubscription, "{accounts}");
        assert!(error.explain().contains("omp login anthropic") && error.explain().contains("not an API key") && error.detail.contains("anthropic"), "{}", error.explain());
        assert_eq!(s.bin.omp_kinds(), ["help", "version", "token", "broker-check"], "{accounts}: no probe and no prompt; the broker was looked for to say why");
    }
}

#[test]
fn the_account_list_is_asked_for_the_models_own_provider() {
    let s = with_calls(omp_answers(&["x"]));
    s.preflight_with(&s.bin.env(&[]), Some("openai-codex/gpt-fake-1"), &Cancel::new()).expect_err("the probe answers as anthropic, not as openai-codex");
    assert_eq!(s.bin.omp_records()[2].argv, ["token", "openai-codex", "--list"]);
}

#[test]
fn a_run_whose_answer_comes_from_another_provider_than_the_checked_one_is_discarded() {
    let s = with_calls(vec![Stream::new("answer").provider("openai").call()]);
    let error = s.run("x").expect_err("provider");
    assert_eq!(error.reason, Reason::Envelope);
    assert!(error.detail.contains("openai") && error.detail.contains("anthropic"), "{}", error.detail);
}

// ---- the model ----

#[test]
fn an_explicit_model_is_provider_slash_name_in_safe_characters() {
    let s = with_calls(omp_answers(&["x"]));
    for model in ["", "sonnet", "--api-key=x", "anthropic/--x", "Anthropic/x", "a b/c", "anthropic/", "/x", "a/b//c", "a/../b", "a/b;c", "a/b$(x)", "a/b\nc"] {
        let error = s.preflight_with(&s.bin.env(&[]), Some(model), &Cancel::new()).expect_err("not a model");
        assert_eq!((error.reason, error.cli), (Reason::NoModel, rundr_explain::model::Cli::Omp), "{model:?}");
    }
    assert!(s.bin.omp_records().is_empty(), "nothing was started for any of them");
    for good in ["anthropic/claude-sonnet-5-5", "openai-codex/gpt-5.2", "openrouter/anthropic/claude-x:free", "xai-oauth/grok-4", "a1/b_2.3-4"] {
        assert!(omp::is_selector(good), "{good}");
    }
    assert!(!omp::is_selector(&format!("a/{}", "b".repeat(100))));
}

// ---- failures, as for claude ----

#[test]
fn no_omp_on_path_is_not_found_decided_before_anything_is_spawned() {
    let root = temp_dir();
    let bin = make_bin_with(&root, Claude::None, OmpBin::None);
    let error = omp::preflight(&PreflightOptions { model: Some(MODEL), auto: false, env: &bin.env(&[]), explain_env: &[], home: &root.path, tmp: &root.path, cancel: &Cancel::new() }).expect_err("not found");
    assert_eq!((error.reason, error.cli), (Reason::NotFound, rundr_explain::model::Cli::Omp));
    assert!(error.explain().contains("Install oh-my-pi") && error.explain().contains("Dock or Finder"), "{}", error.explain());
    let real = find_on_path("omp", std::env::var("PATH").ok().as_deref());
    assert_ne!(find_on_path("omp", Some(&bin.dir.display().to_string())), real, "the test path never reaches the real omp");
}

#[test]
fn an_omp_that_cannot_be_started_is_a_spawn_failure() {
    let root = temp_dir();
    let bin = make_bin_with(&root, Claude::None, OmpBin::Broken);
    let error = omp::preflight(&PreflightOptions { model: Some(MODEL), auto: false, env: &bin.env(&[]), explain_env: &[], home: &root.path, tmp: &root.path, cancel: &Cancel::new() }).expect_err("spawn");
    assert_eq!(error.reason, Reason::Spawn);
}

#[test]
fn a_non_zero_exit_is_a_failure_even_with_an_answer_on_stdout() {
    let s = with_calls(vec![exit_with(1, "boom: rate limited\n", &Stream::new("a perfectly good answer").events())]);
    let error = s.run("x").expect_err("failure");
    assert_eq!(error.reason, Reason::Exit);
    assert!(error.detail.contains("code 1") && error.detail.contains("omp"), "{}", error.detail);

    let silent = with_calls(vec![exit_with(3, "error: No API key found for anthropic.\n  at somewhere\n", "")]);
    let error = silent.run("x").expect_err("failure");
    assert_eq!(error.reason, Reason::Exit);
    assert!(error.detail.contains("code 3") && error.detail.contains("No API key found for anthropic"), "{}", error.detail);
}

#[test]
fn an_error_event_or_an_answer_that_stopped_on_an_error_is_a_failure() {
    let s = with_calls(vec![Stream::new("half an answer").with_error_event("Credit balance is too low").call()]);
    let error = s.run("x").expect_err("event");
    assert_eq!(error.reason, Reason::Envelope);
    assert!(error.detail.contains("Credit balance is too low"), "{}", error.detail);
    for stop in ["error", "aborted"] {
        let s = with_calls(vec![Stream::new("half an answer").stopping(stop, "529 overloaded").call()]);
        let error = s.run("x").expect_err(stop);
        assert_eq!(error.reason, Reason::Envelope, "{stop}");
        assert!(error.detail.contains("529 overloaded") && error.detail.contains(stop), "{}", error.detail);
    }
}

#[test]
fn output_that_is_not_json_events_or_holds_no_assistant_message_is_a_failure() {
    let streams = [
        "Here is your walkthrough: {\"title\":\"x\"}\n",
        "{\"type\":\"session\",\"id\":\"x\"}\nnot json\n",
        "{\"type\":\"session\",\"id\":\"x\"}\n{\"type\":\"agent_end\",\"messages\":[]}\n",
    ];
    for stdout in streams {
        let s = with_calls(vec![raw(stdout)]);
        assert_eq!(reason(s.run("x")), Reason::Envelope, "{stdout}");
    }
}

#[test]
fn empty_output_and_a_blank_answer_are_failures() {
    assert_eq!(reason(with_calls(vec![empty()]).run("x")), Reason::Empty);
    assert_eq!(reason(with_calls(omp_answers(&["  \n"])).run("x")), Reason::Empty);
}

#[test]
fn the_answer_is_the_text_of_the_last_assistant_message_and_thinking_is_not_part_of_it() {
    let mut events: Vec<Value> = Stream::new("the real answer").events().lines().map(|l| serde_json::from_str(l).expect("json")).collect();
    let end = events.iter().rposition(|e| e["type"] == "message_end").expect("message_end");
    events[end]["message"]["content"] = json!([{ "type": "thinking", "thinking": "let me think" }, { "type": "text", "text": "the real " }, { "type": "text", "text": "answer" }]);
    let stdout: String = events.iter().map(|e| format!("{e}\n")).collect();
    let got = with_calls(vec![raw(&stdout)]).run("x").expect("answer");
    assert_eq!(got.text, "the real answer");
}

#[test]
fn a_cancel_kills_the_group_with_sigkill_for_a_grandchild_that_ignores_sigterm() {
    let s = with_calls(vec![]);
    let pid_file = s.root.path.join("grandchild.pid");
    s.bin.set_omp(&OmpScenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), true)), on_sigterm: None }], ..OmpScenario::default() });
    let ready = s.ready();
    let cancel = Cancel::new();
    let env = s.bin.env(&[]);
    let worker = {
        let (cancel, ready, env) = (cancel.clone(), ready.clone(), env.clone());
        let tmp = s.tmp.clone();
        std::thread::spawn(move || omp::call_model(&ready, &omp::CallOptions { prompt: "x", timeout: secs(60), env: &env, cancel: &cancel, tmp: &tmp }))
    };
    assert!(wait_for(secs(20), || read_pid(&pid_file).is_some()), "no grandchild pid");
    let pid = read_pid(&pid_file).expect("pid");
    assert!(is_alive(pid));
    llm::set_kill_grace(Some(GRACE));
    let started = Instant::now();
    cancel.cancel();
    assert_eq!(reason(worker.join().expect("worker")), Reason::Cancelled);
    assert!(started.elapsed() >= GRACE.mul_f32(0.9), "{:?}", started.elapsed());
    assert!(wait_for(secs(3), || !is_alive(pid)));
    assert!(!is_alive(s.bin.omp_prints()[0].pid));
}

#[test]
fn a_cancel_that_is_already_set_starts_nothing() {
    let s = with_calls(omp_answers(&["ok"]));
    let cancel = Cancel::new();
    cancel.cancel();
    let error = s.preflight_with(&s.bin.env(&[]), Some(MODEL), &cancel).expect_err("cancelled");
    assert_eq!(error.reason, Reason::Cancelled);
    assert!(s.bin.omp_records().is_empty());
}

#[test]
fn more_than_4_mb_of_output_is_too_large_and_the_child_is_killed() {
    let s = with_calls(vec![Call::Flood { bytes: MAX_STDOUT_BYTES + 64 * 1024 }]);
    let ready = s.ready();
    let error = s.call_with(&ready, &s.bin.env(&[]), "x", secs(30), &Cancel::new()).expect_err("too large");
    assert_eq!(error.reason, Reason::TooLarge);
    assert!(error.detail.contains("omp printed more than"), "{}", error.detail);
    assert!(!is_alive(s.bin.omp_prints()[0].pid));
}

// ---- the user's own default model ----

fn with_default(default: DefaultModel) -> Setup {
    setup(OmpScenario { default_model: default, calls: vec![Stream::new("the answer").model("claude-fake-default").call()], ..OmpScenario::default() })
}

#[test]
fn with_no_model_the_users_default_is_read_with_omp_config_get_in_a_cleaned_environment_and_passed_as_model() {
    let s = with_default(DefaultModel::Set(FAKE_DEFAULT_MODEL));
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    extra.extend([("XDG_CONFIG_HOME", "/elsewhere"), ("XDG_DATA_HOME", "/elsewhere"), ("CLAUDE_CONFIG_DIR", "/elsewhere"), ("PI_AUTO_QA", "1")]);
    let env = s.bin.env(&extra);
    let ready = s.preflight_with(&env, None, &Cancel::new()).expect("preflight");
    assert_eq!((ready.model.as_str(), ready.thinking.as_deref(), ready.from_default), (FAKE_DEFAULT_MODEL, None, true));
    let answer = s.call_with(&ready, &env, "the diff", secs(20), &Cancel::new()).expect("answer");
    assert_eq!(answer, ModelAnswer { text: "the answer".into(), model: Some("anthropic/claude-fake-default".into()) }, "what ran is what is recorded");

    let records = s.bin.omp_records();
    assert_eq!(records.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["help", "version", "config", "token", "probe", "print"]);
    let config = &records[2];
    assert_eq!(config.argv, ["config", "get", "modelRoles", "--json"]);
    // The one call that runs against the real agent directory, with the allowlisted environment and nothing of ours in it.
    assert_eq!(config.env.get("PI_CODING_AGENT_DIR"), Some(&s.bin.login_dir().display().to_string()));
    assert_eq!(config.env.get("HOME"), Some(&s.bin.dir.display().to_string()), "HOME is the user's own");
    for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "CLAUDE_CONFIG_DIR", "PI_AUTO_QA", "PI_PROFILE", "OMP_PROFILE"] {
        assert!(!config.env.contains_key(name), "{name}");
    }
    for (name, value) in SECRETS {
        assert!(!config.env.contains_key(name) && !config.env.values().any(|v| v == value), "{name} reached `omp config get`");
    }
    // In an empty working directory of its own (no project configuration is read), removed afterwards.
    assert_eq!(config.cwd.parent(), Some(s.tmp.canonicalize().expect("temp root").as_path()));
    assert!(config.cwd_entries.is_empty() && !config.cwd.exists());
    assert_eq!(config.modes[0], "drwx------");
    assert_eq!(records[3].argv, ["token", "anthropic", "--list"], "the login that is checked is the default model's provider");
    for run in &records[4..] {
        assert!(run.argv.iter().any(|a| a == &format!("--model={FAKE_DEFAULT_MODEL}")), "{:?}", run.argv);
        assert!(!run.argv.iter().any(|a| a.starts_with("--thinking")), "{:?}", run.argv);
    }
    assert!(s.bin.left_in_tmp().is_empty() && fs::read_dir(&s.tmp).expect("temp root").next().is_none());
}

#[test]
fn a_thinking_level_after_the_default_model_is_passed_as_thinking_and_never_as_part_of_the_model() {
    let cases = [
        ("off", "anthropic/claude-fake-default:off"),
        ("minimal", "anthropic/claude-fake-default:minimal"),
        ("low", "anthropic/claude-fake-default:low"),
        ("medium", "anthropic/claude-fake-default:medium"),
        ("high", "anthropic/claude-fake-default:high"),
        ("xhigh", "anthropic/claude-fake-default:xhigh"),
        ("max", "anthropic/claude-fake-default:max"),
        ("auto", "anthropic/claude-fake-default:auto"),
    ];
    assert_eq!(cases.map(|(level, _)| level), omp::THINKING_LEVELS, "every documented level, and only those");
    for (level, value) in cases {
        let s = with_default(DefaultModel::Set(value));
        let ready = s.ready_for(None);
        assert_eq!((ready.model.as_str(), ready.thinking.as_deref()), (FAKE_DEFAULT_MODEL, Some(level)), "{value}");
        s.call(&ready, "x").expect("answer");
        for run in &s.bin.omp_records()[4..] {
            assert!(run.argv.iter().any(|a| a == &format!("--model={FAKE_DEFAULT_MODEL}")), "{value}: {:?}", run.argv);
            assert!(run.argv.iter().any(|a| a == &format!("--thinking={level}")), "{value}: {:?}", run.argv);
            assert!(!run.argv.iter().any(|a| a.contains(':')), "{value}: no suffix is left on the model: {:?}", run.argv);
        }
    }
}

#[test]
fn a_default_model_that_is_not_provider_slash_name_with_a_known_level_is_no_model_and_nothing_is_sent() {
    for value in [
        "anthropic/claude-x:turbo", "anthropic/claude-x:medium:high", "anthropic/claude-x:", "anthropic/claude-x:MEDIUM", ":medium", "/x:medium", "sonnet", "sonnet:medium",
        "Anthropic/x", "--x/y", "anthropic/--x", "a b/c", "anthropic/x;rm", "anthropic/$(id)", "a/../b", "a/b//c", "  ", "",
    ] {
        let s = with_default(DefaultModel::Set(value));
        let error = s.preflight_with(&s.bin.env(&[]), None, &Cancel::new()).expect_err(value);
        assert_eq!((error.reason, error.cli), (Reason::NoModel, rundr_explain::model::Cli::Omp), "{value:?}: {}", error.detail);
        assert!(error.detail.contains("omp has no"), "{value:?}: {}", error.detail);
        assert_eq!(s.bin.omp_kinds(), ["help", "version", "config"], "{value:?}: no login check, probe or prompt went out");
        assert!(s.bin.left_in_tmp().is_empty(), "{value:?}");
    }
    let unknown = with_default(DefaultModel::Set("anthropic/claude-x:turbo"));
    let error = unknown.preflight_with(&unknown.bin.env(&[]), None, &Cancel::new()).expect_err("suffix");
    assert!(error.detail.contains("turbo") && error.detail.contains("thinking level"), "an unknown suffix is rejected, not passed on: {}", error.detail);
}

#[test]
fn no_default_model_set_is_the_documented_message_and_an_unreadable_answer_is_an_error_of_its_own() {
    let none = with_default(DefaultModel::Unset);
    let error = none.preflight_with(&none.bin.env(&[]), None, &Cancel::new()).expect_err("no default");
    assert_eq!((error.reason, error.detail.as_str()), (Reason::NoModel, "omp has no default model"));
    assert_eq!(error.detail, omp::NO_DEFAULT_MODEL);
    assert_eq!(error.explain(), "omp \u{b7} your default model could not be used: omp has no default model.\n\nChoose a model in Settings or pass --model.");
    assert_eq!(none.bin.omp_kinds(), ["help", "version", "config"]);

    let not_json = with_default(DefaultModel::NotJson);
    assert_eq!(reason(not_json.preflight_with(&not_json.bin.env(&[]), None, &Cancel::new())), Reason::Envelope);
    let fails = with_default(DefaultModel::Fails);
    let error = fails.preflight_with(&fails.bin.env(&[]), None, &Cancel::new()).expect_err("exit 1");
    assert!(error.reason == Reason::Exit && error.detail.contains("omp config get modelRoles"), "{error:?}");
    for s in [&none, &not_json, &fails] {
        assert_eq!(s.bin.omp_kinds(), ["help", "version", "config"], "nothing was sent");
        assert!(s.bin.left_in_tmp().is_empty());
    }
}

#[test]
fn an_explicit_model_always_wins_and_omp_config_get_is_not_even_run() {
    let s = with_default(DefaultModel::Set("openai-codex/gpt-5.2:high"));
    let ready = s.ready_for(Some(MODEL));
    assert_eq!((ready.model.as_str(), ready.thinking.as_deref(), ready.from_default), (MODEL, None, false));
    assert!(!s.bin.omp_kinds().iter().any(|k| k == "config"), "{:?}", s.bin.omp_kinds());
    assert_eq!(s.bin.omp_records()[2].argv, ["token", "anthropic", "--list"]);
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn a_hang_is_a_timeout_and_the_child_and_its_scratch_directory_are_gone_when_the_call_returns() {
        let s = with_calls(vec![hang()]);
        let ready = s.ready();
        let started = Instant::now();
        let error = s.call_with(&ready, &s.bin.env(&[]), "x", Duration::from_millis(1500), &Cancel::new()).expect_err("timeout");
        assert_eq!((error.reason, error.cli), (Reason::Timeout, rundr_explain::model::Cli::Omp));
        assert!(error.detail.contains("omp did not answer within 1.5 s"), "{}", error.detail);
        assert!(started.elapsed() < secs(4));
        let record = &s.bin.omp_prints()[0];
        assert!(!is_alive(record.pid));
        assert!(!record.cwd.parent().expect("scratch").exists());
    }

    #[test]
    fn exit_0_with_a_good_answer_after_the_timeout_is_still_a_timeout() {
        let s = with_calls(vec![Call::Hang { grandchild: None, on_sigterm: Some(Stream::new("a perfectly good answer").events()) }]);
        let ready = s.ready();
        let error = s.call_with(&ready, &s.bin.env(&[]), "x", Duration::from_millis(1500), &Cancel::new()).expect_err("timeout");
        assert_eq!(error.reason, Reason::Timeout);
        assert_eq!(s.bin.omp_kinds().last().map(String::as_str), Some("sigterm"), "the fake did print its answer and exit 0");
    }

    #[test]
    fn a_timeout_kills_the_whole_process_group_the_grandchild_included() {
        let s = with_calls(vec![]);
        let pid_file = s.root.path.join("grandchild.pid");
        s.bin.set_omp(&OmpScenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }], ..OmpScenario::default() });
        let ready = s.ready();
        let error = s.call_with(&ready, &s.bin.env(&[]), "x", secs(2), &Cancel::new()).expect_err("timeout");
        assert_eq!(error.reason, Reason::Timeout);
        let pid = read_pid(&pid_file).expect("the grandchild wrote its pid");
        assert!(wait_for(secs(3), || !is_alive(pid)), "grandchild {pid} is still alive");
    }
}
