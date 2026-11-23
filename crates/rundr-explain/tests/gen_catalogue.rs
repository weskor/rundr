//! What omp and claude offer (`generator::catalogue`, `rundr explain models`), and the choice a run makes from it: `Auto`'s candidates in order
//! (the user's omp default when its provider is logged in, else the first logged-in provider's default model, else claude), the plan the Walkthrough
//! card shows before a run, and the text of every failure: the CLI, the provider and the model that were tried, the precise reason and the fix.
//! Against the fake `omp` and the fake `claude`, which plant an account identity that must appear nowhere.
mod common;

use std::fs;

use common::fake::*;
use common::fixtures::*;
use common::*;
use rundr_explain::generator::catalogue::{Catalogue, CatalogueOptions, ProviderKind, catalogue, provider_default};
use rundr_explain::generator::llm::{Cancel, ModelCliError, Reason};
use rundr_explain::generator::omp::{self, PreflightOptions};
use rundr_explain::generator::{CliChoice, Plan, PlanOptions, plan};
use rundr_explain::model::Cli;

struct Setup {
    root: Temp,
    bin: Bin,
}

fn setup(claude: Claude, omp: OmpBin, scenario: OmpScenario) -> Setup {
    let root = temp_dir();
    let bin = make_bin_with(&root, claude, omp);
    if omp == OmpBin::Fake {
        bin.set_omp(&scenario);
    }
    Setup { root, bin }
}

impl Setup {
    fn catalogue(&self) -> Catalogue {
        catalogue(&CatalogueOptions { env: &self.bin.env(&[]), tmp: &self.bin.tmp(), home: &self.root.path.join("data"), cancel: &Cancel::new() }).expect("a catalogue")
    }

    fn plan(&self, cli: CliChoice, model: Option<&str>) -> Result<Plan, ModelCliError> {
        self.plan_in(&self.bin.env(&[]), cli, model)
    }

    fn plan_in(&self, env: &[(String, String)], cli: CliChoice, model: Option<&str>) -> Result<Plan, ModelCliError> {
        plan(&PlanOptions { cli, model, env, tmp: &self.bin.tmp(), cancel: &Cancel::new() })
    }

    fn preflight(&self, model: Option<&str>) -> Result<omp::Ready, ModelCliError> {
        let home = self.root.path.join("home");
        omp::preflight(&PreflightOptions { model, auto: false, env: &self.bin.env(&[]), explain_env: &[], home: &home, tmp: &self.bin.tmp(), cancel: &Cancel::new() })
    }
}

fn logged_out(providers: &[&'static str]) -> OmpScenario {
    OmpScenario { accounts_for: providers.iter().map(|p| (*p, "none")).collect(), ..OmpScenario::default() }
}

// ---- the catalogue ----

#[test]
fn every_provider_omp_lists_comes_with_its_login_its_chat_models_in_omps_order_and_the_default_marked() {
    let s = setup(Claude::Fake, OmpBin::Fake, logged_out(&["xai-oauth", "openai"]));
    let found = s.catalogue();
    let omp = found.omp.as_ref().expect("omp");
    assert_eq!(omp.version.as_deref(), Some("omp/19.1.0"));
    assert_eq!(omp.agent_dir, s.bin.login_dir());
    assert_eq!(omp.profile, None);
    assert_eq!(omp.providers.iter().map(|p| (p.id.as_str(), p.kind)).collect::<Vec<_>>(), [("anthropic", ProviderKind::Oauth), ("xai-oauth", ProviderKind::NotLoggedIn), ("openai", ProviderKind::NotLoggedIn)]);
    let anthropic = omp.provider("anthropic").expect("anthropic");
    assert_eq!(
        anthropic.models.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.default)).collect::<Vec<_>>(),
        [("anthropic/claude-fake-1", "Claude Fake 1", false), ("anthropic/claude-fake-default", "Claude Fake Default", true)],
        "the embedding model is dropped, the user's default is marked"
    );
    assert_eq!(omp.provider("xai-oauth").expect("xai").models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["xai-oauth/grok-fake-1"], "the image model is dropped");
    assert_eq!(omp.default.as_ref().map(|d| (d.model.as_str(), d.thinking.as_deref())), Some((FAKE_DEFAULT_MODEL, None)));
    assert!(omp.default_problem.is_none());
    assert!(found.claude.on_path && found.claude.ready.is_ok());
    assert!(s.bin.left_in_tmp().is_empty(), "{:?}", s.bin.left_in_tmp());
    let kinds = s.bin.omp_kinds();
    assert_eq!(kinds.iter().filter(|k| *k == "token").count(), 3, "one account list per provider: {kinds:?}");
    assert!(s.bin.omp_records().iter().filter(|r| r.kind == "models").all(|r| r.argv == ["models", "--json", "--no-extensions"]), "read only: nothing is refreshed");
}

#[test]
fn the_default_model_carries_its_thinking_level_and_one_that_is_not_listed_is_still_shown_as_the_default() {
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Set("anthropic/claude-fake-1:medium"), ..OmpScenario::default() });
    let found = s.catalogue();
    let omp = found.omp.as_ref().expect("omp");
    assert_eq!(omp.default.as_ref().map(|d| (d.model.as_str(), d.thinking.as_deref())), Some(("anthropic/claude-fake-1", Some("medium"))));
    assert!(omp.model("anthropic/claude-fake-1").expect("listed").default);

    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Set("anthropic/not-listed"), ..OmpScenario::default() });
    let found = s.catalogue();
    let omp = found.omp.as_ref().expect("omp");
    assert!(omp.default.is_some() && omp.providers.iter().flat_map(|p| &p.models).all(|m| !m.default), "a default that omp does not list marks no model");

    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Unset, ..OmpScenario::default() });
    let found = s.catalogue();
    let omp = found.omp.as_ref().expect("omp");
    assert!(omp.default.is_none() && omp.default_problem.as_deref() == Some("omp has no default model"), "{:?}", omp.default_problem);
}

#[test]
fn a_providers_default_is_the_users_default_when_it_is_on_that_provider_else_the_first_model_omp_lists() {
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario::default());
    let found = s.catalogue();
    let omp = found.omp.as_ref().expect("omp");
    assert_eq!(omp.provider_default("anthropic").map(|m| m.id.as_str()), Some("anthropic/claude-fake-default"), "the user's default, though it is not first");
    assert_eq!(omp.provider_default("xai-oauth").map(|m| m.id.as_str()), Some("xai-oauth/grok-fake-1"), "the first");
    assert_eq!(omp.provider_default("nobody"), None);
    let models = &omp.provider("anthropic").expect("anthropic").models;
    assert_eq!(provider_default(models, None).map(|m| m.id.as_str()), Some("anthropic/claude-fake-1"));
    assert_eq!(provider_default(models, Some("anthropic/elsewhere")).map(|m| m.id.as_str()), Some("anthropic/claude-fake-1"));
    assert_eq!(provider_default(&[], Some("a/b")), None);
}

#[test]
fn an_account_identity_is_never_in_the_result_its_json_its_text_the_cli_s_output_or_an_error() {
    let secrets = [FAKE_IDENTITY, "Someone's Organization", "example.com"];
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario::default());
    let found = s.catalogue();
    let everything = format!("{found:?}\n{}\n{}", found.to_json(), found.to_text(None));
    for secret in secrets {
        assert!(!everything.contains(secret), "{secret:?} leaked into the catalogue");
    }
    // The command line, plain and --json, and the stderr of a failing one.
    for args in [&["models"][..], &["models", "--json"][..]] {
        let ran = run_cli(args, s.bin.env(&[]), &s.root.path, Cancel::new());
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        for secret in secrets {
            assert!(!ran.stdout.contains(secret) && !ran.stderr.contains(secret), "{args:?}: {secret:?} leaked: {}{}", ran.stdout, ran.stderr);
        }
    }
    // Where the check fails, what is reported is why, not who: no account line is quoted by any error.
    let garbage = setup(Claude::None, OmpBin::Fake, OmpScenario { accounts: "garbage", ..OmpScenario::default() });
    let error = garbage.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no login");
    let ok = setup(Claude::Fake, OmpBin::Fake, OmpScenario::default());
    let ready = ok.preflight(Some("anthropic/claude-fake-1")).expect("ready");
    for text in [error.explain(), format!("{error:?}"), format!("{ready:?}")] {
        for secret in secrets {
            assert!(!text.contains(secret), "{secret:?} leaked: {text}");
        }
    }
}

#[test]
fn at_most_four_account_lists_are_asked_at_once_and_each_provider_is_asked_once() {
    let models: String = format!(
        "{{\"models\":[{}]}}",
        (1..=10).map(|i| format!("{{\"provider\":\"prov-{i}\",\"kind\":\"chat\",\"id\":\"m-{i}\",\"name\":\"M {i}\"}}")).collect::<Vec<_>>().join(",")
    );
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { models: ModelList::Text(models), slow_tokens: true, ..OmpScenario::default() });
    let found = s.catalogue();
    assert_eq!(found.omp.as_ref().expect("omp").providers.len(), 10);
    let most = s.bin.most_tokens_at_once();
    assert!((2..=4).contains(&most), "several at once, never more than four: {most}");
    assert_eq!(s.bin.omp_kinds().iter().filter(|k| *k == "token").count(), 10);
}

#[test]
fn omp_and_claude_are_reported_apart_and_a_cli_that_cannot_be_used_says_why() {
    // No omp, claude fine.
    let s = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
    let found = s.catalogue();
    let error = found.omp.as_ref().expect_err("no omp");
    assert_eq!((error.reason, error.cli), (Reason::NotFound, Cli::Omp));
    assert!(found.claude.on_path && found.claude.ready.is_ok());

    // omp fine, no claude.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario::default());
    let found = s.catalogue();
    assert!(found.omp.is_ok());
    assert!(!found.claude.on_path);
    let error = found.claude.ready.as_ref().expect_err("no claude");
    assert_eq!(error.reason, Reason::NotFound);
    assert!(error.explain().contains("claude") && error.explain().contains("Install Claude Code"), "{}", error.explain());

    // claude with an API key.
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario::default());
    s.bin.set(&Scenario { auth: "api-key", ..Scenario::default() });
    let found = s.catalogue();
    assert!(found.claude.on_path);
    let error = found.claude.ready.as_ref().expect_err("api key");
    assert_eq!(error.reason, Reason::NotSubscription);
    assert!(error.explain().contains("api_key") && error.explain().contains("claude login"), "{}", error.explain());
    let text = found.to_text(None);
    assert!(text.contains("claude: on PATH, cannot be used") && text.contains("api_key"), "{text}");

    // The list that cannot be read, a login file that is not there.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { models: ModelList::Fails, ..OmpScenario::default() });
    assert_eq!(s.catalogue().omp.expect_err("no list").reason, Reason::Exit);
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { models: ModelList::Text("not json".to_string()), ..OmpScenario::default() });
    assert_eq!(s.catalogue().omp.expect_err("not json").reason, Reason::Envelope);
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario::default());
    fs::remove_file(s.bin.login_dir().join("agent.db")).expect("remove the login");
    let error = s.catalogue().omp.expect_err("no login file");
    assert!(error.detail.contains(&s.bin.login_dir().display().to_string()) && error.detail.contains("agent.db"), "the folder that was looked in is named: {}", error.detail);
}

#[test]
fn a_cancel_is_an_error_of_the_catalogue_and_nothing_is_left_behind() {
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario::default());
    let cancel = Cancel::new();
    cancel.cancel();
    let error = catalogue(&CatalogueOptions { env: &s.bin.env(&[]), tmp: &s.bin.tmp(), home: &s.root.path.join("data"), cancel: &cancel }).expect_err("cancelled");
    assert_eq!(error.reason, Reason::Cancelled);
    assert!(s.bin.left_in_tmp().is_empty());
}

// ---- the command line ----

#[test]
fn the_models_command_prints_providers_logins_models_the_default_and_claude_and_its_json_says_the_same() {
    let s = setup(Claude::Fake, OmpBin::Fake, logged_out(&["openai"]));
    let ran = run_cli(&["models"], s.bin.env(&[]), &s.root.path, Cancel::new());
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    for line in [
        "omp: omp/19.1.0",
        "your default model: anthropic/claude-fake-default",
        "provider anthropic: logged in",
        "provider openai: not logged in",
        "anthropic/claude-fake-default  (Claude Fake Default)  <- your default",
        "claude: on PATH, logged in with a subscription, ready",
    ] {
        assert!(ran.stdout.contains(line), "{line:?} in\n{}", ran.stdout);
    }
    assert!(!ran.stdout.contains("embed-fake-1"));
    let json = run_cli(&["models", "--json"], s.bin.env(&[]), &s.root.path, Cancel::new());
    let value: serde_json::Value = serde_json::from_str(json.stdout.trim()).expect("one JSON object");
    assert_eq!(value["omp"]["providers"][0]["id"], "anthropic");
    assert_eq!(value["omp"]["providers"][0]["kind"], "oauth");
    assert_eq!(value["omp"]["providers"][2]["kind"], "not logged in");
    assert_eq!(value["omp"]["default"]["model"], FAKE_DEFAULT_MODEL);
    assert_eq!(value["omp"]["providers"][0]["models"][1]["default"], true);
    assert_eq!(value["claude"]["ready"], true);
    let bad = run_cli(&["models", "--bogus"], s.bin.env(&[]), &s.root.path, Cancel::new());
    assert_eq!(bad.code, 1);

    // Where omp is missing the command still exits 0 and says why, and claude's state is there.
    let none = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
    let ran = run_cli(&["models"], none.bin.env(&[]), &none.root.path, Cancel::new());
    assert_eq!(ran.code, 0);
    assert!(ran.stdout.contains("omp: cannot be used") && ran.stdout.contains("`omp` is not on PATH") && ran.stdout.contains("claude: on PATH"), "{}", ran.stdout);
}

// ---- Auto's order, and the plan the card shows ----

#[test]
fn auto_takes_the_users_default_when_its_provider_is_logged_in_and_says_so_with_its_thinking_level() {
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Set("anthropic/claude-fake-1:medium"), ..OmpScenario::default() });
    let planned = s.plan(CliChoice::Auto, None).expect("a plan");
    assert_eq!((planned.cli, planned.model.as_deref(), planned.thinking.as_deref(), planned.auto), (Cli::Omp, Some("anthropic/claude-fake-1"), Some("medium"), true));
    assert!(planned.notes.is_empty());
    assert_eq!(planned.label(), "Auto: omp \u{b7} anthropic/claude-fake-1 (medium thinking)");
    assert!(s.bin.omp_prints().is_empty() && s.bin.prints().is_empty() && !s.bin.omp_kinds().iter().any(|k| k == "probe" || k == "help" || k == "version"), "a plan calls no model: {:?}", s.bin.omp_kinds());
    assert!(s.bin.left_in_tmp().is_empty());
}

#[test]
fn auto_goes_on_with_the_first_logged_in_provider_and_its_first_model_when_the_default_s_provider_has_no_login() {
    let s = setup(Claude::Fake, OmpBin::Fake, logged_out(&["anthropic"]));
    let planned = s.plan(CliChoice::Auto, None).expect("a plan");
    assert_eq!((planned.cli, planned.model.as_deref()), (Cli::Omp, Some("xai-oauth/grok-fake-1")));
    assert_eq!(planned.notes.len(), 1, "{:?}", planned.notes);
    assert!(planned.notes[0].contains("omp has no OAuth login for provider anthropic") && planned.notes[0].contains("xai-oauth/grok-fake-1 was used instead"), "{:?}", planned.notes);
    assert_eq!(planned.label(), "Auto: omp \u{b7} xai-oauth/grok-fake-1");

    // Catalogue order decides between two logged-in providers, and a provider with no login is passed over.
    let s = setup(Claude::Fake, OmpBin::Fake, logged_out(&["anthropic", "xai-oauth"]));
    assert_eq!(s.plan(CliChoice::Auto, None).expect("a plan").model.as_deref(), Some("openai/gpt-fake-1"));

    // No default at all: the first logged-in provider, with its first model.
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Unset, ..OmpScenario::default() });
    let planned = s.plan(CliChoice::Auto, None).expect("a plan");
    assert_eq!(planned.model.as_deref(), Some("anthropic/claude-fake-1"));
    assert!(planned.notes[0].contains("omp has no default model"), "{:?}", planned.notes);
}

#[test]
fn auto_takes_claude_when_no_omp_provider_has_a_login_or_omp_is_missing_and_keeps_the_reason_in_a_note() {
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() });
    let planned = s.plan(CliChoice::Auto, None).expect("a plan");
    assert_eq!((planned.cli, planned.model.as_deref()), (Cli::Claude, None));
    assert_eq!(planned.label(), "Auto: claude \u{b7} Anthropic \u{b7} its default model");
    assert_eq!(planned.notes.len(), 1);
    assert!(planned.notes[0].starts_with("omp could not be used, so claude was used instead: omp \u{b7} anthropic/claude-fake-default:"), "{:?}", planned.notes);
    assert!(planned.notes[0].contains("no other provider omp lists has one either (the providers it lists: anthropic, xai-oauth, openai)"), "{:?}", planned.notes);

    let s = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
    let planned = s.plan(CliChoice::Auto, None).expect("a plan");
    assert_eq!((planned.cli, planned.notes.len()), (Cli::Claude, 0), "an omp that is not installed is no news");
    assert_eq!(s.plan(CliChoice::Auto, Some("sonnet")).expect("claude").label(), "Auto: claude \u{b7} Anthropic \u{b7} sonnet");
}

#[test]
fn an_explicit_choice_is_never_widened_and_names_what_was_asked() {
    let s = setup(Claude::Fake, OmpBin::Fake, logged_out(&["anthropic"]));
    // omp with no model uses the default or fails: it does not wander to another provider.
    let error = s.plan(CliChoice::Omp, None).expect_err("the default's provider has no login");
    assert_eq!((error.reason, error.provider.as_deref(), error.model.as_deref()), (Reason::NotSubscription, Some("anthropic"), Some(FAKE_DEFAULT_MODEL)));
    // omp with a model: exactly that model, labelled as omp says it.
    let planned = s.plan(CliChoice::Omp, Some("xai-oauth/grok-fake-1")).expect("a plan");
    assert_eq!((planned.auto, planned.label().as_str()), (false, "omp \u{b7} xai-oauth/grok-fake-1"));
    let planned = s.plan(CliChoice::Claude, Some("opus")).expect("a plan");
    assert_eq!(planned.label(), "claude \u{b7} Anthropic \u{b7} opus");
    // The shape of the setting is checked before anything runs.
    assert_eq!(s.plan(CliChoice::Omp, Some("sonnet")).expect_err("not omp's").reason, Reason::NoModel);
    assert_eq!(s.plan(CliChoice::Claude, Some("a/b")).expect_err("not claude's").reason, Reason::NoModel);
}

#[test]
fn an_unreadable_list_leaves_auto_with_the_defaults_own_failure() {
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { models: ModelList::Fails, accounts: "none", ..OmpScenario::default() });
    let error = s.plan(CliChoice::Auto, None).expect_err("nothing works");
    assert!(error.explain().contains("anthropic/claude-fake-default") && error.explain().contains("omp login anthropic"), "{}", error.explain());
}

// ---- every error says who was tried, why, and what to do ----

fn says_everything(error: &ModelCliError, cli: &str, provider: &str, model: &str, reason: &str, fix: &str) {
    let text = error.explain();
    for (what, needle) in [("the CLI", cli), ("the provider", provider), ("the model", model), ("the reason", reason), ("the fix", fix)] {
        assert!(text.contains(needle), "{what} {needle:?} is missing from: {text}");
    }
    assert!(!fix.is_empty() && error.fix_text().contains(fix) && text.ends_with('.'), "the fix is the last sentence: {text}");
    assert_eq!(error.to_string(), text, "Display says all of it");
}

#[test]
fn omp_not_on_path_says_what_was_tried_and_how_to_get_it() {
    let s = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
    let error = s.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no omp");
    says_everything(&error, "omp", "anthropic", "anthropic/claude-fake-1", "`omp` is not on PATH", "Install oh-my-pi");
    assert!(error.explain().contains("Dock or Finder"), "the usual cause on a Mac is named: {}", error.explain());
}

#[test]
fn no_oauth_login_names_the_provider_the_model_the_folder_looked_in_and_the_login_command() {
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() });
    let error = s.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no login");
    says_everything(&error, "omp", "provider anthropic", "anthropic/claude-fake-1", "no OAuth login for provider anthropic", "Run `omp login anthropic`");
    let place = format!("the agent directory {} (the default profile)", s.bin.login_dir().display());
    assert!(error.explain().contains(&place), "{}", error.explain());
    assert!(error.explain().contains("not an API key"), "{}", error.explain());

    // A profile is named too.
    let profile = login_in_profile(&s.bin, "work");
    let env = s.bin.env(&[("PI_PROFILE", "work")]);
    let error = s.plan_in(&env, CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no login");
    assert!(error.explain().contains(&format!("the agent directory {} (profile work)", profile.display())), "{}", error.explain());

    // The default model's provider, when no model was named: the default is the model that was tried.
    let error = s.plan(CliChoice::Omp, None).expect_err("no login");
    says_everything(&error, "omp", "provider anthropic", FAKE_DEFAULT_MODEL, "no OAuth login for provider anthropic", "omp login anthropic");
}

fn login_in_profile(bin: &Bin, name: &str) -> std::path::PathBuf {
    let dir = bin.dir.join(".omp").join("profiles").join(name).join("agent");
    fs::create_dir_all(&dir).expect("profile dir");
    fs::write(dir.join("agent.db"), "the profile's login").expect("agent.db");
    dir
}

#[test]
fn a_login_that_is_not_in_agent_db_says_exactly_that_for_a_broker_and_for_xdg_data_home_and_never_just_not_logged_in() {
    // An auth broker named in omp's settings holds the logins, so the isolated run, which has no settings, cannot see them.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { accounts: "none", broker: "https://broker.example.test", ..OmpScenario::default() });
    let error = s.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("broker");
    says_everything(&error, "omp", "anthropic", "anthropic/claude-fake-1", "an auth broker is configured", "omp config reset auth.broker.url");
    assert!(error.explain().contains("cannot see") && error.explain().contains("Claude Code"), "{}", error.explain());
    assert!(!error.explain().contains("broker.example.test"), "the broker's address is not repeated: {}", error.explain());
    // The same through the environment.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() });
    let env = s.bin.env(&[("OMP_AUTH_BROKER_URL", "https://broker.example.test")]);
    let error = s.plan_in(&env, CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("broker");
    assert!(error.detail.contains("an auth broker is configured"), "{}", error.detail);
    // No broker: the plain reason.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() });
    let error = s.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no login");
    assert!(!error.detail.contains("broker"), "{}", error.detail);

    // omp keeps its databases under XDG_DATA_HOME when that holds an `omp` folder: agent.db is not in the agent directory.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario::default());
    let xdg = s.root.path.join("xdg-data");
    fs::create_dir_all(xdg.join("omp")).expect("xdg omp");
    fs::write(xdg.join("omp").join("agent.db"), "the login").expect("agent.db");
    fs::remove_file(s.bin.login_dir().join("agent.db")).expect("remove");
    let env = s.bin.env(&[("XDG_DATA_HOME", xdg.to_str().expect("utf-8"))]);
    let error = s.plan_in(&env, CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("xdg");
    says_everything(&error, "omp", "anthropic", "anthropic/claude-fake-1", "XDG_DATA_HOME", "Choose Claude Code in Settings");
    assert!(error.detail.contains(&xdg.join("omp").display().to_string()), "{}", error.detail);
    // With the variable unset it is the plain missing file.
    let error = s.plan(CliChoice::Omp, Some("anthropic/claude-fake-1")).expect_err("no login file");
    assert!(error.detail.contains("there is no agent.db there") && !error.detail.contains("XDG"), "{}", error.detail);
}

#[test]
fn claude_failures_name_claude_its_provider_its_model_and_the_fix() {
    let s = setup(Claude::None, OmpBin::None, OmpScenario::default());
    let error = s.plan(CliChoice::Claude, Some("sonnet")).expect_err("no claude");
    says_everything(&error, "claude", "Anthropic", "sonnet", "`claude` is not on PATH", "Install Claude Code");
    let error = s.plan(CliChoice::Claude, None).expect_err("no claude");
    says_everything(&error, "claude", "Anthropic", "its default model", "not on PATH", "Install Claude Code");

    for (auth, reason) in [("api-key", "api_key"), ("logged-out", "claude is not logged in"), ("garbage", "is configured for another provider through settings")] {
        let s = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
        s.bin.set(&Scenario { auth, ..Scenario::default() });
        let error = s.plan(CliChoice::Claude, Some("sonnet")).expect_err(auth);
        says_everything(&error, "claude", "Anthropic", "sonnet", reason, "Run `claude login`");
        assert!(error.explain().contains("not an API key"), "{}", error.explain());
    }
    let s = setup(Claude::Fake, OmpBin::None, OmpScenario::default());
    s.bin.set(&Scenario { help_without_tools: true, ..Scenario::default() });
    let error = s.plan(CliChoice::Claude, Some("sonnet")).expect_err("no --tools");
    says_everything(&error, "claude", "Anthropic", "sonnet", "does not list the --tools option", "Update Claude Code");
}

#[test]
fn omp_failures_after_the_model_is_known_name_it_tools_not_off_an_old_omp_a_timeout_a_failed_run() {
    // A probe that reports a tool: the run's own preflight, with the model it settled on.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { probes: vec![Stream::new("ok").declaring(&["report_issue"]).call()], ..OmpScenario::default() });
    let error = s.preflight(None).expect_err("tools");
    says_everything(&error, "omp", "anthropic", FAKE_DEFAULT_MODEL, "omp still offers tools: report_issue", "Update omp");
    // An omp too old for --no-tools: the model was named, so it is named.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { missing_flags: vec!["--no-tools"], ..OmpScenario::default() });
    let error = s.preflight(Some("xai-oauth/grok-fake-1")).expect_err("old");
    says_everything(&error, "omp", "xai-oauth", "xai-oauth/grok-fake-1", "does not list the --no-tools option", "omp update");
    // No default model: nothing to name but the default itself.
    let s = setup(Claude::None, OmpBin::Fake, OmpScenario { default_model: DefaultModel::Unset, ..OmpScenario::default() });
    let error = s.preflight(None).expect_err("no default");
    says_everything(&error, "omp", "omp", "your default model", "omp has no default model", "Choose a model in Settings");
    // A model that is not provider/name.
    let error = s.preflight(Some("sonnet")).expect_err("shape");
    says_everything(&error, "omp", "omp", "sonnet", "is not a model for omp", "Choose a model in Settings");
}

#[test]
fn neither_cli_usable_names_both_with_their_models_and_one_fix_sentence_that_joins_both_fixes() {
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() });
    s.bin.set(&Scenario { auth: "api-key", ..Scenario::default() });
    let error = s.plan(CliChoice::Auto, None).expect_err("neither");
    assert_eq!((error.cli, error.reason), (Cli::None, Reason::NotSubscription));
    let text = error.explain();
    for needle in [
        "Neither omp nor claude can be used.",
        "omp \u{b7} anthropic/claude-fake-default: omp has no OAuth login for provider anthropic",
        "claude \u{b7} Anthropic \u{b7} its default model: claude is logged in through \"api_key\"",
        "Run `omp login anthropic` and sign in with a subscription, not an API key; or run `claude login`",
        "or pick another model in Settings or with --cli and --model.",
    ] {
        assert!(text.contains(needle), "{needle:?} is missing from: {text}");
    }
    assert_eq!(text.matches("Run `").count(), 1, "one sentence of fix, not two: {text}");
    let omp_at = text.find("omp \u{b7}").expect("omp");
    assert!(omp_at < text.find("claude \u{b7}").expect("claude"), "omp first: {text}");

    // Neither on PATH.
    let s = setup(Claude::None, OmpBin::None, OmpScenario::default());
    let error = s.plan(CliChoice::Auto, None).expect_err("neither");
    assert_eq!((error.cli, error.reason), (Cli::None, Reason::NotFound));
    assert!(error.explain().contains("Install oh-my-pi so that `omp` is on PATH; or install Claude Code so that `claude` is on PATH"), "{}", error.explain());
}

#[test]
fn a_cancel_is_not_a_failure_to_explain() {
    let s = setup(Claude::Fake, OmpBin::Fake, OmpScenario::default());
    let cancel = Cancel::new();
    cancel.cancel();
    let error = plan(&PlanOptions { cli: CliChoice::Auto, model: None, env: &s.bin.env(&[]), tmp: &s.bin.tmp(), cancel: &cancel }).expect_err("cancelled");
    assert_eq!((error.reason, error.explain().as_str()), (Reason::Cancelled, "Generation was cancelled."));
}
