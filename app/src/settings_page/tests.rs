//! The Settings page, in process: rune's runtime draws the window (a scene's state with the page open) at a size, the tests read rects, roles and texts back
//! and press at points, and every change is read back from the `settings.json` it was written to (the folder is the test's own: `rundr_settings::TEST_HOME`).
//! The tests of the separate Settings window's rows moved here with them: the same rows, the same assertions.

use super::*;
use rundr_feature_settings::Section;
use rundr_settings::{Settings};
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rundr_explain::generator::catalogue::ClaudeState;
use rundr_explain::generator::llm::{ModelCliError, Reason};
use rundr_explain::model::Cli;

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The page at `section`, drawn at `size` over a folder of its own for settings.json and keys.json.
fn window_sized(name: &str, size: (f32, f32), section: Section) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("settings-page-{name}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "settings").expect("the settings scene");
    build(&mut s);
    s.page.section = section;
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    (rt, home)
}

/// A window tall enough to hold a whole section, so that every control is on screen and pressable: the Appearance section holds 47 theme cards, and the
/// Shortcuts section a row for every command.
fn window(name: &str, section: Section) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    window_sized(name, (1280.0, if section == Section::Shortcuts { 12000.0 } else { 4500.0 }), section)
}

/// A window whose settings are `settings` and whose offer is `offer`, at `size`, on the Walkthrough section.
fn window_with(name: &str, size: (f32, f32), settings: Settings, offer: Offer) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let (mut rt, home) = window_sized(name, size, Section::Walkthrough);
    rt.update(|s, _| {
        s.settings = settings;
        s.page.app.offer = offer;
        let st = s.settings.clone();
        s.page.sync_edits(&st);
    });
    frames(&mut rt, 4);
    (rt, home)
}

fn rect_by_key(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// The first element with `key` inside the row called `row`.
fn rect_in(rt: &Runtime<Rundr>, row: &str, key: &str) -> [f32; 4] {
    let inside = |path: &str| key == row || path.contains(&format!("/{row}/"));
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && inside(&e.path)).unwrap_or_else(|| panic!("no element {key:?} in {row:?}")).rect
}

fn press(rt: &mut Runtime<Rundr>, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

/// Presses the element with `key`.
fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let at = rect_by_key(rt, key);
    press(rt, at);
}

fn texts_in(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    rt.elements().iter().filter(|e| e.path.contains(&format!("/{key}/")) && e.text.is_some()).filter_map(|e| e.text.clone()).collect()
}

fn written(home: &rundr_testkit::tmp::Tmp) -> Settings {
    Settings::parse(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap()
}

/// A key as the window's own handler gets it (the runtime does not wire the app's `on_key`).
fn key(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) -> bool {
    let ev = KeyEvent { key, mods };
    let mut taken = false;
    rt.update(|s, tx| taken = s.handle_key(&ev, tx, false));
    frames(rt, 2);
    taken
}

// ---- the page --------------------------------------------------------------------------------------------------------------------------

#[test]
fn every_field_of_the_settings_has_a_row_and_every_row_names_fields_that_exist() {
    let value = serde_json::to_value(Settings::default()).unwrap();
    let fields: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    let covered: Vec<&str> = registry().iter().flat_map(|e| e.fields.iter().copied()).collect();
    for field in &fields {
        assert!(covered.contains(&field.as_str()), "{field} is in the settings and no row of the page edits it");
    }
    for field in &covered {
        assert!(fields.iter().any(|f| f == field), "a row names {field}, which is no setting");
    }
}

#[test]
fn every_row_of_the_page_is_in_the_palette_as_settings_and_its_name_and_opens_it() {
    use crate::views::palette::entries;
    use rundr_ui::palette_list::{Pick, visible};
    let (rt, _home) = window_sized("palette-rows", (1280.0, 700.0), Section::Appearance);
    let all = entries(&rt.state);
    for e in registry().into_iter().filter(|e| (e.shown)()) {
        let action = Pick::Action(format!("app.settings:{}", e.key));
        let found = all.iter().find(|a| a.pick == action).unwrap_or_else(|| panic!("no palette entry opens {}", e.key));
        assert!(found.title.starts_with(&format!("Settings: {}", e.title)) && found.kind == "Setting", "{}", found.title);
    }
    assert!(visible(&all, "", &[], "").iter().all(|r| all[r.entry].kind != "Setting"), "an empty palette lists commands, not forty rows of the page");
    let typed = visible(&all, "wrap long lines", &[], "");
    let titles: Vec<&str> = typed.iter().filter(|r| r.group == "Settings").map(|r| all[r.entry].title.as_str()).collect();
    assert!(titles.contains(&"Settings: Wrap long lines (Changes)") && titles.contains(&"Settings: Wrap long lines (Files)"), "typing a row's name finds it, the two of one name by their section: {titles:?}");
}

// ---- the keyboard -----------------------------------------------------------------------------------------------------------------------------

/// The path of the element that has the keyboard.
fn focused_path(rt: &Runtime<Rundr>) -> Option<String> {
    rt.elements().iter().find(|e| e.focused && !e.exiting).map(|e| e.path.clone())
}

/// Every control that changes a setting (a focusable element of a card) is reached from the page's region by Tab alone, in reading order, none skipped, except the members of a real group (alternatives: a
/// segmented control, swatches, layout cards, the theme grid), which the arrows reach from the group's one stop; on any other control the arrows move the keyboard nowhere (a menu's button opens its menu,
/// which Escape closes), and the settings are the same after the walk.
#[test]
fn every_control_of_every_section_is_reached_by_tab_in_reading_order_from_the_pages_region() {
    use std::collections::BTreeSet;
    let mut missed = Vec::<String>::new();
    for section in Section::ALL.into_iter().filter(|s| *s != Section::Shortcuts && *s != Section::Developer) {
        let (mut rt, _home) = window(&format!("keys-{}", section.id()), section);
        rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
        let (before, els) = (serde_json::to_string(&rt.state.settings).expect("the settings write"), rt.elements());
        // A real group is a set of alternatives, tabs or a list; a card of rows is none, so what is in no group is a Tab stop of its own.
        let groups: Vec<String> = els.iter().filter(|g| !g.exiting && ["radiogroup", "toolbar", "tablist", "grid", "list"].contains(&g.role) && g.path.contains("-card/")).map(|g| format!("{}/", g.path)).collect();
        let controls: BTreeSet<String> = els.iter().filter(|e| e.focusable && !e.exiting && !e.inert && e.path.contains("-card/") && e.rect[2] > 0.0).map(|e| e.path.clone()).collect();
        let at: Vec<(String, f32)> = els.iter().filter(|e| controls.contains(&e.path)).map(|e| (e.path.clone(), e.rect[1] + e.rect[3] / 2.0)).collect();
        assert!(!controls.is_empty(), "{section:?} has controls");
        // The page's region is the last one on screen: Ctrl+Shift+F6 from nothing.
        rt.key(KeyEvent { key: Key::Function(6), mods: Mods { ctrl: true, shift: true, ..Mods::default() } }); frames(&mut rt, 3);
        let (mut reached, mut stops) = (BTreeSet::<String>::new(), Vec::<String>::new());
        let mut go = |rt: &mut Runtime<Rundr>, key: Key| { rt.key(KeyEvent { key, mods: Mods::default() }); frames(rt, 2); focused_path(rt).inspect(|now| _ = reached.insert(now.clone())) };
        // Tab goes on past the page and round to its start: the walk ends where a stop comes twice.
        while let Some(stop) = go(&mut rt, Key::Tab) {
            if stops.contains(&stop) || stops.len() > 300 { break; }
            stops.push(stop.clone());
            if groups.iter().any(|g| stop.starts_with(g)) {
                // The arrows reach the group's other members, and come back to the stop, where Tab goes on from.
                for (there, back) in [(Key::Down, Key::Up), (Key::Right, Key::Left)] {
                    let mut seen = BTreeSet::new();
                    while let now = go(&mut rt, there.clone()) && now.as_ref() != Some(&stop) && seen.insert(now) {}
                    for _ in 0..seen.len() { if focused_path(&rt).as_ref() != Some(&stop) { go(&mut rt, back.clone()); } }
                }
            } else if controls.contains(&stop) {
                // A button ignores the arrows and a field keeps them for its caret; a menu's button opens its menu with one, and Escape closes it with the keyboard on the button again.
                for arrow in [Key::Down, Key::Up, Key::Right, Key::Left] {
                    let now = go(&mut rt, arrow.clone());
                    if now.as_ref() != Some(&stop) && now.as_ref().is_some_and(|p| !controls.contains(p)) {
                        go(&mut rt, Key::Escape);
                    }
                    if focused_path(&rt).as_ref() != Some(&stop) {
                        missed.push(format!("{}: {arrow:?} moved the keyboard off {stop}", section.id()));
                    }
                }
            }
        }
        let tabbed: Vec<&(String, f32)> = stops.iter().filter_map(|s| at.iter().find(|(p, _)| p == s)).collect();
        missed.extend(tabbed.windows(2).filter(|w| w[1].1 < w[0].1 - 2.0).map(|w| format!("{}: {} comes after {} but is above it", section.id(), w[1].0, w[0].0)));
        missed.extend(controls.difference(&reached).map(|p| format!("{}: {p} (not reached)", section.id())));
        assert_eq!(serde_json::to_string(&rt.state.settings).expect("the settings write"), before, "{}: Tab and the arrows changed a setting", section.id());
    }
    // (No cap on the number of stops: a count of stops is the page's layout, not a harm. `rundr_kernel::poses::TAB_CAP` is the pose runner's own.)
    assert!(missed.is_empty(), "controls the keyboard cannot reach:\n{}", missed.join("\n"));
}

// ---- rows that moved from the Settings page --------------------------------------------------------------------------------------

// ---- the model rows --------------------------------------------------------------------------------------------------------------------

/// What omp offers in these tests (`models::fixture`) with claude as given.
fn offered(claude: Result<(), ModelCliError>) -> Offer {
    let Offer::Ready(mut found) = models::fixture() else { unreachable!() };
    found.claude = ClaudeState { on_path: claude.is_ok(), ready: claude };
    Offer::Ready(found)
}

fn omp_missing() -> Offer {
    use rundr_explain::generator::catalogue::Catalogue;
    let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
    Offer::Ready(Box::new(Catalogue { omp: Err(error), claude: ClaudeState { on_path: true, ready: Ok(()) } }))
}

fn omp_pick(model: &str) -> Settings {
    Settings { explain_cli: rundr_settings::ExplainCli::Omp, explain_model: model.to_owned(), ..Default::default() }
}

/// The rows of an open chooser whose list rows are keyed `<prefix><id>`: the ids, top to bottom, and the row's rect.
fn options_of(rt: &Runtime<Rundr>, prefix: &str) -> Vec<(String, [f32; 4])> {
    let mut found: Vec<(String, [f32; 4])> = rt.elements().iter().filter_map(|e| e.key.as_deref().and_then(|k| k.strip_prefix(prefix)).map(|id| (id.to_owned(), e.rect))).collect();
    found.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// Presses the `n`th row, top to bottom, of the open chooser whose rows are keyed `prefix` and an id.
fn tap_option(rt: &mut Runtime<Rundr>, prefix: &str, n: usize) {
    let at = options_of(rt, prefix)[n].1;
    press(rt, at);
}

#[test]
fn the_provider_chooser_lists_auto_every_omp_provider_and_claude_code_and_never_lets_a_provider_without_a_login_be_chosen() {
    let (mut rt, home) = window_with("providers", (1280.0, 1500.0), Settings::default(), offered(Ok(())));
    let before = std::fs::read_to_string(home.join("settings.json")).ok();
    tap(&mut rt, "explain-provider-box-value-trigger");
    let listed = options_of(&rt, "explain-provider-box-option-");
    assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "p:anthropic", "p:xai-oauth", "p:openai", "claude-code"]);
    let said = texts_in(&rt, "explain-provider-box-option-p:xai-oauth");
    assert!(said.iter().any(|t| t == "xai-oauth") && said.iter().any(|t| t == "not logged in"), "{said:?}");
    assert!(!texts_in(&rt, "explain-provider-box-option-p:anthropic").iter().any(|t| t == "not logged in"));
    // It cannot be chosen: pressing it changes nothing and writes nothing.
    let xai = listed[2].1;
    press(&mut rt, xai);
    assert_eq!(rt.state.settings.explain_cli, rundr_settings::ExplainCli::Auto);
    assert_eq!(std::fs::read_to_string(home.join("settings.json")).ok(), before, "nothing was written");
    // A provider that has a login: omp, and the model is the user's own default when it is on that provider, else the provider's first.
    if options_of(&rt, "explain-provider-box-option-").is_empty() {
        tap(&mut rt, "explain-provider-box-value-trigger");
    }
    let anthropic = options_of(&rt, "explain-provider-box-option-")[1].1;
    press(&mut rt, anthropic);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (rundr_settings::ExplainCli::Omp, "anthropic/claude-sonnet-5-5"));
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains(r#""explain_cli": "omp""#) && file.contains(r#""explain_model": "anthropic/claude-sonnet-5-5""#), "{file}");
    assert_eq!(written(&home), rt.state.settings, "what the next start reads");
    assert!(texts_in(&rt, "explain-provider-chooser").iter().any(|t| t == "anthropic"), "the chooser shows the provider");
    tap(&mut rt, "explain-provider-box-value-trigger");
    let openai = options_of(&rt, "explain-provider-box-option-")[3].1;
    press(&mut rt, openai);
    assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5", "the first model omp lists for it");
    // Claude Code: the cli changes, the alias is empty, and the field for it is there.
    tap(&mut rt, "explain-provider-box-value-trigger");
    let claude = options_of(&rt, "explain-provider-box-option-")[4].1;
    press(&mut rt, claude);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (rundr_settings::ExplainCli::Claude, ""));
    let field = rect_in(&rt, "explain-model", "explain-model-input");
    press(&mut rt, field);
    rt.paste(" sonnet ");
    frames(&mut rt, 3);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (rundr_settings::ExplainCli::Claude, "sonnet"));
    assert_eq!(written(&home), rt.state.settings);
    // Auto again: the two keys are `auto` and nothing.
    tap(&mut rt, "explain-provider-box-value-trigger");
    let auto = options_of(&rt, "explain-provider-box-option-")[0].1;
    press(&mut rt, auto);
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains(r#""explain_cli": "auto""#) && file.contains(r#""explain_model": """#), "{file}");
}

#[test]
fn the_model_chooser_searches_the_providers_models_resolves_provider_default_and_writes_the_model() {
    let (mut rt, home) = window_with("models", (1280.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    let listed = options_of(&rt, "explain-model-box-option-");
    assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["provider-default", "anthropic/claude-opus-5-5", "anthropic/claude-sonnet-5-5"], "provider default first, then omp's own list");
    let default = texts_in(&rt, "explain-model-box-option-provider-default");
    assert!(default.iter().any(|t| t == "Provider default") && default.iter().any(|t| t == "Claude Sonnet 5.5"), "it says what it is now: {default:?}");
    rt.paste("sonn");
    frames(&mut rt, 3);
    assert_eq!(options_of(&rt, "explain-model-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["provider-default", "anthropic/claude-sonnet-5-5"], "the search matches the name and the id");
    tap_option(&mut rt, "explain-model-box-option-", 1);
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
    assert_eq!(written(&home).explain_model, "anthropic/claude-sonnet-5-5");
    // Provider default writes the model it is now (the user's default is on this provider), not a word the file would have to resolve later.
    let (mut rt, home) = window_with("models-default", (1280.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    tap_option(&mut rt, "explain-model-box-option-", 0);
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
    assert_eq!(written(&home), rt.state.settings);
    // On a provider the default is not on, it is the first model omp lists.
    let (mut rt, _home) = window_with("models-first", (1280.0, 1500.0), omp_pick("openai/gpt-5.5-mini"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    let default = texts_in(&rt, "explain-model-box-option-provider-default");
    assert!(default.iter().any(|t| t == "GPT 5.5"), "{default:?}");
    tap_option(&mut rt, "explain-model-box-option-", 0);
    assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5");
}

#[test]
fn the_environment_row_writes_exact_names_to_explain_env_and_is_not_there_for_claude_code() {
    let (mut rt, home) = window_with("explain-env", (1280.0, 1500.0), Settings::default(), offered(Ok(())));
    assert!(texts_in(&rt, "explain-env-words").iter().any(|t| t == "Environment for custom providers"), "{:?}", texts_in(&rt, "explain-env-words"));
    let field = rect_in(&rt, "explain-env", "explain-env-input");
    press(&mut rt, field);
    rt.paste("MY_VAR, AZURE_CONFIG_DIR HOME not-a-name MY_VAR PI_X");
    frames(&mut rt, 3);
    let want = vec!["MY_VAR".to_owned(), "AZURE_CONFIG_DIR".to_owned()];
    assert_eq!(rt.state.settings.explain_env, want, "exact names only, once each, none of HOME or omp's own");
    assert_eq!(written(&home).explain_env, want);
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains("\"explain_env\": [") && file.contains("\"MY_VAR\""), "{file}");
    // An old settings.json (no key) reads as no names; a hand edit is cleaned the same way.
    assert!(Settings::parse(r#"{"explain_cli": "auto"}"#).unwrap().explain_env.is_empty());
    assert_eq!(Settings::parse(r#"{"explain_env": [" A ", "A", "B-C", "OMP_PROFILE", "D_1"]}"#).unwrap().explain_env, ["A", "D_1"]);
    // Claude Code runs no custom provider: the row is not there.
    let claude = Settings { explain_cli: rundr_settings::ExplainCli::Claude, explain_model: "sonnet".into(), ..Default::default() };
    let (mut rt, _home) = window_with("explain-env-claude", (1280.0, 1500.0), claude, offered(Ok(())));
    frames(&mut rt, 90);
    let leftover: Vec<String> = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.contains("explain-env"))).map(|e| format!("{:?} {}", e.key, e.path)).collect();
    assert!(leftover.is_empty(), "{leftover:?}");
}

#[test]
fn a_saved_model_that_omp_no_longer_offers_is_shown_as_unavailable_with_why_and_is_never_replaced() {
    let cases = [
        ("a model that is gone", "anthropic/claude-gone", "anthropic/claude-gone (unavailable)", "omp does not list it for anthropic"),
        ("a provider without a login", "xai-oauth/grok-4.7", "Grok 4.7", "no OAuth login for xai-oauth (run `omp login xai-oauth`)"),
        ("a provider that went away", "ghost/x-1", "ghost/x-1 (unavailable)", "omp does not list the provider ghost"),
    ];
    for (what, saved, shown, why) in cases {
        let (mut rt, home) = window_with("unavailable", (1280.0, 1500.0), omp_pick(saved), offered(Ok(())));
        let before = std::fs::read_to_string(home.join("settings.json")).ok();
        let warning = texts_in(&rt, "explain-unavailable").join(" ");
        assert!(warning.contains(&format!("The saved model {saved} is unavailable")) && warning.contains(why) && warning.contains("kept as it is until you choose another"), "{what}: {warning}");
        assert!(texts_in(&rt, "explain-model-chooser").iter().any(|t| t == shown) || texts_in(&rt, "explain-model").iter().any(|t| t == shown), "{what}: the chooser shows {shown:?}: {:?}", texts_in(&rt, "explain-model"));
        // Reading it again (the page opened again) changes nothing it holds.
        rt.update(|s, _| s.page.app.offer = offered(Ok(())));
        frames(&mut rt, 4);
        assert_eq!(rt.state.settings.explain_model, saved, "{what}: never silently replaced");
        assert_eq!(std::fs::read_to_string(home.join("settings.json")).ok(), before, "{what}: nothing was written");
    }
    // Where omp cannot be used at all the saved model cannot be checked, and stays.
    let (rt, _home) = window_with("unavailable-omp", (1280.0, 1500.0), omp_pick("anthropic/claude-sonnet-5-5"), omp_missing());
    let warning = texts_in(&rt, "explain-unavailable").join(" ");
    assert!(warning.contains("cannot be checked") && warning.contains("kept as it is"), "{warning}");
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
}

#[test]
fn a_spinner_row_says_the_list_is_being_read_and_an_error_row_has_the_reason_in_full_and_a_retry_that_reads_again() {
    let (rt, _home) = window_with("reading", (1280.0, 1500.0), Settings::default(), Offer::Loading);
    assert!(texts_in(&rt, "explain-status").iter().any(|t| t.contains("Reading omp\u{2019}s providers and logins")));
    assert!(rt.elements().iter().any(|e| e.path.contains("/explain-status/") && e.role == "progressbar"), "a spinner");
    let (mut rt, _home) = window_with("missing", (1280.0, 1500.0), Settings::default(), omp_missing());
    let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
    let shown = texts_in(&rt, "explain-problem");
    assert!(shown.iter().any(|t| t == &error.explain()), "the reason, whole: {shown:?}");
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("explain-problem-text") && e.role == "text"));
    // Auto and Claude Code stay choosable while omp is out.
    tap(&mut rt, "explain-provider-box-value-trigger");
    assert_eq!(options_of(&rt, "explain-provider-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "claude-code"]);
    tap_option(&mut rt, "explain-provider-box-option-", 1);
    assert_eq!(rt.state.settings.explain_cli, rundr_settings::ExplainCli::Claude);
    // Retry reads again; an answer for an older read is dropped, the one waited for is taken.
    let before = rt.state.page.app.offer_id;
    tap(&mut rt, "explain-retry");
    assert!(matches!(rt.state.page.app.offer, Offer::Loading) && rt.state.page.app.offer_id == before + 1, "the rows go back to the spinner until the answer lands");
    assert!(has(&rt, "explain-status"));
    rt.update(|s, _| s.offer_found(before, offered(Ok(()))));
    assert!(matches!(rt.state.page.app.offer, Offer::Loading), "an answer for an older read is dropped");
    rt.update(|s, _| s.offer_found(before + 1, offered(Ok(()))));
    assert!(matches!(rt.state.page.app.offer, Offer::Ready(_)), "the one waited for is taken");
}

// ---- the instructions and the narration -----------------------------------------------------------------------------------------------

#[test]
fn a_hand_edit_of_the_file_fills_the_fields_when_the_app_reads_it() {
    let (mut rt, home) = window("hand-edit", Section::Walkthrough);
    std::fs::write(home.join("settings.json"), r#"{ "explain_instructions": "  put the tests in the rest  ", "font": "Menlo" }"#).unwrap();
    rt.update(|s, _| s.reload_settings());
    frames(&mut rt, 3);
    assert_eq!(rt.state.page.app.instructions.text, "put the tests in the rest");
    assert_eq!(rt.state.settings.explain_instructions, "put the tests in the rest");
    assert_eq!(rt.state.page.font.text, "Menlo");
}

#[test]
fn the_kind_rules_row_reads_and_writes_one_rule_a_line() {
    let rules = changes::rules_from_text("legacy/ docs\n*.snap generated\nnot a rule\n\nvendor/ nonsense");
    assert_eq!(rules.iter().map(|r| (r.glob.as_str(), r.kind.word())).collect::<Vec<_>>(), [("legacy/", "docs"), ("*.snap", "generated")]);
    assert_eq!(changes::rules_text(&rules), "legacy/ docs\n*.snap generated");
    let (mut rt, home) = window("kinds", Section::Changes);
    rt.update(|s, _| {
        s.page.kinds = rune::TextEdit::new("docs-site/ docs");
        s.settings.change_kinds = changes::rules_from_text(&s.page.kinds.text);
        s.settings_changed();
    });
    assert_eq!(written(&home).change_kinds.len(), 1);
    assert!(has(&rt, "change-kinds-input"));
}

// ---- appearance ------------------------------------------------------------------------------------------------------------------------

// ---- notifications ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_kind_that_is_off_does_not_notify_and_an_old_file_has_every_kind_on() {
    use crate::alerts::{Sent, take_sent};
    use rundr_settings::alerts::Kind;
    assert!(Settings::parse("{}").unwrap().alert_kinds.is_empty());
    for kind in Kind::ALL {
        assert_eq!(Settings::parse(r#"{"sounds": true}"#).unwrap().alert_choice(kind.id()), rundr_settings::AlertChoice::default());
    }
    let (mut rt, _home) = window("kind-off", Section::Notifications);
    let _ = take_sent();
    rt.update(|s, _| {
        s.settings.alert_kinds.insert("finished".into(), rundr_settings::AlertChoice { notify: false, sound: false });
        s.alert("t1", rundr_core::model::Alert::Done, false, rundr_core::model::Posted::Status);
    });
    let sent = take_sent();
    assert!(sent.is_empty(), "neither the sound nor the notification of a kind that is off: {sent:?}");
    rt.update(|s, _| {
        s.settings.alert_kinds.clear();
        s.alert("t1", rundr_core::model::Alert::Done, false, rundr_core::model::Posted::Status);
    });
    let sent = take_sent();
    assert!(sent.contains(&Sent::Sound("done")) && sent.iter().any(|s| matches!(s, Sent::Notification { .. })), "{sent:?}");
    rt.update(|s, _| {
        s.settings.notifications = false;
        s.alert("t1", rundr_core::model::Alert::Done, false, rundr_core::model::Posted::Status);
    });
    let sent = take_sent();
    assert_eq!(sent, [Sent::Sound("done")], "the master switch for notifications");
}

// ---- machines --------------------------------------------------------------------------------------------------------------------------

// ---- shortcuts -------------------------------------------------------------------------------------------------------------------------

fn shortcut(id: &str) -> rundr_settings::keyedit::Row {
    rundr_settings::keyedit::Editor::new(&std::fs::read_to_string(rundr_settings::file("keys.json")).unwrap_or_default()).unwrap().row(id).unwrap_or_else(|| panic!("no row {id}"))
}

fn ctrl_event(c: char, shift: bool) -> (Key, Mods) {
    if cfg!(target_os = "macos") { (Key::Text(c.to_string()), Mods { ctrl: true, shift, ..Default::default() }) } else { (Key::Command(c), Mods { cmd: true, ctrl: true, shift, ..Default::default() }) }
}

#[test]
fn a_keys_file_that_cannot_be_written_is_said_under_its_row_and_changes_neither_the_page_nor_the_window() {
    // The failure was written to a line no row showed, the success that followed hid it, and the page kept the key the window never got.
    let (mut rt, home) = window("write-fails", Section::Shortcuts);
    std::fs::create_dir(home.join("keys.json")).unwrap();
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('y', true);
    assert!(key(&mut rt, k, m));
    assert_eq!(rt.state.page.shortcuts.recording(), Some("pane.zoom"), "still recording: the next key tries again");
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("keys.json could not be written")), "{:?}", texts_in(&rt, "shortcut-notice"));
    assert!(!rt.state.keys.map.listing().iter().any(|(_, label, a)| a == "pane.zoom" && label.to_lowercase().contains('y')), "the window's keys are as they were");
    let row = rt.state.page.shortcuts.editor.as_ref().and_then(|e| e.row("pane.zoom")).expect("the row");
    assert!(!row.changed && !has(&rt, "shortcut-pane.zoom-reset"), "the page shows the key the window has");
    // Unbinding fails the same way and says so instead of "has one key fewer".
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    tap(&mut rt, "shortcut-pane.zoom-0");
    assert!(key(&mut rt, Key::Backspace, Mods::default()));
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("keys.json could not be written")), "{:?}", texts_in(&rt, "shortcut-notice"));
    assert!(!texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("one key fewer")));
}

#[test]
fn a_persons_old_keys_file_loads_and_shows_in_the_editor_and_a_file_that_does_not_read_is_said_and_left_alone() {
    let (mut rt, home) = window("old-keys", Section::Shortcuts);
    std::fs::write(home.join("keys.json"), r#"{"global": {"ctrl-j": "tab.next", "cmd-t": "terminal.open"}}"#).unwrap();
    rt.update(|s, _| s.reload_keys());
    frames(&mut rt, 3);
    assert!(rt.state.keys.problems.is_empty(), "{:?}", rt.state.keys.problems);
    assert!(shortcut("tab.next").keys.iter().any(|k| k.label.to_lowercase().contains('j')), "the person's own key is in the row");
    assert!(shortcut("tab.next").changed);
    assert!(rt.state.keys.map.listing().iter().any(|(_, label, action)| action == "tab.next" && label.to_lowercase().contains('j')), "and the window answers to it");
    assert!(has(&rt, "shortcut-tab.next-reset"), "a row the file changed can be reset");
    // A file that does not read is said, and not written over.
    std::fs::write(home.join("keys.json"), "{ nope").unwrap();
    rt.update(|s, _| rundr_feature_settings::shortcuts_reload(s));
    frames(&mut rt, 3);
    assert!(has(&rt, "shortcuts-problem"), "said, not edited");
    assert_eq!(std::fs::read_to_string(home.join("keys.json")).unwrap(), "{ nope", "left alone");
}

#[test]
fn loading_a_terminal_colour_scheme_leaves_settings_json_byte_for_byte_as_it_was() {
    let mut s = crate::change::tests::state("colours-load");
    let (file, hand) = (crate::change::tests::home("colours-load").join("settings.json"), "{\n\t\"terminal_colors\"   :\"Mocha\",\n  \"somebody_elses_key\": [1,   2],\n\"font_size\":13}");
    std::fs::write(&file, hand).unwrap();
    rundr_feature_settings::colours::apply(&mut s, "Mocha", Err(rundr_settings::scheme::Problem("gone".into())));
    assert_eq!(std::fs::read_to_string(file).unwrap(), hand, "written when a scheme is picked, not when one is loaded");
}

/// A notification goes when the person looks at what it was about and not before, no other terminal's goes, and the window asks for attention only for an agent that waits, when it is not in front and
/// the kind's notification is on.
#[test]
fn looking_takes_back_that_terminals_notification_and_attention_is_asked_for_a_waiting_agent_only() {
    use crate::alerts::{Sent, take_sent};
    use rundr_core::model::{Alert, Posted};
    let (mut rt, _home) = window("looked-at", Section::Notifications);
    rt.update(|s, tx| {
        crate::scenes::shell::tabs_many(s);
        let _ = take_sent();
        // t4 is the tab shown, t5 is not: the window is in front, so no attention.
        s.alert("t4", Alert::Blocked, false, Posted::Status);
        s.alert("t5", Alert::Blocked, false, Posted::Status);
        assert!(!take_sent().contains(&Sent::Attention), "the window is in front");
        s.sync(tx);
        assert_eq!(take_sent(), [Sent::Removed("agent-t4".into())], "t4 is looked at, t5 is not");
        s.sync(tx);
        assert!(take_sent().is_empty(), "taken back once");
        // Not in front: a waiting agent asks, a finished one does not, and a kind that is off does not.
        s.look.window_active = false;
        s.alert("t5", Alert::Blocked, false, Posted::Status);
        s.alert("t8", Alert::Done, false, Posted::Status);
        let sent = take_sent();
        assert_eq!(sent.iter().filter(|x| **x == Sent::Attention).count(), 1, "{sent:?}");
        assert!(sent.iter().any(|x| matches!(x, Sent::Notification { urgent: true, .. })) && sent.iter().any(|x| matches!(x, Sent::Notification { urgent: false, .. })), "{sent:?}");
        s.settings.alert_kinds.insert("needs_you".into(), rundr_settings::AlertChoice { notify: false, sound: true });
        s.alert("t5", Alert::Blocked, false, Posted::Status);
        assert!(!take_sent().contains(&Sent::Attention), "the kind's notification is off");
        // Not looked at while the window is behind.
        s.sync(tx);
        assert!(take_sent().is_empty(), "no one looks while the window is behind");
    });
}

/// A press on a notification shows the terminal it was about, over the page that was in front; a terminal or a space that is gone meanwhile moves nothing and says nothing.
#[test]
fn a_pressed_notification_shows_its_own_terminal_and_a_gone_one_moves_nothing() {
    use rundr_service::notify::Goes;
    let (mut rt, _home) = window("pressed", Section::Notifications);
    rt.update(|s, tx| {
        crate::scenes::shell::tabs_many(s);
        let shown = |s: &crate::state::Rundr| s.model.focused_pane().and_then(|p| s.model.address_of(&p));
        s.known.live = (1..=12).map(|n| (format!("t{n}"), Default::default())).collect();
        assert_eq!(shown(s).as_deref(), Some("t4"));
        for goes in [Goes::Agent("t99".into()), Goes::Ask("t99".into()), Goes::Space("gone".into()), Goes::Window] {
            s.pressed_notice(goes, tx);
            assert_eq!(shown(s).as_deref(), Some("t4"));
        }
        assert!(s.toasts.take_queue().is_empty(), "nothing failed in front of the person");
        s.pressed_notice(Goes::Agent("t5".into()), tx);
        assert_eq!(shown(s).as_deref(), Some("t5"));
        assert!(!s.page_front(), "Settings gave way");
        // An ask whose panel holds nothing any more still shows its terminal.
        s.pressed_notice(Goes::Ask("t8".into()), tx);
        assert_eq!(shown(s).as_deref(), Some("t8"));
        assert!(s.toasts.take_queue().is_empty());
    });
}

/// What the core lists in the `tabs_many` scene's window when `states` say what t1..t12 report (every other terminal is a shell).
fn listed_with(states: &[(usize, &str)]) -> serde_json::Value {
    let one = |n: usize| match states.iter().find(|(i, _)| *i == n) {
        Some((_, state)) => serde_json::json!({ "address": format!("t{n}"), "argv": ["claude"], "title": "x", "state": "live", "status": { "state": state, "app": "claude-code" } }),
        None => serde_json::json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": "x", "state": "live", "status": "idle" }),
    };
    serde_json::json!({ "terminals": (1..=12).filter(|n| !states.contains(&(*n, "gone"))).map(one).collect::<Vec<_>>() })
}

/// A notification that says an agent needs the person goes when that stops being true: the agent goes on by itself (that terminal's only), or the terminal ends; one that finished is replaced by
/// the finished notice and not left to say "needs you"; closing the window takes every one that is left.
#[test]
fn a_needs_you_notification_goes_with_the_block_the_terminal_and_the_window() {
    use crate::alerts::{Sent, take_sent};
    use rundr_core::model::{Alert, Posted};
    let (mut rt, _home) = window("needs-you-goes", Section::Notifications);
    rt.update(|s, tx| {
        crate::scenes::shell::tabs_many(s);
        s.link.listed_once = true;
        s.terminals_listed(listed_with(&[(5, "blocked"), (6, "blocked"), (7, "blocked")]), tx);
        let _ = take_sent();
        for t in ["t5", "t6", "t7"] {
            s.alert(t, Alert::Blocked, false, Posted::Status);
        }
        let _ = take_sent();
        // t5 goes on by itself: its notice goes, t6's and t7's do not.
        s.terminals_listed(listed_with(&[(5, "working"), (6, "blocked"), (7, "blocked")]), tx);
        assert_eq!(take_sent(), [Sent::Removed("agent-t5".into())]);
        // t6 finishes while nobody looks: the notice goes, and the finished one is posted after it, not replaced by it first.
        s.terminals_listed(listed_with(&[(5, "working"), (6, "idle"), (7, "blocked")]), tx);
        let sent = take_sent();
        assert!(matches!(sent.as_slice(), [Sent::Removed(id), .., Sent::Notification { urgent: false, .. }] if id == "agent-t6"), "{sent:?}");
        // t7's terminal ends (the core no longer lists it): its notice goes, once.
        s.terminals_listed(listed_with(&[(5, "working"), (6, "idle"), (7, "gone")]), tx);
        assert_eq!(take_sent(), [Sent::Removed("agent-t7".into())]);
        s.terminals_listed(listed_with(&[(5, "working"), (6, "idle"), (7, "gone")]), tx);
        assert!(take_sent().is_empty(), "taken once");
        // The window closes with a status notice and an ask's still up: both go (the finished notices left to the desktop are recorded too, and go with them).
        s.notices_close();
        s.alert("t5", Alert::Blocked, false, Posted::Status);
        s.alert("t8", Alert::Blocked, false, Posted::Ask);
        let _ = take_sent();
        s.notices_close();
        assert_eq!(take_sent(), [Sent::Removed("agent-t5".into()), Sent::Removed("ask-t8".into())]);
        s.notices_close();
        assert!(take_sent().is_empty());
    });
}

/// An ask's notification is the Agent panel's: looking at its terminal's tab leaves it, the panel in view with its content takes it, an ended showing takes it, and a finished notice of the same terminal is another
/// notification (it does not replace the urgent one that still waits).
#[test]
fn an_asks_notification_goes_by_the_panel_and_not_by_the_terminal_and_a_finished_notice_is_another_one() {
    use crate::alerts::{Sent, take_sent};
    use rundr_core::model::{Alert, Posted};
    use rundr_feature_agent_panel::{AgentPanelHost, Ask};
    let (mut rt, _home) = window("ask-goes", Section::Notifications);
    rt.update(|s, tx| {
        crate::scenes::shell::tabs_many(s);
        let _ = take_sent();
        // t4 is the tab shown in the window that is in front: nobody has read the question.
        s.alert("t4", Alert::Blocked, false, Posted::Ask);
        s.sync(tx);
        let sent = take_sent();
        assert!(!sent.iter().any(|x| matches!(x, Sent::Removed(_))), "looking at the tab is not reading the question: {sent:?}");
        s.ask("t4", Ask::InView);
        assert_eq!(take_sent(), [Sent::Removed("ask-t4".into())]);
        s.ask("t4", Ask::InView);
        assert!(take_sent().is_empty(), "taken once");
        // Its showing ended (answered, cleared, replaced) before it was read.
        s.alert("t4", Alert::Blocked, false, Posted::Ask);
        let _ = take_sent();
        s.ask("t4", Ask::Over);
        assert_eq!(take_sent(), [Sent::Removed("ask-t4".into())]);
        // A terminal that waits for an answer and then finishes: two notifications, two ids, and the ask's stays.
        s.alert("t5", Alert::Blocked, false, Posted::Ask);
        s.alert("t5", Alert::Done, false, Posted::Status);
        let ids: Vec<String> = take_sent().into_iter().filter_map(|x| if let Sent::Notification { id, .. } = x { Some(id) } else { None }).collect();
        assert_eq!(ids, ["ask-t5", "agent-t5"]);
        assert_eq!(s.model.take_ask("t5").as_deref(), Some("ask-t5"), "still up");
    });
}
