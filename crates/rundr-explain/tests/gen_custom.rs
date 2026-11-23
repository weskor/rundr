//! Custom providers: the providers the user defined in their own omp configuration (`models.yml`), whose credential is the user's own arrangement.
//! Against the fake `omp`: what counts as custom (decided from the configuration file's provider ids), the kinds the catalogue shows, the order of
//! `Auto`, the refusal of a built-in provider with no OAuth login, the scratch agent directory and the environment of a custom run, the probe and the
//! per-run checks, the redaction of what a failing run says, and the `explain_env` names.
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use common::fake::*;
use common::fixtures::*;
use common::temp_dir;
use rundr_explain::generator::catalogue::{CatalogueOptions, ProviderKind, catalogue};
use rundr_explain::generator::custom::defined_providers;
use rundr_explain::generator::env::{HELPER_VARS, is_env_name, is_reserved, omp_custom_env};
use rundr_explain::generator::llm::{Cancel, ModelAnswer, ModelCliError, Reason, redact_secrets};
use rundr_explain::model::ToolsOff;
use rundr_explain::generator::omp::{self, Access, PROBE_CACHE, PROBE_CACHE_CUSTOM, PlanOptions, PreflightOptions, Ready};
use serde_json::Value;

const SECRETS: [(&str, &str); 4] = [("ANTHROPIC_API_KEY", "sk-ant-secret-1"), ("OPENAI_API_KEY", "sk-secret-2"), ("AWS_SECRET_ACCESS_KEY", "secret-7"), ("GITHUB_TOKEN", "secret-8")];
const CUSTOM: &str = "fakecorp/claude-fake-9";
const FIX: &str = "Check the credential helper of provider fakecorp in your omp configuration; if it needs an environment variable, add its name to explain_env in Settings.";

/// A configuration with a full custom provider (`fakecorp`, a helper command for its key), and `openai` only overridden (a gateway and a key, no
/// models of its own), which is a built-in provider reached with a key and is not custom.
const MODELS_YML: &str = "# the user's own providers
providers:
  fakecorp:
    baseUrl: https://gateway.example.com
    api: anthropic-messages
    apiKey: \"!az account get-access-token --query accessToken -o tsv\"   # a helper
    models:
      - id: claude-fake-9
        name: Fake 9
  openai:
    baseUrl: https://openai-gateway.example.com/v1
    apiKey: SOME_VARIABLE
";

/// What `omp models --json` lists: `fakecorp` first, so a first-listed rule would pick it.
const MODELS: &str = r#"{"models":[
{"provider":"fakecorp","kind":"chat","id":"claude-fake-9","name":"Fake 9"},
{"provider":"anthropic","kind":"chat","id":"claude-fake-1","name":"Claude Fake 1"},
{"provider":"xai-oauth","kind":"chat","id":"grok-fake-1","name":"Grok Fake 1"},
{"provider":"openai","kind":"chat","id":"gpt-fake-1","name":"GPT Fake 1"}
]}"#;

fn secs(n: u64) -> std::time::Duration {
    std::time::Duration::from_secs(n)
}

/// A scenario in which `fakecorp` and `openai` have no OAuth login, `anthropic` and `xai-oauth` do, and the user's default is `default`.
fn scenario(default: DefaultModel, calls: Vec<Call>) -> OmpScenario {
    OmpScenario {
        models: ModelList::Text(MODELS.to_string()),
        accounts_for: vec![("fakecorp", "none"), ("openai", "none"), ("somethingelse", "none")],
        default_model: default,
        probes: vec![custom_stream("ok").call()],
        calls,
        ..OmpScenario::default()
    }
}

/// An answer that says it came from the custom provider.
fn custom_stream(text: &str) -> Stream {
    Stream::new(text).provider("fakecorp").model("claude-fake-9")
}

struct Setup {
    root: common::Temp,
    bin: Bin,
    data: PathBuf,
}

fn setup(scenario: OmpScenario) -> Setup {
    let root = temp_dir();
    let bin = make_bin_with(&root, Claude::None, OmpBin::Fake);
    bin.set_omp(&scenario);
    fs::write(bin.login_dir().join("models.yml"), MODELS_YML).expect("models.yml");
    let data = root.path.join("data");
    Setup { root, bin, data }
}

impl Setup {
    fn cancel() -> Cancel {
        Cancel::new()
    }

    fn preflight_in(&self, env: &[(String, String)], explain_env: &[String], model: Option<&str>, auto: bool) -> Result<Ready, ModelCliError> {
        omp::preflight(&PreflightOptions { model, auto, env, explain_env, home: &self.data, tmp: &self.bin.tmp(), cancel: &Setup::cancel() })
    }

    fn preflight(&self, model: Option<&str>) -> Result<Ready, ModelCliError> {
        self.preflight_in(&self.bin.env(&[]), &[], model, false)
    }

    fn call(&self, ready: &Ready, env: &[(String, String)]) -> Result<ModelAnswer, ModelCliError> {
        omp::call_model(ready, &omp::CallOptions { prompt: "THE DIFF", timeout: secs(20), env, cancel: &Setup::cancel(), tmp: &self.bin.tmp() })
    }

    fn plan(&self, model: Option<&str>, auto: bool) -> Result<omp::Chosen, ModelCliError> {
        omp::plan(&PlanOptions { model, auto, env: &self.bin.env(&[]), tmp: &self.bin.tmp(), cancel: &Setup::cancel() })
    }
}

/// `path` with `.` and `..` resolved, without looking at the disk (omp joins `PI_CONFIG_DIR` to `HOME` the same way).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn names(lines: &[String]) -> Vec<String> {
    let mut names: Vec<String> = lines.iter().map(|l| l.split(" -> ").next().unwrap_or("").to_string()).collect();
    names.sort();
    names
}

// ---- what is custom: the configuration file's provider ids ----

#[test]
fn a_provider_is_custom_when_the_models_yml_defines_it_with_models_of_its_own_and_never_by_its_name() {
    let ids = |text: &str| defined_providers(text).expect("readable");
    assert_eq!(ids(MODELS_YML), ["fakecorp"], "openai is only overridden: a base URL and a key, no models");

    // The two ways a list is written, a dash at the key's indentation, comments, quotes, CRLF, and what is not a model list.
    let text = "providers:\r\n  'bol':\r\n    api: anthropic-messages\r\n    models:\r\n    - id: claude-sonnet-5\r\n    - id: x\r\n  \"vertex-qwen38-27b\":\r\n    models: [ {id: a} ]\r\n  empty:\r\n    models: []\r\n  none:\r\n    models:\r\n    apiKey: x\r\n  apple: ~\r\n";
    assert_eq!(ids(text), ["bol", "vertex-qwen38-27b"]);
    assert_eq!(ids("providers:\n  Upper_Case:\n    models:\n      - id: x\n  ok-1:\n    models:\n      - id: x\n"), ["ok-1"], "an id omp cannot be given as provider/name is no provider here");
    assert_eq!(ids("modelRoles:\n  default: x/y\n"), Vec::<String>::new(), "no providers key");
    assert_eq!(ids("---\nproviders:\n  # nothing yet\n"), Vec::<String>::new());
    assert_eq!(ids(r#"{"providers": {"a": {"models": [{"id": "m"}]}, "b": {"models": []}}}"#), ["a"], "JSON is read too");

    // What cannot be read says so, naming the construct and never a value.
    for (what, text, why) in [
        ("flow style", "providers: {a: {models: [x]}}\n", "block mapping"),
        ("an alias", "providers: *shared\n", "block mapping"),
        ("a provider in flow style", "providers:\n  a: {models: [x]}\n", "provider a"),
        ("a tab", "providers:\n\ta:\n", "tab"),
    ] {
        let error = defined_providers(text).expect_err(what);
        assert!(error.contains(why), "{what}: {error}");
        assert!(!error.contains("models: [x]"), "{what}: an error never quotes the file: {error}");
    }
}

#[test]
fn the_catalogue_says_oauth_custom_or_not_logged_in_for_each_provider_in_text_and_json() {
    let s = setup(scenario(DefaultModel::Set(CUSTOM), Vec::new()));
    let found = catalogue(&CatalogueOptions { env: &s.bin.env(&[]), tmp: &s.bin.tmp(), home: &s.data, cancel: &Setup::cancel() }).expect("catalogue");
    let omp = found.omp.as_ref().expect("omp");
    assert_eq!(
        omp.providers.iter().map(|p| (p.id.as_str(), p.kind)).collect::<Vec<_>>(),
        [("fakecorp", ProviderKind::Custom), ("anthropic", ProviderKind::Oauth), ("xai-oauth", ProviderKind::Oauth), ("openai", ProviderKind::NotLoggedIn)]
    );
    assert!(ProviderKind::Custom.usable() && ProviderKind::Oauth.usable() && !ProviderKind::NotLoggedIn.usable());
    let text = found.to_text(None);
    assert!(text.contains("provider fakecorp: custom provider from your omp configuration"), "{text}");
    assert!(text.contains("provider anthropic: logged in") && text.contains("provider openai: not logged in"), "{text}");
    let json = found.to_json();
    let kinds: Vec<&str> = json["omp"]["providers"].as_array().expect("providers").iter().map(|p| p["kind"].as_str().unwrap_or("")).collect();
    assert_eq!(kinds, ["custom", "oauth", "oauth", "not logged in"]);
    assert_eq!(json["omp"]["customProblem"], Value::Null);

    // A provider with an OAuth login is oauth even when the configuration defines it too: the login wins, as it does for the run.
    s.bin.set_omp(&OmpScenario { accounts_for: vec![("openai", "none")], ..scenario(DefaultModel::Set(CUSTOM), Vec::new()) });
    let found = catalogue(&CatalogueOptions { env: &s.bin.env(&[]), tmp: &s.bin.tmp(), home: &s.data, cancel: &Setup::cancel() }).expect("catalogue");
    assert_eq!(found.omp.expect("omp").provider("fakecorp").expect("fakecorp").kind, ProviderKind::Oauth);

    // A configuration that cannot be read defines no custom provider, and the catalogue says why instead of calling a provider "not logged in" silently.
    fs::write(s.bin.login_dir().join("models.yml"), "providers: {fakecorp: {models: [x]}}\n").expect("flow style");
    s.bin.set_omp(&scenario(DefaultModel::Set(CUSTOM), Vec::new()));
    let found = catalogue(&CatalogueOptions { env: &s.bin.env(&[]), tmp: &s.bin.tmp(), home: &s.data, cancel: &Setup::cancel() }).expect("catalogue");
    assert!(found.to_text(None).contains("custom providers: could not be told (models.yml: `providers` is not written as a block mapping)"), "{}", found.to_text(None));
    assert_eq!(found.omp.expect("omp").provider("fakecorp").expect("fakecorp").kind, ProviderKind::NotLoggedIn);
}

// ---- the order of Auto, the refusal of a built-in provider ----

#[test]
fn auto_picks_the_users_default_when_its_provider_is_custom() {
    let s = setup(scenario(DefaultModel::Set("fakecorp/claude-fake-9:medium"), Vec::new()));
    let chosen = s.plan(None, true).expect("plan");
    assert_eq!((chosen.model.as_str(), chosen.thinking.as_deref(), chosen.access, chosen.from_default), (CUSTOM, Some("medium"), Access::Custom, true));
    assert_eq!(chosen.note, None);
    let ready = s.preflight_in(&s.bin.env(&[]), &[], None, true).expect("preflight");
    assert_eq!((ready.model.as_str(), ready.access), (CUSTOM, Access::Custom));
    // The OAuth check is asked first (the login wins where there is one): `omp token fakecorp --list`.
    assert!(s.bin.omp_records().iter().any(|r| r.argv == ["token", "fakecorp", "--list"]));
}

#[test]
fn a_custom_provider_that_is_not_the_default_is_not_picked_by_auto_but_works_when_it_is_named() {
    // The default (anthropic) has no login here, so Auto goes to the first provider omp lists that has an OAuth login: not the custom one, listed before it.
    let s = setup(OmpScenario { accounts_for: vec![("fakecorp", "none"), ("openai", "none"), ("anthropic", "none")], ..scenario(DefaultModel::Set("anthropic/claude-fake-1"), Vec::new()) });
    let chosen = s.plan(None, true).expect("plan");
    assert_eq!((chosen.model.as_str(), chosen.access), ("xai-oauth/grok-fake-1", Access::Oauth));
    assert!(chosen.note.as_deref().is_some_and(|n| n.contains("xai-oauth/grok-fake-1")), "{:?}", chosen.note);

    // Named, it is used, in Auto and without.
    for auto in [true, false] {
        let chosen = s.plan(Some(CUSTOM), auto).expect("named");
        assert_eq!((chosen.model.as_str(), chosen.access, chosen.from_default), (CUSTOM, Access::Custom, false));
    }
    let ready = s.preflight(Some(CUSTOM)).expect("preflight");
    assert_eq!(ready.access, Access::Custom);
}

#[test]
fn a_builtin_provider_with_no_oauth_login_is_still_refused_even_beside_custom_providers_and_an_overridden_key() {
    let s = setup(scenario(DefaultModel::Set(CUSTOM), omp_answers(&["x"])));
    for model in ["openai/gpt-fake-1", "somethingelse/model-1"] {
        let error = s.plan(Some(model), false).expect_err(model);
        assert_eq!(error.reason, Reason::NotSubscription, "{model}");
        let provider = model.split('/').next().expect("provider");
        assert!(error.explain().contains(&format!("omp has no OAuth login for provider {provider}")), "{}", error.explain());
        assert!(error.explain().contains(&format!("omp login {provider}")), "{}", error.explain());
        let error = s.preflight(Some(model)).expect_err(model);
        assert_eq!(error.reason, Reason::NotSubscription);
    }
    assert!(s.bin.omp_prints().is_empty() && !s.bin.omp_kinds().iter().any(|k| k == "probe"), "nothing was asked of it, not even the probe");
    assert!(!s.bin.omp_records().iter().any(|r| r.argv.iter().any(|a| a == "--api-key")));
}

// ---- the scratch directory and the environment of a custom run ----

#[test]
fn the_scratch_agent_directory_of_a_custom_run_holds_the_db_links_the_provider_configuration_and_the_overlay_and_nothing_else() {
    let s = setup(scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("the answer").call()]));
    let ready = s.preflight(Some(CUSTOM)).expect("preflight");
    s.call(&ready, &s.bin.env(&[])).expect("answer");
    for record in s.bin.omp_records().iter().filter(|r| r.kind == "probe" || r.kind == "print") {
        assert_eq!(
            names(&record.agent),
            ["agent.db", "models.db", "models.db-wal", "models.yml", "overlay.yml"],
            "{}: only the login, the catalogue, the provider configuration and the overlay; never mcp.json, config.yml, extensions or sessions",
            record.kind
        );
        let linked = record.agent.iter().find(|l| l.starts_with("models.yml -> ")).expect("models.yml is a link");
        assert_eq!(linked, &format!("models.yml -> {}", s.bin.login_dir().join("models.yml").display()), "a link to the user's own file, not a copy");
        assert!(record.overlay.contains("autoqa: false"), "the overlay of every run");
    }
    assert!(s.bin.left_in_tmp().is_empty(), "{:?}", s.bin.left_in_tmp());
    assert_eq!(fs::read_to_string(s.bin.login_dir().join("models.yml")).expect("untouched"), MODELS_YML);

    // models.yaml is linked where there is no models.yml, and the run is the same.
    fs::rename(s.bin.login_dir().join("models.yml"), s.bin.login_dir().join("models.yaml")).expect("rename");
    fs::remove_file(s.data.join(PROBE_CACHE_CUSTOM)).expect("forget the probe");
    s.bin.set_omp(&scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("the answer").call()]));
    let ready = s.preflight(Some(CUSTOM)).expect("preflight");
    s.call(&ready, &s.bin.env(&[])).expect("answer");
    let last = s.bin.omp_prints().pop().expect("a print");
    assert_eq!(names(&last.agent), ["agent.db", "models.db", "models.db-wal", "models.yaml", "overlay.yml"]);
}

#[test]
fn a_custom_run_has_the_real_home_the_helper_variables_when_present_the_explain_env_names_and_no_api_key() {
    let s = setup(scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("the answer").call()]));
    let mut extra: Vec<(&str, &str)> = SECRETS.to_vec();
    extra.extend([
        ("AZURE_CONFIG_DIR", "/somewhere/azure"),
        ("AZURE_TENANT_ID", "tenant-1"),
        ("AWS_PROFILE", "work"),
        ("AWS_REGION", "eu-west-1"),
        ("KUBECONFIG", "/somewhere/kube"),
        ("SSH_AUTH_SOCK", "/somewhere/agent.sock"),
        ("AZURE_CLIENT_SECRET", "must-not-pass"),
        ("AWS_ACCESS_KEY_ID", "must-not-pass"),
        ("GOOGLE_APPLICATION_CREDENTIALS", "must-not-pass"),
        ("MY_HELPER_VAR", "named-1"),
        ("MY_TOKEN_VAR", "named-secret-looking"),
        ("UNNAMED_VAR", "must-not-pass"),
        ("XDG_DATA_HOME", "/somewhere/xdg"),
    ]);
    let env = s.bin.env(&extra);
    let named = ["MY_HELPER_VAR".to_string(), "MY_TOKEN_VAR".to_string(), "HOME".to_string(), "PI_CODING_AGENT_DIR".to_string(), "not a name".to_string()];
    let ready = s.preflight_in(&env, &named, Some(CUSTOM), false).expect("preflight");
    s.call(&ready, &env).expect("answer");
    let home = s.bin.dir.display().to_string();
    for record in s.bin.omp_records().iter().filter(|r| r.kind == "probe" || r.kind == "print") {
        let e: &BTreeMap<String, String> = &record.env;
        let scratch = record.cwd.parent().expect("the scratch directory");
        assert_eq!(e.get("HOME"), Some(&home), "{}: the user's own HOME, not the scratch directory", record.kind);
        assert_eq!(e.get("PATH"), Some(&home), "the parent's PATH");
        assert_eq!(e.get("PI_CODING_AGENT_DIR").map(PathBuf::from), Some(scratch.join("agent")));
        // omp's config root is moved into the scratch directory, so its logs and state never reach the real ~/.omp.
        let config = lexical(&Path::new(&home).join(e.get("PI_CONFIG_DIR").expect("PI_CONFIG_DIR")));
        assert_eq!(config, scratch.join("cfg"), "{}", record.kind);
        for (name, value) in [("AZURE_CONFIG_DIR", "/somewhere/azure"), ("AZURE_TENANT_ID", "tenant-1"), ("AWS_PROFILE", "work"), ("AWS_REGION", "eu-west-1"), ("KUBECONFIG", "/somewhere/kube"), ("SSH_AUTH_SOCK", "/somewhere/agent.sock")] {
            assert_eq!(e.get(name).map(String::as_str), Some(value), "{name} is passed when the parent has it");
        }
        assert!(!e.contains_key("AZURE_CLIENT_ID") && !e.contains_key("CLOUDSDK_CONFIG"), "and only then");
        assert_eq!(e.get("MY_HELPER_VAR").map(String::as_str), Some("named-1"), "a name in explain_env");
        assert_eq!(e.get("MY_TOKEN_VAR").map(String::as_str), Some("named-secret-looking"), "even one the denylist would drop: the user named it");
        for (name, _) in SECRETS {
            assert!(!e.contains_key(name), "{name}");
        }
        for name in ["AZURE_CLIENT_SECRET", "AWS_ACCESS_KEY_ID", "GOOGLE_APPLICATION_CREDENTIALS", "UNNAMED_VAR", "XDG_DATA_HOME"] {
            assert!(!e.contains_key(name), "{name}");
        }
        assert!(!record.argv.iter().any(|a| a == "--api-key"));
    }

    // A HOME that is not where the scratch directories are: omp's config root is a path that climbs out of HOME (it joins the two).
    let elsewhere = s.root.path.join("elsewhere-home");
    fs::create_dir(&elsewhere).expect("home");
    let mut env: Vec<(String, String)> = s.bin.env(&[]).into_iter().filter(|(k, _)| k != "HOME").collect();
    env.push(("HOME".into(), elsewhere.display().to_string()));
    env.push(("PI_CODING_AGENT_DIR".into(), s.bin.login_dir().display().to_string()));
    let ready = s.preflight_in(&env, &[], Some(CUSTOM), false).expect("preflight");
    s.bin.set_omp(&scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("again").call()]));
    s.call(&ready, &env).expect("answer");
    let last = s.bin.omp_prints().pop().expect("a print");
    let scratch = last.cwd.parent().expect("the scratch directory");
    assert_eq!(last.env.get("HOME").map(PathBuf::from), Some(elsewhere.clone()));
    let rel = last.env.get("PI_CONFIG_DIR").expect("PI_CONFIG_DIR");
    assert!(rel.starts_with("../"), "{rel}");
    assert_eq!(lexical(&elsewhere.join(rel)), scratch.join("cfg"));

    // An OAuth run is what it was: HOME is the scratch directory, and none of the extra variables reach it.
    let oauth = setup(OmpScenario { calls: vec![Stream::new("the answer").call()], ..OmpScenario::default() });
    let env = oauth.bin.env(&extra);
    let ready = oauth.preflight_in(&env, &named, Some("anthropic/claude-fake-1"), false).expect("preflight");
    assert_eq!(ready.access, Access::Oauth);
    oauth.call(&ready, &env).expect("answer");
    for record in oauth.bin.omp_records().iter().filter(|r| r.kind == "probe" || r.kind == "print") {
        let scratch = record.cwd.parent().expect("the scratch directory");
        assert_eq!(record.env.get("HOME").map(PathBuf::from), Some(scratch.join("home")));
        assert!(!record.env.contains_key("PI_CONFIG_DIR") && !record.env.contains_key("PI_NATIVES_DIR"), "no config root of its own");
        for name in ["AZURE_CONFIG_DIR", "AZURE_TENANT_ID", "AWS_PROFILE", "KUBECONFIG", "SSH_AUTH_SOCK", "MY_HELPER_VAR", "MY_TOKEN_VAR", "UNNAMED_VAR"] {
            assert!(!record.env.contains_key(name), "{name}");
        }
        assert_eq!(names(&record.agent), ["agent.db", "models.db", "models.db-wal", "overlay.yml"], "no provider configuration for an OAuth run");
    }
}

#[test]
fn the_environment_of_a_custom_run_is_pure_and_keeps_what_the_generator_decides() {
    let parent: Vec<(String, String)> = [
        ("HOME", "/home/u"),
        ("PATH", "/bin"),
        ("AZURE_CONFIG_DIR", "/home/u/.azure-work"),
        ("AZURE_CLIENT_SECRET", "x"),
        ("ANTHROPIC_API_KEY", "x"),
        ("PI_CODING_AGENT_DIR", "/real/agent"),
        ("PI_CONFIG_DIR", "real"),
        ("EXTRA_ONE", "1"),
        ("MY_API_KEY", "named-key"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let env = omp_custom_env(&parent, Path::new("/scratch/agent"), "../../scratch/cfg", Path::new("/scratch/natives"), &["EXTRA_ONE".into(), "MY_API_KEY".into(), "PI_CODING_AGENT_DIR".into(), "HOME".into()]);
    let get = |name: &str| env.iter().filter(|(k, _)| k == name).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    assert_eq!(get("HOME"), ["/home/u"]);
    assert_eq!(get("PI_CODING_AGENT_DIR"), ["/scratch/agent"], "never the parent's, whatever explain_env says");
    assert_eq!(get("PI_CONFIG_DIR"), ["../../scratch/cfg"]);
    assert_eq!(get("PI_NATIVES_DIR"), ["/scratch/natives"]);
    assert_eq!((get("AZURE_CONFIG_DIR"), get("EXTRA_ONE"), get("MY_API_KEY")), (vec!["/home/u/.azure-work"], vec!["1"], vec!["named-key"]));
    assert!(get("AZURE_CLIENT_SECRET").is_empty() && get("ANTHROPIC_API_KEY").is_empty());

    assert_eq!(HELPER_VARS.len(), 12);
    for name in ["AZURE_CONFIG_DIR", "AZURE_TENANT_ID", "AZURE_CLIENT_ID", "AZURE_SUBSCRIPTION_ID", "AWS_PROFILE", "AWS_REGION", "AWS_CONFIG_FILE", "AWS_SHARED_CREDENTIALS_FILE", "CLOUDSDK_CONFIG", "GOOGLE_CLOUD_PROJECT", "KUBECONFIG", "SSH_AUTH_SOCK"] {
        assert!(HELPER_VARS.contains(&name), "{name}");
    }
    assert!(is_env_name("MY_VAR_1") && is_env_name("_x") && !is_env_name("1X") && !is_env_name("A-B") && !is_env_name("") && !is_env_name("A B"));
    assert!(is_reserved("HOME") && is_reserved("PI_CODING_AGENT_DIR") && is_reserved("OMP_PROFILE") && !is_reserved("AZURE_CONFIG_DIR"));
}

// ---- the probe, the checks of every run ----

#[test]
fn the_probe_and_the_per_run_tool_checks_apply_to_a_custom_provider_too() {
    // A probe whose request declared a tool: nothing of the repository is sent.
    let s = setup(OmpScenario { probes: vec![custom_stream("ok").declaring(&["bash"]).call()], ..scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("x").call()]) });
    let error = s.preflight(Some(CUSTOM)).expect_err("tools on");
    assert_eq!(error.reason, Reason::ToolsNotOff);
    assert!(error.explain().contains("bash"), "{}", error.explain());
    assert!(s.bin.omp_prints().is_empty(), "no prompt with repository data");
    assert!(!s.data.join(PROBE_CACHE_CUSTOM).exists(), "a failing probe is not remembered");

    // Every way a real run's events can fail the check discards the answer.
    for (what, stream, why) in [
        ("a declared tool", custom_stream("an answer").declaring(&["bash"]), "still offers tools"),
        ("a tool call", custom_stream("an answer").calling_a_tool(), "called a tool"),
        ("no requestControls", custom_stream("an answer").without_controls(), "did not say which tools"),
        ("another provider answered", Stream::new("an answer"), "answered through the provider"),
    ] {
        let s = setup(scenario(DefaultModel::Set(CUSTOM), vec![stream.call()]));
        let ready = s.preflight(Some(CUSTOM)).expect("the probe passes");
        let error = s.call(&ready, &s.bin.env(&[])).expect_err(what);
        assert!(error.explain().contains(why), "{what}: {}", error.explain());
        assert!(!error.explain().contains("omp login"), "{what}: a custom provider is never told to log in: {}", error.explain());
    }

    // A probe that reported the tools followed by a real run that does not: the answer is refused, and the fix is about omp, not about the configuration.
    let s = setup(scenario(DefaultModel::Set(CUSTOM), vec![custom_stream("an answer").without_controls().call()]));
    let ready = s.preflight(Some(CUSTOM)).expect("preflight");
    assert_eq!(ready.tools_off, ToolsOff::Reported);
    let text = s.call(&ready, &s.bin.env(&[])).expect_err("not reported").explain();
    assert!(text.contains("did not say which tools") && text.contains("omp update") && !text.contains("supportsMidConversationToolChanges"), "{text}");
}

#[test]
fn a_custom_probe_is_remembered_per_model_and_configuration_apart_from_the_oauth_probe() {
    let s = setup(scenario(DefaultModel::Set(CUSTOM), Vec::new()));
    let probes = |s: &Setup| s.bin.omp_kinds().iter().filter(|k| *k == "probe").count();
    s.preflight(Some(CUSTOM)).expect("first");
    assert_eq!(probes(&s), 1);
    assert!(!s.data.join(PROBE_CACHE).exists(), "the OAuth cache is not made by a custom run");
    let cache: Value = serde_json::from_slice(&fs::read(s.data.join(PROBE_CACHE_CUSTOM)).expect("custom cache")).expect("json");
    assert_eq!(cache["version"], "omp/19.1.0");
    assert_eq!(cache["runs"].as_array().map(Vec::len), Some(1));
    s.preflight(Some(CUSTOM)).expect("second");
    assert_eq!(probes(&s), 1, "remembered");

    // Another configuration (its size or time changed: the compat settings that decide what omp reports are in it) is another probe.
    fs::write(s.bin.login_dir().join("models.yml"), format!("{MODELS_YML}# changed\n")).expect("edit");
    s.preflight(Some(CUSTOM)).expect("third");
    assert_eq!(probes(&s), 2);

    // The OAuth probe is its own: an OAuth run neither reads nor writes the custom one.
    s.bin.set_omp(&OmpScenario { probes: vec![Stream::new("ok").call()], ..scenario(DefaultModel::Set(CUSTOM), Vec::new()) });
    s.preflight(Some("anthropic/claude-fake-1")).expect("oauth");
    assert_eq!(probes(&s), 3);
    assert!(s.data.join(PROBE_CACHE).exists());
    s.preflight(Some(CUSTOM)).expect("custom again");
    assert_eq!(probes(&s), 3, "the custom cache survived");
}

// ---- what a failing custom run says ----

const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
const BEARER: &str = "Zm9vYmFyLXRva2VuLXZhbHVl";
const SK: &str = "sk-ant-api03-ABCDEFGHIJKLMNOP";

fn secrets_in(text: &str) -> Vec<&'static str> {
    [JWT, "dozjgNryP4J3", BEARER, SK, "ABCDEFGHIJKLMNOP"].into_iter().filter(|secret| text.contains(secret)).collect()
}

#[test]
fn a_failing_custom_run_shows_omps_own_words_without_a_token_and_the_helper_fix_and_never_omp_login() {
    let said = format!("401 {{\"error\":\"invalid\"}} Authorization: Bearer {BEARER} and {JWT} and key {SK}");
    for (what, call) in [
        ("an error in the events", Call::Output { stdout: custom_stream("x").stopping("error", &said).with_error_event(&said).events(), stderr: String::new(), code: 1 }),
        ("stderr only", Call::Output { stdout: String::new(), stderr: format!("some noise\nerror: {said}\n"), code: 1 }),
        ("not events", Call::Output { stdout: format!("{said}\n"), stderr: String::new(), code: 0 }),
    ] {
        let s = setup(scenario(DefaultModel::Set(CUSTOM), vec![call.clone()]));
        let ready = s.preflight(Some(CUSTOM)).expect("preflight");
        let error = s.call(&ready, &s.bin.env(&[])).expect_err(what).tried_selector(Some(CUSTOM));
        let text = error.explain();
        assert!(secrets_in(&text).is_empty(), "{what}: {:?} in {text}", secrets_in(&text));
        assert!(secrets_in(&error.detail).is_empty() && secrets_in(&format!("{error:?}")).is_empty(), "{what}");
        assert!(text.contains("401") || what == "not events", "{what}: omp's own words stay: {text}");
        assert!(text.contains(FIX), "{what}: {text}");
        assert!(!text.contains("omp login") && !text.contains("subscription"), "{what}: {text}");
        assert!(text.contains("omp \u{b7} fakecorp/claude-fake-9"), "{what}: who was tried: {text}");

        // The same thing on the probe run.
        let s = setup(OmpScenario { probes: vec![call], ..scenario(DefaultModel::Set(CUSTOM), Vec::new()) });
        let text = s.preflight(Some(CUSTOM)).expect_err(what).explain();
        assert!(secrets_in(&text).is_empty() && text.contains(FIX) && text.contains("omp \u{b7} fakecorp/claude-fake-9"), "{what} (probe): {text}");
    }
}

#[test]
fn an_oauth_failure_is_unchanged_and_keeps_its_login_advice() {
    let s = setup(OmpScenario { calls: vec![Call::Output { stdout: String::new(), stderr: "error: 401 nope\n".into(), code: 1 }], ..OmpScenario::default() });
    let ready = s.preflight(Some("anthropic/claude-fake-1")).expect("preflight");
    let text = s.call(&ready, &s.bin.env(&[])).expect_err("failed").explain();
    assert!(text.contains("error: 401 nope") && !text.contains("explain_env"), "{text}");
}

#[test]
fn redaction_hides_tokens_and_keys_and_leaves_paths_names_and_plain_words() {
    let hidden = |text: &str| redact_secrets(text);
    assert_eq!(hidden(&format!("Authorization: Bearer {BEARER} done")), "Authorization: Bearer [redacted] done");
    assert_eq!(hidden("sent bearer abcdefgh1234"), "sent bearer [redacted]");
    assert_eq!(hidden(&format!("token {JWT}")), "token [redacted]");
    assert_eq!(hidden(&format!("{{\"access_token\":\"{BEARER}\",\"x\":1}}")), "{\"access_token\":\"[redacted]\",\"x\":1}");
    assert_eq!(hidden("x-api-key: abcd1234 y"), "x-api-key: [redacted] y");
    assert_eq!(hidden("password=hunter22 ok"), "password=[redacted] ok");
    assert_eq!(hidden(&format!("a {SK} b")), "a [redacted] b");
    assert_eq!(hidden("blob 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 end"), "blob [redacted] end");
    for plain in [
        "error: No API key found for fakecorp.",
        "/var/tmp/explain-mr-12345-18f2a3b4c5d6e7f8-0/agent/overlay.yml was not found",
        "omp exited with code 1 on the probe run. Couldn't connect to 127.0.0.1:18439 (connection refused).",
        "the answer stopped (error): 401 invalid token",
        "provider fakecorp/claude-sonnet-5-5 answered",
    ] {
        assert_eq!(hidden(plain), plain);
    }
    let both = format!("Authorization: Bearer {BEARER} {JWT} password=hunter22");
    assert_eq!(hidden(&hidden(&both)), hidden(&both), "idempotent: the error text is redacted again on its way out");
}

// ---- the command line: explain_env, a custom model end to end, nothing kept ----

struct World {
    repo: GenRepo,
    bin: Bin,
}

fn world(scenario: impl FnOnce(&str) -> OmpScenario) -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let good = good_answer(&diff).to_string();
    let bin = make_bin_with(&repo.work, Claude::None, OmpBin::Fake);
    bin.set_omp(&scenario(&good));
    fs::write(bin.login_dir().join("models.yml"), MODELS_YML).expect("models.yml");
    World { repo, bin }
}

impl World {
    fn generate(&self, extra_env: &[(&str, &str)], args: &[&str]) -> Ran {
        let home = self.repo.work.path.join("home");
        let mut pairs = vec![("RUNDR_HOME", home.to_str().expect("utf-8"))];
        pairs.extend_from_slice(extra_env);
        let change = format!("--change={}", self.repo.change_file().display());
        let out = format!("--out={}", self.repo.work.path.join("out").join("walkthrough.json").display());
        let mut all = vec!["generate", change.as_str(), out.as_str(), "--json"];
        all.extend_from_slice(args);
        let ran = run_cli(&all, self.bin.env(&pairs), &self.repo.work.path, Cancel::new());
        assert!(self.bin.left_in_tmp().is_empty(), "scratch directories were left behind: {:?}", self.bin.left_in_tmp());
        ran
    }

    fn out(&self) -> PathBuf {
        self.repo.work.path.join("out").join("walkthrough.json")
    }
}

#[test]
fn generate_with_a_custom_model_writes_a_walkthrough_says_omp_and_the_model_and_passes_the_named_variables() {
    let w = world(|good| scenario(DefaultModel::Set(CUSTOM), vec![custom_stream(good).call()]));
    let ran = w.generate(&[("MY_HELPER_VAR", "named-1"), ("AZURE_CONFIG_DIR", "/somewhere/azure"), ("ANTHROPIC_API_KEY", "sk-secret")], &["--model=fakecorp/claude-fake-9", "--explain-env=MY_HELPER_VAR, NOT_SET_HERE"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let file: Value = serde_json::from_slice(&fs::read(w.out()).expect("file")).expect("json");
    assert_eq!((file["kind"].as_str(), file["meta"]["cli"].as_str(), file["meta"]["model"].as_str()), (Some("walkthrough"), Some("omp"), Some(CUSTOM)));
    let print = w.bin.omp_prints().pop().expect("a print");
    assert_eq!(print.env.get("MY_HELPER_VAR").map(String::as_str), Some("named-1"));
    assert_eq!(print.env.get("AZURE_CONFIG_DIR").map(String::as_str), Some("/somewhere/azure"));
    assert!(!print.env.contains_key("ANTHROPIC_API_KEY") && !print.env.contains_key("NOT_SET_HERE"));
    assert_eq!(print.env.get("HOME"), Some(&w.bin.dir.display().to_string()));
    assert_eq!(result_status(&ran), "walkthrough");

    // The names are checked: an exact name, and not one the generator decides.
    for bad in ["--explain-env=A-B", "--explain-env=HOME", "--explain-env=PI_CODING_AGENT_DIR", "--explain-env=OMP_PROFILE"] {
        let ran = w.generate(&[], &["--model=fakecorp/claude-fake-9", bad]);
        assert_eq!(ran.code, 1, "{bad}");
        assert!(ran.last_error()["message"].as_str().unwrap_or("").contains("--explain-env takes exact variable names"), "{bad}: {}", ran.stderr);
    }
}

fn result_status(ran: &Ran) -> String {
    Ran::json_lines(&ran.stdout).into_iter().next().and_then(|l| l["status"].as_str().map(str::to_string)).unwrap_or_default()
}

#[test]
fn a_failing_custom_run_on_the_command_line_leaves_no_token_in_stdout_stderr_the_progress_or_any_file_it_wrote() {
    let said = format!("401 Authorization: Bearer {BEARER} {JWT} {SK}");
    let failing = Call::Output { stdout: String::new(), stderr: format!("error: {said}\n"), code: 1 };
    let w = world(|_| OmpScenario { calls: vec![failing.clone()], ..scenario(DefaultModel::Set(CUSTOM), Vec::new()) });
    let ran = w.generate(&[], &["--model=fakecorp/claude-fake-9"]);
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    for (what, text) in [("stdout", &ran.stdout), ("stderr", &ran.stderr)] {
        assert!(secrets_in(text).is_empty(), "{what}: {text}");
    }
    let message = ran.last_error()["message"].as_str().unwrap_or("").to_string();
    assert!(message.contains(FIX) && message.contains("401"), "{message}");
    assert!(!w.out().exists(), "a failure writes nothing");
    // Nothing the run wrote (its data folder, the output folder) holds a token; the fake's own records (they are the planted scenario) are not the run's.
    let mut files = Vec::new();
    let mut stack = vec![w.repo.work.path.join("home"), w.repo.work.path.join("out")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() { stack.push(path) } else { files.push(path) }
        }
    }
    for file in files {
        let text = String::from_utf8_lossy(&fs::read(&file).expect("read")).into_owned();
        assert!(secrets_in(&text).is_empty(), "{} holds a token", file.display());
    }
}
