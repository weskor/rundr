//! `rundr explain generate --cli=auto|claude|omp`: which CLI runs (omp first in `auto`, then claude), the user's own default model for omp, the
//! rules of a model setting's shape, the fallback of `auto` and what it says, the errors that name both reasons, and what `meta.cli` and
//! `meta.model` record. In-process against the fake `claude` and the fake `omp` and a real repository.
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::fake::*;
use common::fixtures::*;
use rundr_explain::generator::llm::Cancel;
use rundr_explain::model::{Cli, Walkthrough};
use serde_json::{Value, json};

const MODEL: &str = "anthropic/claude-fake-1";
/// What the fake omp's answers say they came from when the model was the default (see [`World::omp_defaults_to`]).
const DEFAULT_RAN: &str = "anthropic/claude-fake-default";

struct World {
    repo: GenRepo,
    bin: Bin,
    good: String,
    bad: String,
}

fn world(claude: Claude, omp: OmpBin) -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let mut broken = answer.clone();
    broken["steps"][1]["excerpt"] = json!("+this line is in no hunk");
    let bin = make_bin_with(&repo.work, claude, omp);
    World { repo, bin, good: answer.to_string(), bad: broken.to_string() }
}

impl World {
    fn claude_says(&self, calls: Vec<Call>) {
        self.bin.set(&Scenario { calls, ..Scenario::default() });
    }

    fn omp_says(&self, calls: Vec<Call>) {
        self.bin.set_omp(&OmpScenario { calls, ..OmpScenario::default() });
    }

    /// An omp whose own default model is [`FAKE_DEFAULT_MODEL`] (what the scenario says unless told otherwise) and whose answers come from it.
    fn omp_defaults_to(&self, answer: &str) {
        self.omp_says(vec![Stream::new(answer).model("claude-fake-default").call()]);
    }

    fn target(&self) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        self.repo.work.path.join(format!("cli-omp-{}", COUNT.fetch_add(1, Ordering::Relaxed))).join("walkthrough.json")
    }

    fn generate(&self, out: &Path, extra: &[&str]) -> Ran {
        let env = self.bin.env(&[("RUNDR_HOME", self.repo.work.path.join("home").to_str().expect("utf-8"))]);
        let change = format!("--change={}", self.repo.change_file().display());
        let out = format!("--out={}", out.display());
        let mut args = vec!["generate", change.as_str(), out.as_str(), "--json"];
        args.extend_from_slice(extra);
        let ran = run_cli(&args, env, &self.repo.work.path, Cancel::new());
        assert!(self.bin.left_in_tmp().is_empty(), "scratch directories were left behind: {:?}", self.bin.left_in_tmp());
        ran
    }

    /// Nothing was asked of any model: the diff went to neither CLI (an omp probe, which holds no repository data, may have run).
    fn no_prompt_was_sent(&self) {
        assert!(self.bin.prints().is_empty() && self.bin.omp_prints().is_empty());
    }
}

fn written(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).expect("file")).expect("json")
}

fn error_of(ran: &Ran) -> (i64, String, String) {
    let error = ran.last_error();
    (error["code"].as_i64().unwrap_or(-1), error["reason"].as_str().unwrap_or("").to_string(), error["message"].as_str().unwrap_or("").to_string())
}

/// The result line of a run with `--json`.
fn result_of(ran: &Ran) -> Value {
    Ran::json_lines(&ran.stdout).into_iter().next().expect("a result line")
}

/// The `select` progress event, when the run said how it chose.
fn select_event(ran: &Ran) -> Option<String> {
    Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "select").map(|l| l["detail"].as_str().unwrap_or("").to_string())
}

fn notes_of(result: &Value) -> Vec<String> {
    result["notes"].as_array().map(|n| n.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn has_model_arg(argv: &[String]) -> bool {
    argv.iter().any(|a| a.starts_with("--model"))
}

// ---- auto: omp first ----

#[test]
fn auto_picks_omp_first_with_its_own_default_model_and_never_starts_claude_when_omp_works() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.claude_says(answers(&[&w.good, &w.good]));
    w.omp_defaults_to(&w.good);

    // No --cli and no --model at all: omp, and the model is the user's own default in omp, resolved by `omp config get`.
    let out = w.target();
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let file = written(&out);
    assert_eq!(file["meta"]["toolsOff"].as_str(), Some("reported"), "meta says how tools-off was shown: omp reported the request's tools");
    assert_eq!((file["meta"]["cli"].as_str(), file["meta"]["model"].as_str(), file["kind"].as_str()), (Some("omp"), Some(DEFAULT_RAN), Some("walkthrough")));
    assert!(w.bin.records().is_empty(), "claude was not started");
    assert_eq!(w.bin.omp_kinds(), ["help", "version", "config", "token", "probe", "print"]);
    assert!(w.bin.omp_prints()[0].argv.iter().any(|a| a == &format!("--model={FAKE_DEFAULT_MODEL}")));
    assert_eq!(result_of(&ran), json!({ "status": "walkthrough", "path": out.display().to_string(), "attempts": 1, "reasons": [], "cli": "omp", "model": DEFAULT_RAN, "toolsOff": "reported" }));
    assert_eq!(select_event(&ran), None, "nothing to tell: the first choice ran with the model it was given");

    // `--cli=auto` is the same as nothing.
    let out = w.target();
    assert_eq!(w.generate(&out, &["--cli=auto"]).code, 0);
    assert_eq!(written(&out)["meta"]["cli"], "omp");
    assert!(w.bin.records().is_empty());

    // A model with a slash is omp's: it wins over the default and `omp config get` is not asked again.
    let configs = w.bin.omp_kinds().iter().filter(|k| *k == "config").count();
    let out = w.target();
    let ran = w.generate(&out, &[&format!("--model={MODEL}")]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(w.bin.omp_kinds().iter().filter(|k| *k == "config").count(), configs, "an explicit model is never looked up");
    assert!(w.bin.omp_prints().last().expect("a call").argv.iter().any(|a| a == &format!("--model={MODEL}")));
    assert_eq!(written(&out)["meta"]["cli"], "omp");
    assert!(w.bin.records().is_empty());
}

#[test]
fn auto_with_a_claude_model_name_gives_omp_its_own_default_and_says_the_setting_applies_to_claude() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.claude_says(answers(&[&w.good]));
    w.omp_defaults_to(&w.good);
    let out = w.target();
    let ran = w.generate(&out, &["--model=sonnet"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(written(&out)["meta"]["cli"], "omp");
    assert!(w.bin.omp_prints()[0].argv.iter().any(|a| a == &format!("--model={FAKE_DEFAULT_MODEL}")), "omp did not get `sonnet`");
    assert!(!w.bin.omp_prints()[0].argv.iter().any(|a| a.contains("sonnet")));
    assert!(w.bin.records().is_empty(), "claude was not started");
    let notes = notes_of(&result_of(&ran));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("omp used its default model") && notes[0].contains(FAKE_DEFAULT_MODEL) && notes[0].contains("sonnet") && notes[0].contains("applies to claude"), "{notes:?}");
    assert!(select_event(&ran).is_some_and(|d| d.contains("applies to claude")), "the progress says so too");
}

#[test]
fn auto_falls_back_to_claude_when_omp_is_missing_cannot_start_fails_a_check_or_has_no_login_at_all() {
    let tools = OmpScenario { probes: vec![Stream::new("ok").declaring(&["report_issue"]).call()], ..OmpScenario::default() };
    let cases: Vec<(&str, OmpBin, OmpScenario, Option<&str>)> = vec![
        ("no omp", OmpBin::None, OmpScenario::default(), None),
        ("an omp that cannot start", OmpBin::Broken, OmpScenario::default(), Some("Could not start")),
        ("a probe that reports a tool", OmpBin::Fake, tools, Some("omp still offers tools: report_issue")),
        ("no --no-tools in its help", OmpBin::Fake, OmpScenario { missing_flags: vec!["--no-tools"], ..OmpScenario::default() }, Some("--no-tools")),
        ("no OAuth login", OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() }, Some("no OAuth login for provider anthropic")),
    ];
    for (name, omp, scenario, reported) in cases {
        let w = world(Claude::Fake, omp);
        w.claude_says(answers(&[&w.good]));
        if omp == OmpBin::Fake {
            w.bin.set_omp(&OmpScenario { calls: omp_answers(&[&w.good]), ..scenario });
        }
        let out = w.target();
        let ran = w.generate(&out, &[]);
        assert_eq!(ran.code, 0, "{name}: {}", ran.stderr);
        let file = written(&out);
        assert_eq!((file["meta"]["cli"].as_str(), file["kind"].as_str()), (Some("claude"), Some("walkthrough")), "{name}");
        assert_eq!(w.bin.omp_prints().len(), 0, "{name}: no repository data went to omp");
        assert_eq!(w.bin.prints().len(), 1, "{name}");
        assert!(!has_model_arg(&w.bin.prints()[0].argv), "{name}: claude ran with its own default model");
        let result = result_of(&ran);
        assert_eq!((result["cli"].as_str(), result["model"].as_str()), (Some("claude"), Some("claude-fake-1")), "{name}");
        let notes = notes_of(&result);
        match reported {
            None => assert!(notes.is_empty() && select_event(&ran).is_none(), "{name}: an omp that is not installed is no news: {notes:?}"),
            Some(why) => {
                assert_eq!(notes.len(), 1, "{name}: {notes:?}");
                assert!(notes[0].starts_with("omp could not be used, so claude was used instead:") && notes[0].contains(why), "{name}: {notes:?}");
                assert_eq!(select_event(&ran).as_deref(), Some(notes[0].as_str()), "{name}: the progress names the reason too");
            }
        }
    }
}

#[test]
fn auto_runs_the_first_logged_in_providers_model_when_the_defaults_provider_has_no_login_and_says_so() {
    let w = world(Claude::Fake, OmpBin::Fake);
    let from_xai = |text: &str| Stream::new(text).provider("xai-oauth").model("grok-fake-1").call();
    w.bin.set_omp(&OmpScenario { accounts_for: vec![("anthropic", "none")], probes: vec![from_xai("ok")], calls: vec![from_xai(&w.good)], ..OmpScenario::default() });
    let out = w.target();
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!((written(&out)["meta"]["cli"].as_str(), written(&out)["meta"]["model"].as_str()), (Some("omp"), Some("xai-oauth/grok-fake-1")));
    assert!(w.bin.omp_prints()[0].argv.iter().any(|a| a == "--model=xai-oauth/grok-fake-1"), "{:?}", w.bin.omp_prints()[0].argv);
    assert!(w.bin.records().is_empty(), "claude was not started");
    let notes = notes_of(&result_of(&ran));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("no OAuth login for provider anthropic") && notes[0].contains("xai-oauth/grok-fake-1 was used instead"), "{notes:?}");
    assert_eq!(select_event(&ran).as_deref(), Some(notes[0].as_str()));
    // The fake's account list names a person and an organisation; neither is in what the run printed, on stdout or in the progress on stderr, nor in the file.
    let file = fs::read_to_string(&out).expect("the walkthrough");
    for secret in ["someone@example.com", "Someone's Organization"] {
        assert!(!ran.stdout.contains(secret) && !ran.stderr.contains(secret) && !file.contains(secret), "{secret:?} leaked");
    }
}

#[test]
fn a_failed_model_call_names_the_cli_the_provider_the_model_and_the_fix() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.bin.set_omp(&OmpScenario { calls: vec![exit_with(1, "error: omp: the model is overloaded\n", "")], ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &["--cli=omp", &format!("--model={MODEL}")]);
    let (code, reason, message) = error_of(&ran);
    assert_eq!((ran.code, code, reason.as_str()), (2, 2, "exit"));
    for needle in ["omp \u{b7} anthropic/claude-fake-1 could not be used", "overloaded", "Run `omp` in a terminal to see what it says; or pick another model in Settings or with --cli and --model."] {
        assert!(message.contains(needle), "{needle:?} is missing from: {message}");
    }

    // The same for claude: its provider and its model alias are named.
    let w = world(Claude::Fake, OmpBin::None);
    w.bin.set(&Scenario { calls: vec![exit_with(1, "error: claude: overloaded\n", "")], ..Scenario::default() });
    let ran = w.generate(&w.target(), &["--cli=claude", "--model=sonnet"]);
    let (_, reason, message) = error_of(&ran);
    assert_eq!((ran.code, reason.as_str()), (2, "exit"));
    assert!(message.contains("claude \u{b7} Anthropic \u{b7} sonnet could not be used") && message.contains("Run `claude` in a terminal"), "{message}");
}

#[test]
fn auto_falling_back_to_claude_says_claude_used_its_default_when_the_model_setting_was_omps_and_gives_claude_a_claude_name() {
    // An omp-shaped model and no omp: claude runs with its own default and the run says the setting applies to omp.
    let w = world(Claude::Fake, OmpBin::None);
    w.claude_says(answers(&[&w.good, &w.good]));
    let out = w.target();
    let ran = w.generate(&out, &[&format!("--model={MODEL}")]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(!has_model_arg(&w.bin.prints()[0].argv), "claude was not given an omp model");
    assert_eq!(notes_of(&result_of(&ran)), ["claude used its default model; the model setting applies to omp."]);
    assert_eq!(select_event(&ran).as_deref(), Some("claude used its default model; the model setting applies to omp."));
    let call = Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "call").expect("a call event");
    assert_eq!(call["detail"], "claude (default model)", "the progress names who ran and the model");

    // omp present but failing, the same setting: both notes, the reason first.
    let w = world(Claude::Fake, OmpBin::Fake);
    w.claude_says(answers(&[&w.good]));
    w.bin.set_omp(&OmpScenario { accounts: "none", ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &[&format!("--model={MODEL}")]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let notes = notes_of(&result_of(&ran));
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].starts_with("omp could not be used") && notes[1] == "claude used its default model; the model setting applies to omp.", "{notes:?}");

    // A claude-shaped model reaches claude when it is the one that runs, and then there is nothing to say about it.
    let w = world(Claude::Fake, OmpBin::None);
    w.claude_says(answers(&[&w.good]));
    let out = w.target();
    let ran = w.generate(&out, &["--model=sonnet"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(w.bin.prints()[0].argv.iter().any(|a| a == "--model=sonnet"));
    assert!(notes_of(&result_of(&ran)).is_empty());
    let call = Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "call").expect("a call event");
    assert_eq!(call["detail"], "claude (sonnet)");
}

#[test]
fn auto_with_neither_cli_usable_names_both_reasons_omps_first_and_sends_no_prompt() {
    // Neither is on PATH.
    let w = world(Claude::None, OmpBin::None);
    let ran = w.generate(&w.target(), &[&format!("--model={MODEL}")]);
    let (code, reason, message) = error_of(&ran);
    assert_eq!((ran.code, code, reason.as_str()), (2, 2, "not-found"));
    let (omp_at, claude_at) = (message.find("`omp` is not on PATH"), message.find("`claude` is not on PATH"));
    assert!(omp_at.is_some() && claude_at.is_some() && omp_at < claude_at, "omp's reason comes first: {message}");

    // omp still offers a tool, claude has an API key login: omp's reason leads, both are in the message.
    let w = world(Claude::Fake, OmpBin::Fake);
    w.bin.set(&Scenario { auth: "api-key", calls: answers(&[&w.good]), ..Scenario::default() });
    w.bin.set_omp(&OmpScenario { probes: vec![Stream::new("ok").declaring(&["report_issue"]).call()], calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &[&format!("--model={MODEL}")]);
    let (_, reason, message) = error_of(&ran);
    assert_eq!((ran.code, reason.as_str()), (2, "tools-not-off"));
    let (omp_at, claude_at) = (message.find("omp still offers tools: report_issue"), message.find("claude login"));
    assert!(omp_at.is_some() && claude_at.is_some() && omp_at < claude_at, "{message}");
    w.no_prompt_was_sent();

    // claude is not installed, omp is not logged in with a subscription: omp's reason leads.
    let w = world(Claude::None, OmpBin::Fake);
    w.bin.set_omp(&OmpScenario { accounts: "none", calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &[&format!("--model={MODEL}")]);
    let (_, reason, message) = error_of(&ran);
    assert_eq!((ran.code, reason.as_str()), (2, "not-subscription"));
    assert!(message.contains("omp has no OAuth login for provider anthropic") && message.contains("`claude` is not on PATH"), "{message}");
    w.no_prompt_was_sent();

    // omp is not installed, claude is not signed in with a subscription: claude's reason is the one there is.
    let w = world(Claude::Fake, OmpBin::None);
    w.bin.set(&Scenario { auth: "api-key", calls: answers(&[&w.good]), ..Scenario::default() });
    let ran = w.generate(&w.target(), &[]);
    let (_, reason, message) = error_of(&ran);
    assert_eq!((ran.code, reason.as_str()), (2, "not-subscription"));
    assert!(message.contains("`omp` is not on PATH") && message.contains("claude login"), "{message}");

    // omp is installed but has no default model and claude is not installed: a usage error (exit 1) that still says what claude lacked.
    let w = world(Claude::None, OmpBin::Fake);
    w.bin.set_omp(&OmpScenario { default_model: DefaultModel::Unset, models: ModelList::Fails, calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &[]);
    let (code, reason, message) = error_of(&ran);
    assert_eq!((ran.code, code, reason.as_str()), (1, 1, "usage"));
    assert!(message.contains("omp has no default model") && message.contains("Choose a model in Settings") && message.contains("`claude` is not on PATH"), "{message}");
    w.no_prompt_was_sent();

    // omp has no default model and claude is not signed in: the failure is claude's (exit 2), and the message says both.
    let w = world(Claude::Fake, OmpBin::Fake);
    w.bin.set(&Scenario { auth: "logged-out", ..Scenario::default() });
    w.bin.set_omp(&OmpScenario { default_model: DefaultModel::Unset, models: ModelList::Fails, ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &[]);
    let (_, reason, message) = error_of(&ran);
    assert_eq!((ran.code, reason.as_str()), (2, "not-subscription"));
    assert!(message.contains("omp has no default model") && message.contains("claude is not logged in"), "{message}");
    w.no_prompt_was_sent();
}

// ---- an explicit CLI ----

#[test]
fn an_explicit_cli_never_falls_back_to_the_other() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.bin.set(&Scenario { auth: "api-key", calls: answers(&[&w.good]), ..Scenario::default() });
    w.omp_says(omp_answers(&[&w.good]));
    let ran = w.generate(&w.target(), &["--cli=claude"]);
    assert_eq!((ran.code, error_of(&ran).1.as_str()), (2, "not-subscription"));
    assert!(w.bin.omp_records().is_empty(), "omp was not started for --cli=claude");

    let w = world(Claude::Fake, OmpBin::Fake);
    w.claude_says(answers(&[&w.good]));
    w.bin.set_omp(&OmpScenario { accounts: "none", ..OmpScenario::default() });
    let ran = w.generate(&w.target(), &["--cli=omp", &format!("--model={MODEL}")]);
    assert_eq!((ran.code, error_of(&ran).1.as_str()), (2, "not-subscription"));
    assert!(w.bin.records().is_empty(), "claude was not started for --cli=omp");
}

#[test]
fn an_explicit_omp_whose_probe_reports_a_tool_is_exit_2_with_nothing_sent_and_claude_is_not_tried() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.claude_says(answers(&[&w.good]));
    w.bin.set_omp(&OmpScenario { probes: vec![Stream::new("ok").declaring(&["bash"]).call()], calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let out = w.target();
    let ran = w.generate(&out, &["--cli=omp"]);
    let (code, reason, message) = error_of(&ran);
    assert_eq!((ran.code, code, reason.as_str()), (2, 2, "tools-not-off"));
    assert!(message.contains("omp still offers tools: bash"), "{message}");
    assert_eq!(ran.stdout, "");
    assert!(!out.exists());
    w.no_prompt_was_sent();
    assert!(w.bin.records().is_empty(), "claude was not tried for --cli=omp");
}

#[test]
fn an_explicit_omp_resolves_the_default_model_and_without_one_is_exit_1_with_the_message_and_nothing_sent() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.omp_defaults_to(&w.good);
    let out = w.target();
    let ran = w.generate(&out, &["--cli=omp"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!((written(&out)["meta"]["cli"].as_str(), written(&out)["meta"]["model"].as_str()), (Some("omp"), Some(DEFAULT_RAN)));

    for scenario in [
        OmpScenario { default_model: DefaultModel::Unset, ..OmpScenario::default() },
        OmpScenario { default_model: DefaultModel::Set("sonnet"), ..OmpScenario::default() },
        OmpScenario { default_model: DefaultModel::Set("anthropic/claude-x:turbo"), ..OmpScenario::default() },
    ] {
        let w = world(Claude::Fake, OmpBin::Fake);
        w.claude_says(answers(&[&w.good]));
        w.bin.set_omp(&OmpScenario { calls: omp_answers(&[&w.good]), ..scenario });
        let out = w.target();
        let ran = w.generate(&out, &["--cli=omp"]);
        let (code, reason, message) = error_of(&ran);
        assert_eq!((ran.code, code, reason.as_str()), (1, 1, "usage"), "{message}");
        assert!(message.contains("omp has no ") && message.ends_with("Choose a model in Settings or pass --model."), "{message}");
        assert!(!out.exists() && ran.stdout.is_empty());
        w.no_prompt_was_sent();
        assert!(w.bin.records().is_empty(), "claude was not tried");
    }
}

// ---- the shape of the model setting ----

#[test]
fn an_explicit_cli_with_a_model_of_the_other_kind_is_exit_1_and_starts_nothing_and_a_model_of_its_own_kind_goes_through() {
    let w = world(Claude::Fake, OmpBin::Fake);
    w.omp_says(omp_answers(&[&w.good]));
    w.claude_says(answers(&[&w.good]));
    for (args, wanted) in [
        (vec!["--cli=omp", "--model=sonnet"], "Claude model name"),
        (vec!["--cli=omp", "--model=claude-opus-4-5"], "provider/name"),
        (vec!["--cli=claude", "--model=anthropic/claude-sonnet-5-5"], "model for omp"),
        (vec!["--cli=omp", "--model=anthropic/--x"], "provider/name"),
        (vec!["--cli=omp", "--model=-x"], "not a model name"),
        (vec!["--cli=bogus"], "auto, claude or omp"),
        (vec!["--cli="], "auto, claude or omp"),
        (vec!["--cli"], "needs a value"),
    ] {
        let out = w.target();
        let ran = w.generate(&out, &args);
        let (code, reason, message) = error_of(&ran);
        assert_eq!((ran.code, code, reason.as_str()), (1, 1, "usage"), "{args:?}: {}", ran.stderr);
        assert!(message.contains(wanted), "{args:?}: {message}");
        assert!(!out.exists(), "{args:?}");
        assert_eq!(ran.stdout, "");
    }
    assert!(w.bin.records().is_empty() && w.bin.omp_records().is_empty(), "no CLI was started for any of them");

    // Each CLI takes its own kind of name.
    let out = w.target();
    assert_eq!(w.generate(&out, &["--cli=claude", "--model=sonnet"]).code, 0);
    assert!(w.bin.prints()[0].argv.iter().any(|a| a == "--model=sonnet"));
    let out = w.target();
    assert_eq!(w.generate(&out, &["--cli=claude"]).code, 0);
    assert!(!has_model_arg(&w.bin.prints()[1].argv), "claude with no model uses its own default");
}

// ---- what is recorded ----

#[test]
fn meta_cli_is_omp_in_the_file_round_trips_and_older_files_still_load() {
    let w = world(Claude::None, OmpBin::Fake);
    w.omp_says(omp_answers(&[&w.good]));
    let out = w.target();
    let ran = w.generate(&out, &["--cli=omp", &format!("--model={MODEL}")]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let text = fs::read_to_string(&out).expect("file");
    let file: Walkthrough = serde_json::from_str(&text).expect("a walkthrough");
    assert_eq!((file.meta.cli, file.meta.model.as_deref()), (Cli::Omp, Some(MODEL)));
    assert_eq!(serde_json::to_value(&file).expect("json")["meta"]["cli"], "omp");
    assert_eq!(serde_json::from_str::<Walkthrough>(&serde_json::to_string(&file).expect("text")).expect("again"), file);

    // A file written before omp existed says claude, or none (a summary with no model text).
    for (old, want) in [("claude", Cli::Claude), ("none", Cli::None)] {
        let mut value: Value = serde_json::from_str(&text).expect("json");
        value["meta"]["cli"] = json!(old);
        assert_eq!(serde_json::from_value::<Walkthrough>(value).expect("an older file").meta.cli, want);
    }
    let mut value: Value = serde_json::from_str(&text).expect("json");
    value["meta"]["cli"] = json!("gemini");
    assert!(serde_json::from_value::<Walkthrough>(value).is_err(), "an unknown CLI is still rejected");
}

#[test]
fn a_summary_after_two_failed_checks_names_the_cli_whose_text_it_kept() {
    let w = world(Claude::None, OmpBin::Fake);
    w.omp_says(omp_answers(&[&w.bad, &w.bad]));
    let out = w.target();
    let ran = w.generate(&out, &["--cli=omp", &format!("--model={MODEL}")]);
    assert_eq!(ran.code, 4, "{}", ran.stderr);
    let file = written(&out);
    assert_eq!((file["kind"].as_str(), file["meta"]["cli"].as_str(), file["meta"]["model"].as_str(), file["meta"]["attempts"].as_u64()), (Some("summary"), Some("omp"), Some(MODEL), Some(2)));
    assert_eq!((result_of(&ran)["cli"].as_str(), result_of(&ran)["model"].as_str()), (Some("omp"), Some(MODEL)), "the result names who ran as well");
}

#[test]
fn the_call_event_says_which_cli_and_model_run() {
    let w = world(Claude::None, OmpBin::Fake);
    w.omp_says(omp_answers(&[&w.good]));
    let ran = w.generate(&w.target(), &["--cli=omp", &format!("--model={MODEL}")]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let call = Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "call").expect("a call event");
    assert_eq!((call["detail"].as_str(), call["attempt"].as_u64()), (Some("omp (anthropic/claude-fake-1)"), Some(1)));

    // The user's own default, and the level it carries: the level is named, the model is not given a suffix.
    let w = world(Claude::None, OmpBin::Fake);
    w.bin.set_omp(&OmpScenario { default_model: DefaultModel::Set("anthropic/claude-fake-default:medium"), calls: omp_answers(&[&w.good]), ..OmpScenario::default() });
    let out = w.target();
    let ran = w.generate(&out, &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let call = Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "call").expect("a call event");
    assert_eq!(call["detail"], "omp (anthropic/claude-fake-default, medium thinking)");
    assert!(w.bin.omp_prints()[0].argv.iter().any(|a| a == "--thinking=medium"));
    assert!(w.bin.omp_prints()[0].argv.iter().any(|a| a == "--model=anthropic/claude-fake-default"), "{:?}", w.bin.omp_prints()[0].argv);

    let w = world(Claude::Fake, OmpBin::None);
    w.claude_says(answers(&[&w.good]));
    let ran = w.generate(&w.target(), &[]);
    let call = Ran::json_lines(&ran.stderr).into_iter().find(|l| l["phase"] == "call").expect("a call event");
    assert_eq!(call["detail"], "claude (default model)");
}
