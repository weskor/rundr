//! The ways into the Change view and what it does with a model: generating a walkthrough from the window (the library on a worker, with a
//! fake `claude` in a temp folder as the generator's whole `PATH`, over a real throwaway git worktree), the dialog that guards a file that
//! is there, every key that is bound doing nothing of the kind, the sidebar's two chip states, and "Newer commits available" with a refresh
//! that carries coverage and notes over.

use super::notes::Scope;
use super::rows::Row;
use super::tests::{git, runtime, scene, worktree};
use super::*;
use crate::state::{Overlay, Rundr};
use rune::{Runtime, Tx};
use rundr_explain::model::WalkthroughKind;
use serde_json::{Value, json};
use std::path::PathBuf;

#[path = "../../tests/common/fake_claude.rs"]
pub(crate) mod fake_claude;
use fake_claude::{Fake, Mode as Say, OmpMode, good_answer, is_alive, wait_for};

/// A window over a real worktree (three commits ahead of `origin/main`), its view loaded by the real loader and in Walkthrough mode, with a
/// fake `claude` (`claude` false: none on the generator's PATH) behind `generate_env`. The folder the worktree and the fake live in goes
/// when the window does, after every process the fake started has been killed.
struct Win {
    s: Rundr,
    wt: PathBuf,
    fake: Fake,
    _clean: crate::tmp::Tmp,
}

fn window(name: &str, claude: bool) -> Win {
    window_with(name, claude, false)
}

/// [`window`] with a fake `omp` next to the fake `claude` (`omp` true) as well; which one runs is the Settings' choice.
fn window_with(name: &str, claude: bool, omp: bool) -> Win {
    let (root, wt) = worktree(name);
    let mut s = scene(name, "change-review");
    s.model.space_mut("sp1").unwrap().folder = wt.to_string_lossy().into_owned();
    let loaded = load(&wt, &crate::settings::home_dir().join("explain")).unwrap();
    let mut v = ChangeView::ready(1, loaded, None);
    v.mode = Mode::Walkthrough;
    s.changes.insert("sp1".into(), v);
    s.ui.change.get_mut("sp1").unwrap().mode = Mode::Walkthrough;
    let fake = Fake::new(&root, claude);
    let fake = if omp { fake.with_omp() } else { fake };
    s.generate_env = Some(fake.env());
    Win { s, wt, fake, _clean: root }
}

fn view_of(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

/// Where the session's `walkthrough.json` is (or would be).
fn file_of(s: &Rundr) -> PathBuf {
    let explain = crate::settings::home_dir().join("explain");
    paths::session_dir_in(&explain, view_of(s).change.as_ref().unwrap()).unwrap().join(store::WALKTHROUGH_FILE)
}

/// `sha256sum` of the session's walkthrough file, or `None` when there is none.
fn sha_of(s: &Rundr) -> Option<String> {
    let out = std::process::Command::new("sha256sum").arg(file_of(s)).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).split_whitespace().next()?.to_owned())
}

impl Win {
    fn view(&self) -> &ChangeView {
        view_of(&self.s)
    }

    fn file(&self) -> PathBuf {
        file_of(&self.s)
    }

    fn sha(&self) -> Option<String> {
        sha_of(&self.s)
    }

    /// Writes a walkthrough file (the fixture's, titled `title`) as one already there, and has the view take it up.
    fn put_walkthrough(&mut self, title: &str) {
        let mut w = fixture::walkthrough();
        w.title = title.to_owned();
        store::save_walkthrough(self.file().parent().unwrap(), &w).unwrap();
        self.s.changes.get_mut("sp1").unwrap().install_walkthrough(Some(w));
    }

    fn answer(&self, title: &str) {
        let index = self.view().index.clone().unwrap();
        self.fake.set(Say::Answer(good_answer(&index, title).to_string()));
    }

    fn run(&mut self, name: &str, args: Value) -> Value {
        self.s.run_as(name, args, true, &mut Tx::default())
    }

    /// Polls the window (as the app's poll does) until nothing is being generated; false when 30 s pass first.
    fn finish(&mut self) -> bool {
        let mut now = 100.0;
        wait_for(30.0, || {
            now += 0.1;
            self.s.poll_change_at(now, &mut Tx::default());
            !self.s.changes["sp1"].generation.running()
        })
    }

    /// The toasts showing now, as `title: body`.
    fn toasts(&mut self) -> Vec<String> {
        self.s.pump_toasts(&mut Tx::default());
        self.s.shown_toasts().iter().map(|t| format!("{}: {}", t.title, t.body)).collect()
    }
}

fn confirm_of(s: &Rundr) -> Option<(&str, &str, &str, &Value)> {
    s.overlays.iter().find_map(|o| match o {
        Overlay::Confirm { title, action, command, args, .. } => Some((title.as_str(), action.as_str(), command.as_str(), args)),
        _ => None,
    })
}

// ---- generating ---------------------------------------------------------------------------------------------------------------

#[test]
fn without_a_walkthrough_the_command_runs_at_once_the_answer_is_written_and_the_player_opens_on_step_one() {
    let mut w = window("gen-ok", true);
    w.answer("Made in the window");
    assert!(!w.file().exists() && w.view().walkthrough.is_none());
    assert_eq!(w.run("change.generate", Value::Null)["ok"], true);
    assert!(w.s.overlays.is_empty(), "with no file there is no dialog");
    assert!(w.view().generation.running());
    assert!(w.finish());
    assert_eq!(w.fake.calls(), 1);
    let v = w.view();
    assert_eq!(v.walkthrough.as_ref().map(|x| x.title.as_str()), Some("Made in the window"));
    assert!(v.walkthrough.as_ref().is_some_and(|x| x.kind == WalkthroughKind::Walkthrough) && v.steps().len() == 3);
    assert!(v.mode == Mode::Walkthrough && v.walk.step == 0 && v.walk_ready(), "the player is on its first step");
    assert_eq!(w.s.ui.change["sp1"].mode, Mode::Walkthrough);
    let on_disk: rundr_explain::model::Walkthrough = serde_json::from_slice(&std::fs::read(w.file()).unwrap()).unwrap();
    assert_eq!(on_disk.title, "Made in the window");
    assert_eq!(w.toasts(), ["Walkthrough made with claude: Model claude-fake-1."], "a quiet toast names the CLI and the model that made it");
    assert!(w.fake.left_in_tmp().is_empty(), "{:?}", w.fake.left_in_tmp());
}

#[test]
fn the_run_says_which_phase_it_is_in_and_the_generator_was_asked_with_the_librarys_rules() {
    let mut w = window("gen-phase", true);
    w.fake.set(Say::Hang);
    w.run("change.generate", Value::Null);
    assert!(wait_for(20.0, || {
        w.s.poll_change_at(1.0, &mut Tx::default());
        w.fake.calls() == 1
    }));
    let seen: Vec<_> = w.view().generation.seen().unwrap().iter().map(|p| p.phase).collect();
    assert!(seen.starts_with(&[rundr_explain::generator::Phase::Resolve, rundr_explain::generator::Phase::Diff, rundr_explain::generator::Phase::Call]), "{seen:?}");
    // The library's own guards, which the app passes through: the prompt is on stdin and the model runs with every tool off and no session kept.
    assert!(w.fake.prompt().contains("hunk"), "the diff went to the model");
    let args = w.fake.args();
    for flag in ["-p", "--tools", "--strict-mcp-config", "--no-session-persistence"] {
        assert!(args.iter().any(|a| a == flag), "{flag} is in {args:?}");
    }
    w.run("change.generate", Value::Null);
    assert!(w.view().generation.running() && w.fake.calls() == 1, "a second press while one runs starts nothing");
    w.s.change_generate_cancel();
    assert!(w.finish());
}

#[test]
fn with_a_file_there_the_command_opens_the_dialog_and_nothing_runs_until_the_danger_button_confirms() {
    let mut w = window("gen-ask", true);
    w.put_walkthrough("The one that is there");
    w.answer("The new one");
    let before = w.sha().unwrap();
    assert_eq!(w.run("change.generate", Value::Null)["ok"], true);
    let (title, action, command, args) = confirm_of(&w.s).expect("a dialog");
    assert_eq!((title, action, command), ("Regenerate walkthrough?", "Regenerate", "change.generate"));
    assert_eq!(args["confirmed"], true);
    assert!(!w.view().generation.running() && w.fake.calls() == 0, "asking starts nothing");
    // Cancel: the dialog closes, nothing ran, the file is the same.
    w.s.close_overlay();
    assert_eq!((w.fake.calls(), w.sha()), (0, Some(before.clone())));
    // What the Danger button runs: the command with `confirmed`.
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.view().generation.running());
    assert!(w.finish());
    assert_eq!(w.fake.calls(), 1);
    assert_ne!(w.sha(), Some(before), "the new walkthrough replaced it");
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("The new one"));
    assert!(w.view().walk.step == 0 && w.view().walk_ready());
}

#[test]
fn a_file_that_appeared_since_the_view_loaded_is_not_replaced_without_the_dialog() {
    let mut w = window("gen-appeared", true);
    w.answer("Never written");
    // The view has no walkthrough, but a file is there (another window, or `rundr explain generate`).
    let mut other = fixture::walkthrough();
    other.title = "Written elsewhere".into();
    store::save_walkthrough(w.file().parent().unwrap(), &other).unwrap();
    let before = w.sha();
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(w.sha(), before, "the library refused to overwrite without force");
    assert_eq!(w.fake.calls(), 0, "and never started the model");
    assert!(confirm_of(&w.s).is_some(), "the person is asked, now that the file is known");
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Written elsewhere"));
}

#[test]
fn review_1_a_walkthrough_file_that_cannot_be_read_gives_one_toast_naming_it_and_never_starts_a_run() {
    use std::os::unix::fs::PermissionsExt;
    for kind in ["dangling link", "folder", "no permission"] {
        let mut w = window(&format!("gen-unreadable-{}", kind.replace(' ', "-")), true);
        w.answer("Never written");
        let file = w.file();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&file);
        let _ = std::fs::remove_file(&file);
        match kind {
            "dangling link" => std::os::unix::fs::symlink(file.with_file_name("nowhere.json"), &file).unwrap(),
            "folder" => std::fs::create_dir(&file).unwrap(),
            _ => {
                std::fs::write(&file, "{}").unwrap();
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
            }
        }
        w.run("change.generate", Value::Null);
        assert!(w.finish(), "{kind}: the run ends and is not started again");
        let mut tx = Tx::default();
        for i in 0..30 {
            w.s.poll_change_at(200.0 + f64::from(i), &mut tx);
        }
        assert!(!w.view().generation.running(), "{kind}: nothing is running");
        assert_eq!(w.fake.calls(), 0, "{kind}: the model was never asked");
        assert!(w.s.overlays.is_empty() && w.view().walkthrough.is_none(), "{kind}: nothing was installed, so nothing is asked");
        let said = w.toasts();
        assert_eq!(said.len(), 1, "{kind}: one toast, {said:?}");
        assert!(said[0].contains(&file.display().to_string()), "{kind}: it names the file: {said:?}");
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&file);
        let _ = std::fs::remove_file(&file);
    }
}

#[test]
fn review_1_a_view_opens_over_a_walkthrough_file_that_cannot_be_read_with_its_coverage_and_says_so() {
    let mut w = window("load-unreadable", true);
    let file = w.file();
    std::os::unix::fs::symlink(file.with_file_name("nowhere.json"), &file).unwrap();
    let root = crate::settings::home_dir().join("explain");
    let loaded = load(&w.wt, &root).unwrap();
    assert!(loaded.session.is_some() && loaded.warning.is_none(), "the session is opened: coverage and notes do not depend on the walkthrough");
    let id = w.view().load_id;
    w.s.change_loaded("sp1", id, Ok(loaded));
    assert!(w.view().walkthrough.is_none() && w.view().notes.dir().is_some(), "no walkthrough, and the view saves what is read");
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("The walkthrough file could not be read") && t.contains(&file.display().to_string())), "{said:?}");
    assert!(!said.iter().any(|t| t.starts_with("Coverage will not be saved")), "{said:?}");
    let _ = std::fs::remove_file(&file);
}

#[test]
fn no_cli_on_the_path_is_a_toast_naming_both_and_the_file_stays_byte_for_byte() {
    let mut w = window("gen-absent", false);
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let said = w.toasts();
    assert!(
        said.iter().any(|t| t.starts_with("Neither omp nor claude is on PATH") && t.contains("`omp` is not on PATH") && t.contains("`claude` is not on PATH") && t.contains("Install oh-my-pi") && t.contains("install Claude Code")),
        "{said:?}"
    );
    assert!(!w.file().exists(), "nothing was written");
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    assert_eq!(w.sha(), Some(before), "forced, and still untouched: a failed run writes nothing");
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"), "the old one is still shown");
}

#[test]
fn a_model_that_exits_with_an_error_is_a_toast_and_the_file_stays_byte_for_byte() {
    let mut w = window("gen-exit1", true);
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    w.fake.set(Say::Exit1);
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    assert_eq!(w.fake.calls(), 1);
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("claude stopped with an error") && t.contains("overloaded")), "{said:?}");
    assert_eq!(w.sha(), Some(before));
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"));
}

// ---- the model CLI and model of the Settings page ------------------------------------------------------------------------------

const OMP_MODEL: &str = "anthropic/claude-fake-1";

/// Settings: the CLI `cli` and the model `model`, as the Settings page would have written them.
fn choose(w: &mut Win, cli: crate::settings::ExplainCli, model: &str) {
    w.s.settings.explain_cli = cli;
    w.s.settings.explain_model = model.to_owned();
}

fn meta_of(w: &Win) -> (rundr_explain::model::Cli, Option<String>) {
    let on_disk: rundr_explain::model::Walkthrough = serde_json::from_slice(&std::fs::read(w.file()).unwrap()).unwrap();
    (on_disk.meta.cli, on_disk.meta.model)
}

#[test]
fn omp_chosen_in_settings_with_a_model_writes_the_walkthrough_and_the_run_says_which_cli_and_model_it_asks() {
    use crate::settings::ExplainCli;
    let mut w = window_with("gen-omp-ok", false, true);
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);

    // A run that is under way says who it asks, in the list and in the card's sentence.
    w.fake.omp_set(OmpMode::Hang);
    w.run("change.generate", Value::Null);
    assert!(wait_for(20.0, || {
        w.s.poll_change_at(1.0, &mut Tx::default());
        w.fake.omp_calls() == 1
    }));
    w.s.poll_change_at(1.1, &mut Tx::default());
    let labels: Vec<String> = w.view().generation.seen().unwrap().iter().map(generate::phase_label).collect();
    assert_eq!(labels.last().map(String::as_str), Some("Ask omp (anthropic/claude-fake-1)"), "{labels:?}");
    assert_eq!(genview::who(&w.s, w.view()), "omp (anthropic/claude-fake-1)");
    w.s.change_generate_cancel();
    assert!(w.finish());

    // Then one that is answered: omp's own flags, the diff on stdin, and the file says omp.
    let index = w.view().index.clone().unwrap();
    w.fake.omp_set(OmpMode::Answer(good_answer(&index, "Made by omp").to_string(), vec![]));
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(w.fake.omp_calls(), 2);
    let args = w.fake.omp_args();
    for flag in ["-p", "--no-tools", "--no-session", "--model=anthropic/claude-fake-1"] {
        assert!(args.iter().any(|a| a == flag), "{flag} is in {args:?}");
    }
    assert_eq!(args[args.iter().position(|a| a == "--mode").expect("--mode") + 1], "json");
    assert!(w.fake.omp_prompt().contains("hunk"), "the diff went to omp on stdin");
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Made by omp"));
    assert_eq!(meta_of(&w), (rundr_explain::model::Cli::Omp, Some(OMP_MODEL.to_owned())));
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("Generation cancelled")) && said.iter().any(|t| t.starts_with("Walkthrough made with omp: Model anthropic/claude-fake-1.")), "{said:?}");
    assert!(w.fake.left_in_tmp().is_empty(), "{:?}", w.fake.left_in_tmp());
}

#[test]
fn auto_asks_omp_first_even_when_claude_is_installed_and_falls_back_to_claude_saying_what_the_model_setting_did() {
    use crate::settings::ExplainCli;
    // Both installed, no model: omp, with its own default. Claude is not started.
    let mut w = window_with("gen-auto-omp-first", true, true);
    choose(&mut w, ExplainCli::Auto, "");
    let index = w.view().index.clone().unwrap();
    w.fake.omp_set(OmpMode::Answer(good_answer(&index, "Made by omp first").to_string(), vec![]));
    w.answer("Made by claude");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Made by omp first"));
    assert_eq!((meta_of(&w).0, w.fake.calls()), (rundr_explain::model::Cli::Omp, 0), "claude was not asked");

    // omp offers a tool in its probe: claude runs (with its own default: the setting was omp's), and the toast says both things.
    let mut w = window_with("gen-auto-fallback", true, true);
    choose(&mut w, ExplainCli::Auto, OMP_MODEL);
    w.fake.omp_probe_declares(&["report_issue"]);
    w.answer("Made by claude after omp");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Made by claude after omp"));
    assert_eq!((meta_of(&w).0, w.fake.omp_calls()), (rundr_explain::model::Cli::Claude, 0), "no diff went to omp");
    assert!(!w.fake.args().iter().any(|a| a.starts_with("--model")), "claude ran with its own default model: {:?}", w.fake.args());
    let said = w.toasts();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("Walkthrough made with claude: Model claude-fake-1."), "{said:?}");
    assert!(said[0].contains("omp still offers tools: report_issue") && said[0].contains("claude used its default model; the model setting applies to omp."), "{said:?}");

    // omp not installed, a model that is omp's: claude's default, and the toast says the setting applies to omp.
    let mut w = window_with("gen-omp-absent", true, false);
    choose(&mut w, ExplainCli::Auto, OMP_MODEL);
    w.answer("Made by claude, no omp");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(meta_of(&w).0, rundr_explain::model::Cli::Claude);
    let said = w.toasts();
    assert_eq!(said, ["Walkthrough made with claude: Model claude-fake-1. claude used its default model; the model setting applies to omp."]);

    // A claude model name with omp installed: omp runs with its own default, and says the setting applies to claude.
    let mut w = window_with("gen-omp-claude-model", true, true);
    choose(&mut w, ExplainCli::Auto, "sonnet");
    let index = w.view().index.clone().unwrap();
    w.fake.omp_set(OmpMode::Answer(good_answer(&index, "Made by omp").to_string(), vec![]));
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!((meta_of(&w).0, w.fake.calls()), (rundr_explain::model::Cli::Omp, 0));
    let said = w.toasts();
    assert!(said.len() == 1 && said[0].contains("the model setting sonnet applies to claude"), "{said:?}");

    // omp absent, a claude name: claude gets it, nothing to say.
    let mut w = window_with("gen-claude-model", true, false);
    choose(&mut w, ExplainCli::Auto, "sonnet");
    w.answer("Made by claude");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert!(w.fake.args().iter().any(|a| a == "--model=sonnet"), "{:?}", w.fake.args());
    assert_eq!(w.toasts(), ["Walkthrough made with claude: Model claude-fake-1."]);
}

#[test]
fn omp_with_no_model_in_settings_runs_the_users_own_default_and_without_one_the_toast_says_so_and_nothing_is_sent() {
    use crate::settings::ExplainCli;
    // No model in Settings: omp's own default (`omp config get modelRoles`), with its thinking level as --thinking.
    let mut w = window_with("gen-omp-default", false, true);
    choose(&mut w, ExplainCli::Omp, "");
    w.fake.omp_default(Some("anthropic/claude-fake-1:medium"));
    let index = w.view().index.clone().unwrap();
    w.fake.omp_set(OmpMode::Answer(good_answer(&index, "Made with the default").to_string(), vec![]));
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert_eq!(w.fake.omp_config_args(), "config get modelRoles --json");
    let args = w.fake.omp_args();
    assert!(args.iter().any(|a| a == "--model=anthropic/claude-fake-1") && args.iter().any(|a| a == "--thinking=medium"), "{args:?}");
    assert_eq!(meta_of(&w), (rundr_explain::model::Cli::Omp, Some(OMP_MODEL.to_owned())), "the model that ran is recorded");
    let said = w.toasts();
    assert_eq!(said, ["Walkthrough made with omp: Model anthropic/claude-fake-1."], "the toast names the CLI and the model that ran");

    // No default model set: the explicit omp says so, nothing is sent and the file stays.
    let mut w = window_with("gen-omp-nomodel", false, true);
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    choose(&mut w, ExplainCli::Omp, "");
    w.fake.omp_default(None);
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("The model setting cannot be used") && t.contains("omp has no default model") && t.contains("Choose a model in Settings")), "{said:?}");
    assert_eq!(w.fake.omp_calls(), 0);
    assert_eq!(w.sha(), Some(before));
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"));

    // A Claude model name with omp chosen is the same kind of mistake, and is told before anything runs.
    let mut w = window_with("gen-omp-claude-name", true, true);
    choose(&mut w, ExplainCli::Omp, "sonnet");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("The model setting cannot be used") && t.contains("Claude model name")), "{said:?}");
    assert_eq!((w.fake.omp_calls(), w.fake.calls()), (0, 0));
    choose(&mut w, ExplainCli::Claude, OMP_MODEL);
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("The model setting cannot be used") && t.contains("model for omp")), "{said:?}");
    assert_eq!((w.fake.omp_calls(), w.fake.calls()), (0, 0));
}

#[test]
fn omp_that_still_offers_tools_is_a_toast_naming_them_and_the_file_stays_byte_for_byte() {
    use crate::settings::ExplainCli;
    // The probe finds them: no diff is sent.
    let mut w = window_with("gen-omp-probe-tools", false, true);
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);
    w.fake.omp_probe_declares(&["report_issue", "mcp__basic_memory_delete_note"]);
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("omp still offers tools") && t.contains("omp still offers tools: report_issue, mcp__basic_memory_delete_note")), "{said:?}");
    assert_eq!(w.fake.omp_calls(), 0, "the diff was never sent");
    assert_eq!(w.sha(), Some(before.clone()));

    // The real run's events show one: the answer is discarded.
    let mut w = window_with("gen-omp-run-tools", false, true);
    w.put_walkthrough("Keep me");
    let before_run = w.sha().unwrap();
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);
    let index = w.view().index.clone().unwrap();
    w.fake.omp_set(OmpMode::Answer(good_answer(&index, "Must not be written").to_string(), vec!["bash"]));
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    assert_eq!(w.fake.omp_calls(), 1);
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("omp still offers tools") && t.contains("bash")), "{said:?}");
    assert_eq!(w.sha(), Some(before_run));
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"));
}

#[test]
fn omp_with_no_subscription_login_is_a_toast_that_says_to_log_in_and_sends_nothing() {
    use crate::settings::ExplainCli;
    let mut w = window_with("gen-omp-login", false, true);
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);
    w.fake.omp_accounts("none");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("omp is not logged in with a subscription") && t.contains("omp login")), "{said:?}");
    assert_eq!(w.fake.omp_calls(), 0);
    assert!(!w.file().exists(), "nothing was written");
}

#[test]
fn a_run_that_could_not_use_its_cli_leaves_the_whole_reason_on_the_card_with_try_again_and_choose_model() {
    use crate::settings::ExplainCli;
    let mut w = window_with("gen-card", false, true);
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);
    w.fake.omp_accounts("none");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let generate::machine::State::Failed(error) = &w.view().generation.state else { panic!("the view keeps why the run failed") };
    let text = error.explain();
    for needle in ["omp \u{b7} anthropic/claude-fake-1 could not be used", "no OAuth login for provider anthropic", "the agent directory", "Run `omp login anthropic`"] {
        assert!(text.contains(needle), "{needle:?} is missing from: {text}");
    }
    assert!(w.toasts().iter().any(|t| t.starts_with("omp is not logged in with a subscription") && t.contains(&text)), "the toast says the same, whole");
    // The card shows it, selectable, with the two buttons and without the "Generate walkthrough" of the card that has had no run.
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let elements = rt.elements();
    let (first, rest) = text.split_once('\n').map(|(f, r)| (f.to_owned(), r.trim().to_owned())).expect("the reason has more than a first line");
    let shown = elements.iter().find(|e| e.key.as_deref() == Some("generate-failure-reason")).expect("the reason is on the card");
    assert_eq!(shown.text.as_deref(), Some(first.as_str()), "the first line of the reason is on the card; the rest is behind Details");
    assert!(!elements.iter().any(|e| e.key.as_deref() == Some("generate-failure-details")), "the details are shut");
    let toggle = elements.iter().find(|e| e.key.as_deref() == Some("generate-failure-details-toggle")).expect("a Details button").rect;
    let (x, y) = (toggle[0] + toggle[2] / 2.0, toggle[1] + toggle[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let elements = rt.elements();
    let details = elements.iter().find(|e| e.key.as_deref() == Some("generate-failure-details")).expect("Details open the rest");
    assert_eq!(details.text.as_deref(), Some(rest.as_str()), "the first line and the details are the whole text");
    let labelled = |key: &str| elements.iter().filter(|e| e.key.as_deref() == Some(key)).count();
    assert_eq!((labelled("change-try-again"), labelled("change-choose-model"), labelled("change-generate")), (1, 1, 0));
    let button = |key: &str| elements.iter().find(|e| e.path.contains(&format!("{key}/")) && e.text.is_some()).and_then(|e| e.text.clone());
    assert_eq!((button("change-try-again").as_deref(), button("change-choose-model").as_deref()), (Some("Try again"), Some("Choose model\u{2026}")));
    // Selecting the text and copying it takes what is shown: the element is the kit's selectable text.
    assert!(elements.iter().any(|e| e.key.as_deref() == Some("generate-failure-reason") && e.role == "text"));
}

#[test]
fn try_again_starts_the_run_again_and_choose_model_is_the_settings_page_at_the_section() {
    use crate::settings::ExplainCli;
    let mut w = window_with("gen-again", false, true);
    choose(&mut w, ExplainCli::Omp, OMP_MODEL);
    w.fake.omp_accounts("none");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    assert!(matches!(w.view().generation.state, generate::machine::State::Failed(_)));
    // Logged in meanwhile: the button runs the same command the first press did, and it works now (nothing was kept of the failure).
    w.fake.omp_accounts("oauth");
    w.fake.omp_set(OmpMode::Answer(good_answer(w.view().index.as_ref().unwrap(), "Made after logging in").to_string(), vec![]));
    let mut rt = press_key(w.s, "change-try-again");
    let mut now = 100.0;
    assert!(
        wait_for(30.0, || {
            now += 0.1;
            rt.state.poll_change_at(now, &mut Tx::default());
            !rt.state.changes["sp1"].generation.running()
        }),
        "the run ended"
    );
    let v = &rt.state.changes["sp1"];
    assert!(matches!(v.generation.state, generate::machine::State::Idle) && v.walkthrough.as_ref().is_some_and(|x| x.title == "Made after logging in"), "the run left nothing to say and the walkthrough was made");
    assert_eq!(w.fake.omp_calls(), 1);
    drop(rt);
    // "Choose model…" runs `app.settings` with the section the page scrolls to.
    let mut w = window_with("gen-choose", false, true);
    let reply = w.run("app.settings", json!({ "section": crate::settings_page::models::SECTION }));
    assert!(reply.get("error").is_none(), "{reply}");
}

#[test]
fn cancelling_a_hung_model_kills_it_and_leaves_the_file_byte_for_byte() {
    let mut w = window("gen-cancel", true);
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    w.fake.set(Say::Hang);
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(wait_for(20.0, || {
        w.s.poll_change_at(1.0, &mut Tx::default());
        w.fake.calls() == 1
    }));
    let pid = w.fake.pids()[0];
    assert!(is_alive(pid));
    w.s.change_generate_cancel();
    assert!(w.finish());
    assert!(wait_for(10.0, || !is_alive(pid)), "the model's process is gone");
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("Generation cancelled")), "{said:?}");
    assert_eq!(w.sha(), Some(before));
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"));
}

#[test]
fn closing_the_view_and_quitting_both_stop_the_model() {
    for quit in [false, true] {
        let mut w = window(if quit { "gen-quit" } else { "gen-close" }, true);
        w.fake.set(Say::Hang);
        w.run("change.generate", Value::Null);
        assert!(wait_for(20.0, || {
            w.s.poll_change_at(1.0, &mut Tx::default());
            w.fake.calls() == 1
        }));
        let pid = w.fake.pids()[0];
        if quit {
            w.s.change_generate_stop_all();
        } else {
            w.s.close_change(&mut Tx::default());
        }
        assert!(!w.view().generation.running());
        assert!(wait_for(10.0, || !is_alive(pid)), "the model's process is gone after {}", if quit { "quitting" } else { "closing the view" });
        assert!(w.sha().is_none(), "nothing was written");
    }
}

#[test]
fn quitting_one_window_stops_its_own_model_and_not_a_model_another_window_in_the_process_is_running() {
    let hung = |w: &mut Win| {
        w.fake.set(Say::Hang);
        w.run("change.generate", Value::Null);
        assert!(wait_for(20.0, || {
            w.s.poll_change_at(1.0, &mut Tx::default());
            w.fake.calls() == 1
        }));
        w.fake.pids()[0]
    };
    let mut other = window("gen-other", true);
    let other_pid = hung(&mut other);
    let mut quitting = window("gen-quitting", true);
    let pid = hung(&mut quitting);
    quitting.s.change_generate_stop_all();
    assert!(wait_for(10.0, || !is_alive(pid)), "the quitting window's model is gone");
    // The other window's run is its own: still running, its model alive, until it is cancelled.
    for _ in 0..20 {
        other.s.poll_change_at(1.0, &mut Tx::default());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(other.view().generation.running() && is_alive(other_pid), "{:?}", other.toasts());
    other.s.change_generate_cancel();
    assert!(other.finish());
    assert!(other.toasts().iter().any(|t| t.starts_with("Generation cancelled")));
}

#[test]
fn an_answer_that_fails_its_checks_twice_keeps_the_file_and_says_why_and_without_a_file_it_writes_a_summary() {
    let mut w = window("gen-invalid", true);
    w.fake.set(Say::Answer(json!({ "title": "Nothing usable" }).to_string()));
    w.put_walkthrough("Keep me");
    let before = w.sha().unwrap();
    w.run("change.generate", json!({ "confirmed": true }));
    assert!(w.finish());
    assert_eq!(w.fake.calls(), 2, "one retry");
    assert_eq!(w.sha(), Some(before), "invalid output replaces nothing");
    let generate::machine::State::Kept { reasons } = &w.view().generation.state else { panic!("the state says the answer failed its checks over the walkthrough that was kept") };
    let reasons = reasons.clone();
    assert!(!reasons.is_empty(), "{reasons:?}");
    assert_eq!(w.view().walkthrough.as_ref().map(|x| x.title.as_str()), Some("Keep me"));
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("The walkthrough is unchanged")), "{said:?}");
    // The view says so, with the reasons.
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let notice: Vec<String> = rt.elements().iter().filter(|e| e.path.contains("generate-notice-body") && e.text.is_some()).filter_map(|e| e.text.clone()).collect();
    assert!(notice.iter().any(|t| t.contains("failed its checks")), "{notice:?}");
    assert!(notice.iter().any(|t| reasons.iter().any(|r| t == r)), "the reasons are listed: {notice:?}");
    drop(rt);
    // No file: the library writes the summary.
    let mut w2 = window("gen-invalid-none", true);
    w2.fake.set(Say::Answer(json!({ "title": "Nothing usable" }).to_string()));
    w2.run("change.generate", Value::Null);
    assert!(w2.finish());
    let v = w2.view();
    assert!(v.walkthrough.as_ref().is_some_and(|x| x.kind == WalkthroughKind::Summary) && v.steps().is_empty());
    assert!(matches!(v.generation.state, generate::machine::State::Summary { .. }));
    assert!(w2.file().is_file());
}

// ---- keys ---------------------------------------------------------------------------------------------------------------------

/// A `rune::KeyEvent` for a chord's label as `Keymap::listing` writes it (`j`, `Shift+G`, `Ctrl+D`, `Enter`, `Space`, `Right`).
pub(super) fn event_of(label: &str) -> rune::KeyEvent {
    let parts: Vec<String> = label.split('+').map(str::to_lowercase).collect();
    let (key, mods) = parts.split_last().expect("a key");
    let mut m = rune::Mods::default();
    for p in mods {
        match p.as_str() {
            "shift" => m.shift = true,
            "ctrl" => (m.ctrl, m.cmd) = (true, true),
            other => panic!("{label}: modifier {other}"),
        }
    }
    let key = match key.as_str() {
        "enter" => rune::Key::Enter,
        "escape" => rune::Key::Escape,
        "space" => rune::Key::Text(" ".into()),
        "left" => rune::Key::Left,
        "right" => rune::Key::Right,
        "up" => rune::Key::Up,
        "down" => rune::Key::Down,
        k if m.ctrl && k.chars().count() == 1 => rune::Key::Command(k.chars().next().unwrap()),
        k => rune::Key::Text(if m.shift { k.to_uppercase() } else { k.to_owned() }),
    };
    rune::KeyEvent { key, mods: m }
}

#[test]
fn no_bound_key_and_no_sequence_makes_a_walkthrough_or_sends_a_review_and_the_keymap_refuses_to_bind_either() {
    use crate::keys::{Keymap, Section};
    // Every binding of the keymap's change section, and of the whole keymap: none is a generation and none is the way into sending a review.
    let keymap = Keymap::defaults();
    let listing = keymap.listing();
    assert!(listing.iter().filter(|(s, ..)| *s == Section::Change).count() > 20);
    for (section, label, action) in &listing {
        assert!(!action.starts_with("change.generate"), "{label} in {section:?} is {action}");
        assert!(!action.starts_with("change.send"), "{label} in {section:?} is {action}");
    }
    // Every sequence the sequencer has fires an act, and no act is a generation: the acts are what each `change.*` command but the
    // generating ones name, so this is the whole of what a sequence can do.
    for (keys, act) in keys::BINDINGS {
        let mut seq = keys::Sequencer::default();
        let mut fired: Vec<keys::Act> = Vec::new();
        for k in *keys {
            fired.extend(seq.feed(k, 0.0).fired);
        }
        fired.extend(seq.lapse(10.0));
        assert_eq!(fired, vec![*act], "{keys:?}");
    }
    // A keys.json that binds either in any section is a problem, not a binding.
    for command in ["change.generate", "change.send"] {
        for section in ["change", "global", "terminal"] {
            let (map, problems) = Keymap::with_overrides(&format!(r#"{{"{section}": {{"x": "{command}"}}}}"#));
            assert!(problems.iter().any(|p| p.contains("never bound to a key")), "{section} {command}: {problems:?}");
            assert!(map.listing().iter().all(|(_, _, a)| !a.starts_with(command)), "{section} {command}: nothing was bound");
        }
    }
}

#[test]
fn pressing_every_bound_key_and_every_sequence_in_both_modes_starts_no_run_and_leaves_the_file_alone() {
    use crate::keys::{Keymap, Section};
    let mut w = window("gen-keys", true);
    w.put_walkthrough("Keep me");
    w.answer("Never asked for");
    let before = w.sha().unwrap();
    let bound: Vec<String> = Keymap::defaults().listing().into_iter().filter(|(s, ..)| *s == Section::Change).map(|(_, label, _)| label).collect();
    let mut tx = Tx::default();
    let mut now = 0.0;
    let mut used = 0usize;
    for mode in [Mode::Walkthrough, Mode::Review] {
        // The plain keys, the ones the user named included: g, G (Shift+G), and g g.
        let mut presses: Vec<Vec<rune::KeyEvent>> = bound.iter().map(|l| vec![event_of(l)]).collect();
        presses.push(vec![event_of("g")]);
        presses.push(vec![event_of("Shift+G")]);
        presses.push(vec![event_of("g"), event_of("g")]);
        // Every sequence there is.
        presses.extend(keys::BINDINGS.iter().map(|(keys, _)| keys.iter().map(|k| event_of(if *k == "space" { "Space" } else { k })).collect()));
        for keys in presses {
            // The view is open, in front, in `mode`, with nothing over it.
            w.s.open_change(None, &mut tx).unwrap();
            let v = w.s.changes.get_mut("sp1").unwrap();
            v.mode = mode;
            v.reset_layers();
            v.search.open = false;
            w.s.overlays.clear();
            for ev in &keys {
                now += 0.01;
                w.s.poll_change_at(now, &mut tx);
                used += usize::from(w.s.change_key(ev, &mut tx));
            }
            now += 1.0;
            w.s.poll_change_at(now, &mut tx);
            assert!(!w.s.changes["sp1"].generation.running(), "{keys:?} in {mode:?} started a run");
            assert!(confirm_of(&w.s).is_none(), "{keys:?} in {mode:?} opened the dialog");
            assert_eq!(w.fake.calls(), 0, "{keys:?} in {mode:?} asked a model");
            assert_eq!(w.sha(), Some(before.clone()), "{keys:?} in {mode:?} changed the file");
        }
    }
    // The presses were real: the view took most of them (a key it has nothing to do with, `n` with no search, is the only kind it hands back).
    assert!(used > 60, "{used} presses were used by the view");
}

// ---- the chip ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_linked_worktree_with_work_for_its_target_and_no_session_has_the_quiet_review_chip_and_a_session_has_its_figure() {
    let mut s = scene("chips", "change-chips");
    assert_eq!(s.change_entry("sp1"), Some(Entry::Review), "a worktree with commits its target lacks, no session yet");
    assert!(matches!(s.change_entry("sp2"), Some(Entry::Figure(t)) if (t.lines_seen, t.lines_total) == (12, 40)), "the other has the figure of its session");
    // The sidebar's ahead number is the tracking branch's: a pushed branch has none ahead and still has work to review.
    s.model.folder_info.get_mut("t1").unwrap().ahead = 0;
    assert_eq!(s.change_entry("sp1"), Some(Entry::Review), "pushed: ahead 0, and the chip is there");
    // Nothing to review is what the probe found (no commits its target lacks), whatever the tracking branch says ...
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: None, figure: None });
    s.model.folder_info.get_mut("t1").unwrap().ahead = 3;
    assert_eq!(s.change_entry("sp1"), None, "unread, or nothing to review: the slot stays empty rather than flicker");
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: Some(false), figure: None });
    // ... nor another machine ...
    s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
    assert_eq!(s.change_entry("sp1"), None);
    s.model.space_mut("sp1").unwrap().machine = None;
    // ... nor a checkout that is not a linked worktree ...
    s.model.folder_info.get_mut("t1").unwrap().linked = false;
    assert_eq!(s.change_entry("sp1"), None);
    s.model.folder_info.get_mut("t1").unwrap().linked = true;
    // ... nor when a session exists with nothing to read, nor once the view has been made.
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: Some(true), figure: None });
    assert_eq!(s.change_entry("sp1"), None, "a session with nothing to read has no chip");
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: Some(false), figure: None });
    s.changes.insert("sp1".into(), ChangeView::new(1));
    assert_eq!(s.change_entry("sp1"), None);
}

#[test]
fn a_chip_is_read_for_a_pushed_branch_and_again_only_after_its_folder_was_looked_at() {
    let mut s = scene("chips-looks", "change-chips");
    s.change_chips.clear();
    let folder = s.folder_for("sp1");
    // A pushed branch has nothing ahead of its tracking branch; it is read all the same.
    s.model.folder_info.get_mut("t1").unwrap().ahead = 0;
    let wants = |s: &Rundr| s.chips_to_read().into_iter().filter(|(id, ..)| id == "sp1").collect::<Vec<_>>();
    assert_eq!(wants(&s), [("sp1".to_owned(), folder.clone(), 0)], "no chip yet: read it, whatever ahead says");
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: Some(false), figure: None });
    assert!(wants(&s).is_empty(), "read for this look: nothing to do");
    // A look at the folder (a commit, a checkout, a fetch moved the repository) makes it stale ...
    *s.change_looks.entry(folder.clone()).or_default() += 1;
    assert_eq!(wants(&s), [("sp1".to_owned(), folder.clone(), 1)]);
    // ... a look at another folder does not, and neither does the sidebar's ahead number moving (a push).
    s.change_chips.insert("sp1".into(), Chip { look: 1, session: Some(false), figure: None });
    *s.change_looks.entry("/elsewhere".into()).or_default() += 1;
    s.model.folder_info.get_mut("t1").unwrap().ahead = 2;
    assert!(wants(&s).is_empty());
    // A space on another machine is never read.
    s.change_chips.clear();
    s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
    assert!(wants(&s).is_empty());
}

#[test]
fn the_sidebar_draws_the_review_chip_for_a_pushed_branch_with_nothing_ahead_of_its_tracking_branch() {
    let mut s = scene("chip-pushed", "change-chips");
    s.model.folder_info.get_mut("t1").unwrap().ahead = 0;
    let mut rt = runtime(s, (1000.0, 640.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let elements = rt.elements();
    let chip = elements.iter().find(|e| e.key.as_deref() == Some("change-chip-sp1")).expect("the chip is drawn with ahead 0");
    assert_eq!(chip.label.as_deref(), Some("Open changes"));
    assert!(elements.iter().any(|e| e.path.contains("change-chip-sp1/") && e.key.as_deref() == Some("chip-ring")), "an empty ring: nothing is seen yet");
}

/// What pressing the element `key` does to a window drawn from `scene`: the window after the press and the frames after it.
fn press_key(s: Rundr, key: &str) -> Runtime<Rundr> {
    let mut rt = runtime(s, (1000.0, 640.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let at = rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect;
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

#[test]
fn pressing_the_review_chip_or_a_space_s_chip_opens_that_space_s_view_not_the_selected_one() {
    for (chip, other) in [("sp1", "sp2"), ("sp2", "sp1")] {
        let mut s = scene(&format!("chip-{chip}"), "change-chips");
        s.model.active = Some(other.to_owned());
        assert!(s.ui.change.is_empty() && s.change_front().is_none());
        let rt = press_key(s, &format!("change-chip-{chip}"));
        let s = &rt.state;
        assert_eq!(s.model.active.as_deref(), Some(chip), "the space of the chip is the one shown");
        assert_eq!(s.change_front(), Some(chip), "and its view is the one in front");
        assert!(s.ui.change.get(other).is_none_or(|u| !u.open), "the selected one got no view");
    }
}

#[test]
fn the_space_menu_s_open_change_and_the_command_open_the_view_of_the_space_they_name() {
    // The menu's item runs `change.open` for its own row (`views::sidebar::space_menu`): the same command with that space, whichever is selected.
    let mut s = scene("menu", "change-chips");
    s.model.active = Some("sp2".into());
    let answer = s.run_as("change.open", json!({ "space": "sp1" }), true, &mut Tx::default());
    assert_eq!(answer["ok"], true);
    assert_eq!((s.model.active.as_deref(), s.change_front()), (Some("sp1"), Some("sp1")));
    // With no space named it is the selected one (the palette's "Open change" and its key).
    s.close_change(&mut Tx::default());
    s.model.active = Some("sp2".into());
    s.run_as("change.open", Value::Null, true, &mut Tx::default());
    assert_eq!(s.change_front(), Some("sp2"));
    // The palette lists it and the key is bound.
    assert!(crate::commands::palette_entries().iter().any(|(label, action)| label == "Open changes" && action == "change.open"));
    assert!(crate::keys::Keymap::defaults().listing().iter().any(|(_, _, a)| a == "change.open"));
    // A space on another machine has no view to open.
    s.close_change(&mut Tx::default());
    s.changes.clear();
    s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
    s.run_as("change.open", json!({ "space": "sp1" }), true, &mut Tx::default());
    assert!(!s.changes.contains_key("sp1"), "nothing is loaded for it");
}

// ---- newer commits -------------------------------------------------------------------------------------------------------------

#[test]
fn a_commit_after_the_load_raises_the_notice_and_refreshing_carries_coverage_and_notes_over_and_lists_the_orphan() {
    let mut w = window("refresh", true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    // Read the first hunk of a.rs (marked), and write a note on it and one on b.rs's hunk.
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let index = v.index.clone().unwrap();
        let a = index.files.iter().position(|f| f.path == "a.rs").unwrap();
        let b = index.files.iter().position(|f| f.path == "b.rs").unwrap();
        v.cursor = v.rows.iter().position(|r| *r == Row::Hunk { f: a as u32, h: 0 }).unwrap();
        v.mark(false, 1.0, &mut rune::Tx::default()).unwrap();
        v.notes.commit(&index.files[a], &index.files[a].hunks[0], Scope::Hunk, None, "stays anchored", 1.0);
        v.notes.commit(&index.files[b], &index.files[b].hunks[0], Scope::Hunk, None, "loses its hunk", 1.0);
        assert!(v.total().lines_seen > 0);
        assert!(v.range.newer().is_none());
    }
    let (old_head, seen) = {
        let v = w.view();
        (v.change.as_ref().unwrap().head.clone(), v.total().lines_seen)
    };
    // Nothing happened yet: the look finds the same range, and no notice shows.
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    w.s.change_newer_checked("sp1", id, rundr_explain::change::for_space(&folder).map_err(|e| e.message().to_owned()));
    assert!(w.view().range.newer().is_none() && !w.view().range.is_checking());
    // A commit lands: b.rs grows, so its hunk is another hunk; a.rs is as it was.
    std::fs::write(w.wt.join("b.rs"), "fn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    assert!(w.s.begin_check_newer("sp1").is_none(), "one look at a time");
    w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    let newer = w.view().range.newer().cloned().expect("the notice is up");
    assert_eq!(newer.commits, 4);
    assert_ne!(newer.head, old_head);
    assert_eq!(w.view().change.as_ref().unwrap().head, old_head, "the view still has the range it pinned: nothing refreshed on its own");
    // The header says so, and offers the button.
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let said = |rt: &Runtime<Rundr>, key: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text.clone());
    assert_eq!(said(&rt, "change-newer-text").as_deref(), Some("Newer commits"));
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("change-refresh")), "the button is in the popover, which is closed");
    rt.state.change_notices_open_act();
    rt.invalidate();
    frames(&mut rt);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("change-refresh") && e.label.as_deref() == Some("Refresh") && e.path.contains("change-notices")));
    rt.state.change_notices_close();
    // Refresh: the new range, read as a first load reads it, with what was done carried into its session.
    let s = &mut rt.state;
    let job = s.begin_refresh().unwrap();
    assert!(s.begin_refresh().is_err(), "once");
    let loaded = job.run();
    s.change_refreshed(&job.space, job.load_id, loaded, 5.0);
    let v = view_of(s);
    assert_eq!(v.change.as_ref().unwrap().head, newer.head);
    assert!(v.range.newer().is_none() && !v.range.is_refreshing());
    assert_eq!(v.mode, Mode::Review);
    assert_eq!(v.total().lines_seen, seen, "the coverage of the hunk that did not change is carried over, and b.rs's hunk had none");
    assert_eq!(v.change.as_ref().unwrap().commits.len(), 4);
    let listed = v.listed_notes();
    assert_eq!(listed.len(), 2, "both notes are kept");
    let anchored: Vec<bool> = listed.iter().map(|n| !v.note_unanchored(*n)).collect();
    assert_eq!(anchored, [true, false], "the orphan comes last and is unanchored");
    assert_eq!(v.notes.get(listed[1]).unwrap().body, "loses its hunk");
    // The export lists it under Unanchored.
    let md = rundr_explain::notes::notes_to_markdown(v.change.as_ref().unwrap(), v.index.as_ref().unwrap(), &v.notes.file());
    assert!(md.contains("## Unanchored") && md.contains("loses its hunk"), "{md}");
    // It is written: the new session on disk has both notes and the one hunk's coverage.
    let dir = file_of(s).parent().unwrap().to_owned();
    assert_eq!(store::load_notes(&dir).unwrap().notes.len(), 2);
    assert_eq!(store::load_coverage(&dir).unwrap().hunks.len(), 1);
}

#[test]
fn a_refresh_over_a_commit_that_edits_one_viewed_file_shows_it_changed_and_open_and_keeps_the_other_ticked_and_folded() {
    use rundr_explain::coverage::Tick;
    let mut w = window("refresh-ticks", true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    let (a, b) = {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (a, b) = (v.diff.file_index("a.rs").unwrap(), v.diff.file_index("b.rs").unwrap());
        // The box (or M) on each file's header: every hunk marked, the file folded.
        for f in [a, b] {
            v.cursor = v.rows.iter().position(|r| *r == Row::File(f as u32)).unwrap();
            v.mark(true, 1.0, &mut Tx::default()).unwrap();
            assert_eq!(v.tick(f), Some(Tick::Viewed));
            assert!(v.diff.collapsed(f));
        }
        assert_eq!((v.cover.summary().files_viewed, v.cover.summary().files_total), (2, 2));
        (a, b)
    };
    // A commit edits b.rs and leaves a.rs alone; the notice is up; refresh.
    std::fs::write(w.wt.join("b.rs"), "fn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    assert!(w.view().range.newer().is_some());
    let job = w.s.begin_refresh().unwrap();
    let loaded = job.run();
    w.s.change_refreshed(&job.space, job.load_id, loaded, 5.0);
    let v = view_of(&w.s);
    assert_eq!(v.change.as_ref().unwrap().commits.len(), 4);
    let (a, b) = (v.diff.file_index("a.rs").unwrap_or(a), v.diff.file_index("b.rs").unwrap_or(b));
    assert_eq!((v.tick(a), v.diff.collapsed(a)), (Some(Tick::Viewed), true), "a.rs: the same hunks, still ticked and folded");
    assert_eq!((v.tick(b), v.diff.collapsed(b)), (Some(Tick::Changed), false), "b.rs: pushed to since it was viewed: not ticked, and open");
    let s = v.cover.summary().clone();
    assert_eq!((s.files_viewed, s.files_changed, s.files_total), (1, 1, 2));
    // What the window draws: the badge on b.rs's header (its tooltip says why), none on a.rs's, and the count in the header.
    let mut rt = runtime(w.s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let els = rt.elements();
    let badge = |f: usize| els.iter().filter(|e| e.key.as_deref() == Some("changed") && e.path.contains(&format!("/f{f}/"))).count();
    assert_eq!((badge(a), badge(b)), (0, 1));
    let badge = els.iter().find(|e| e.key.as_deref() == Some("changed")).unwrap();
    assert_eq!(badge.help.as_deref(), Some("Pushed to since you viewed it"));
    let counted = els.iter().find(|e| e.key.as_deref() == Some("change-files-viewed")).and_then(|e| e.text.clone());
    assert_eq!(counted.as_deref(), Some("1 of 2 files viewed \u{b7} 1 updated"));
    // On disk, in the new session's folder: both files are recorded, b.rs with the digest it was viewed with, which is not the file's now.
    let s = &mut rt.state;
    s.change_flush(true);
    let v = view_of(s);
    let dir = paths::session_dir_in(&crate::settings::home_dir().join("explain"), v.change.as_ref().unwrap()).unwrap();
    let stored = store::load_coverage(&dir).unwrap();
    let now = |path: &str| rundr_explain::coverage::file_digest(v.index.as_ref().unwrap().files.iter().find(|f| f.path == path).unwrap());
    assert_eq!(stored.files.keys().map(String::as_str).collect::<Vec<_>>(), ["a.rs", "b.rs"]);
    assert_eq!(stored.files["a.rs"].digest, now("a.rs"));
    assert_ne!(stored.files["b.rs"].digest, now("b.rs"));
    // Ticking b.rs again clears the badge.
    let v = s.changes.get_mut("sp1").unwrap();
    v.tick_file(b, 9.0, &mut Tx::default()).unwrap();
    assert_eq!((v.tick(b), v.diff.collapsed(b), v.cover.summary().files_changed), (Some(Tick::Viewed), true, 0));
}

#[test]
fn a_refresh_that_fails_over_a_look_that_was_out_leaves_the_view_able_to_look_again() {
    let mut w = window("refresh-failed-over-look", true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    std::fs::write(w.wt.join("b.rs"), "fn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    assert!(w.view().range.newer().is_some());
    // A second look is out when Refresh is pressed: the refresh's load is the current one, so that look's answer is dropped and never clears anything.
    let (folder, stale) = w.s.begin_check_newer("sp1").unwrap();
    let job = w.s.begin_refresh().unwrap();
    w.s.change_newer_checked("sp1", stale, refresh::newer_of(&folder));
    w.s.change_refreshed(&job.space, job.load_id, Err("the repository is busy".into()), 5.0);
    assert!(w.view().range.newer().is_some(), "the notice stays: the range is still behind");
    assert!(!w.view().range.is_refreshing() && !w.view().range.is_checking());
    assert!(w.s.begin_check_newer("sp1").is_some(), "and the view looks at the repository again");
}

#[test]
fn a_push_does_not_raise_the_newer_commits_notice_and_a_new_commit_or_a_moved_merge_base_does() {
    let mut w = window("refresh-push", true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    let pinned = w.view().change.clone().unwrap();
    assert_eq!((pinned.commits.len(), pinned.against.as_deref()), (3, Some("origin/main")));
    let look = |w: &mut Win| {
        let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
        w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
        w.view().range.newer().cloned()
    };
    // Pushing the branch (and making its remote copy its upstream) moves the upstream and nothing else: same HEAD, same target, same range.
    git(&w.wt, &["push", "-u", "origin", "feature"]);
    assert_eq!(git(&w.wt, &["rev-list", "--count", "@{upstream}..HEAD"]).trim(), "0");
    assert!(look(&mut w).is_none(), "a push is no newer commits");
    // The target taking the branch's first commit (a fast-forward merge, pushed and fetched) moves the merge base while HEAD stays.
    let main = w.wt.parent().unwrap().join("main");
    git(&main, &["fetch", "origin", "feature"]);
    git(&main, &["merge", "--ff-only", "FETCH_HEAD~2"]);
    git(&main, &["push", "origin", "HEAD:main"]);
    git(&w.wt, &["fetch", "origin"]);
    let moved = look(&mut w).expect("the merge base moved");
    assert_eq!((moved.commits, &moved.head, moved.base == pinned.base), (2, &pinned.head, false));
    // A new commit is newer commits too.
    std::fs::write(w.wt.join("b.rs"), "fn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let committed = look(&mut w).expect("a new commit");
    assert_eq!((committed.commits, committed.head == pinned.head), (3, false));
}

// ---- review fixes: what is done while a refresh loads, and two views of one session ---------------------------------------------------

/// A commit lands that rewrites b.rs's hunk, the notice is up, and the refresh has begun: what a person does now is done in the old range's view.
fn refreshing(name: &str) -> (Win, refresh::Refresh) {
    let mut w = window(name, true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    std::fs::write(w.wt.join("b.rs"), "fn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    let job = w.s.begin_refresh().unwrap();
    (w, job)
}

/// The kit's file number of `path` and the index's first hunk of it.
fn first_hunk(v: &ChangeView, path: &str) -> (u32, rundr_explain::model::DiffFile, rundr_explain::model::Hunk) {
    let index = v.index.as_ref().unwrap();
    let file = index.files.iter().find(|f| f.path == path).unwrap().clone();
    let hunk = file.hunks[0].clone();
    (v.diff.file_index(path).unwrap() as u32, file, hunk)
}

#[test]
fn review_3_what_is_marked_and_noted_while_the_refresh_loads_is_in_the_new_range_and_on_disk() {
    let (mut w, job) = refreshing("refresh-edits");
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (f, file, hunk) = first_hunk(v, "a.rs");
        // A hunk read and a note written after the refresh began (the view stays usable while it loads).
        v.cursor = v.rows.iter().position(|r| *r == Row::Hunk { f, h: 0 }).unwrap();
        v.mark(false, 1.0, &mut rune::Tx::default()).unwrap();
        v.notes.commit(&file, &hunk, Scope::Hunk, None, "typed while it loaded", 1.0);
        assert!(v.cover.unsaved() && v.notes.unsaved(), "not on disk yet: inside the debounce");
    }
    let loaded = job.run();
    w.s.change_refreshed(&job.space, job.load_id, loaded, 1.05);
    let v = w.view();
    assert_eq!(v.change.as_ref().unwrap().commits.len(), 4, "the new range is showing");
    let (_, _, hunk) = first_hunk(v, "a.rs");
    assert!(v.cover.file().hunks[&hunk.id].marked, "the hunk read meanwhile is read in the new range");
    assert!(v.notes.all().iter().any(|n| n.body == "typed while it loaded"), "and so is the note");
    let dir = file_of(&w.s).parent().unwrap().to_owned();
    assert!(store::load_coverage(&dir).unwrap().hunks[&hunk.id].marked, "written at once, not left to a debounce that the old range would have owned");
    assert!(store::load_notes(&dir).unwrap().notes.iter().any(|n| n.body == "typed while it loaded"));
    assert!(!v.cover.unsaved() && !v.notes.unsaved());
}

#[test]
fn review_3_a_half_typed_note_on_a_hunk_that_is_still_there_is_open_again_with_its_text_after_the_refresh() {
    let (mut w, job) = refreshing("refresh-composer");
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (f, _, _) = first_hunk(v, "a.rs");
        v.compose_open(super::note::Target::Lines { f, h: 1, start: 3, end: 3 }, None);
    }
    w.s.change_note_edit = rune::TextEdit::new("half a thought");
    let loaded = job.run();
    w.s.change_refreshed(&job.space, job.load_id, loaded, 2.0);
    let v = w.view();
    let compose = v.compose.expect("the composer is open again");
    let (f, _, _) = first_hunk(v, "a.rs");
    assert!(matches!(compose.target, super::note::Target::Lines { f: cf, h: 1, start: 3, end: 3 } if cf == f), "{compose:?}");
    assert_eq!(w.s.change_note_edit.text, "half a thought", "what was typed is still in the input");
    assert_eq!(v.notes.count(), 0, "nothing was saved: it is still being written");
}

#[test]
fn review_3_a_half_typed_note_on_a_hunk_the_new_commits_rewrote_is_saved_as_an_unanchored_note_and_says_so() {
    let (mut w, job) = refreshing("refresh-composer-gone");
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (f, _, _) = first_hunk(v, "b.rs");
        v.compose_open(super::note::Target::Hunk { f, h: 0 }, None);
    }
    w.s.change_note_edit = rune::TextEdit::new("about the old b.rs");
    let loaded = job.run();
    w.s.change_refreshed(&job.space, job.load_id, loaded, 2.0);
    let v = w.view();
    assert!(v.compose.is_none() && w.s.change_note_edit.text.is_empty());
    let listed = v.listed_notes();
    assert_eq!(listed.len(), 1, "the text is a note");
    assert!(v.note_unanchored(listed[0]) && v.notes.get(listed[0]).unwrap().body == "about the old b.rs");
    let dir = file_of(&w.s).parent().unwrap().to_owned();
    assert_eq!(store::load_notes(&dir).unwrap().notes.len(), 1, "and it is on disk");
    let said = w.toasts();
    assert!(said.iter().any(|t| t.starts_with("Your note was kept")), "{said:?}");
}

#[test]
fn review_4_two_views_of_one_worktree_share_one_coverage_and_one_set_of_notes_so_a_write_keeps_both_views_edits() {
    let mut w = window("two-views", true);
    let root = crate::settings::home_dir().join("explain");
    // A second space on the same worktree, loaded the way the first was.
    w.s.changes.insert("sp2".into(), ChangeView::ready(2, load(&w.wt, &root).unwrap(), None));
    let (f, file, hunk0) = first_hunk(w.view(), "a.rs");
    let hunk1 = file.hunks[1].clone();
    w.s.changes.get_mut("sp1").unwrap().notes.commit(&file, &hunk0, Scope::Hunk, None, "n1 from the first space", 1.0);
    // The second space's own copy would not have had it: it has it now, and adds its own.
    assert_eq!(w.s.changes["sp2"].notes.count(), 1);
    w.s.changes.get_mut("sp2").unwrap().notes.commit(&file, &hunk1, Scope::Hunk, None, "n2 from the second space", 1.1);
    {
        let v = w.s.changes.get_mut("sp2").unwrap();
        v.cursor = v.rows.iter().position(|r| *r == Row::Hunk { f, h: 0 }).unwrap();
        v.mark(false, 1.2, &mut rune::Tx::default()).unwrap();
    }
    assert!(w.s.changes["sp1"].cover.file().hunks[&hunk0.id].marked, "what the second space read, the first shows");
    // The first space is the one that writes (a poll of the window past the debounce), as the quit hook does for every view.
    w.s.change_flush(true);
    let dir = file_of(&w.s).parent().unwrap().to_owned();
    let mut bodies: Vec<String> = store::load_notes(&dir).unwrap().notes.into_iter().map(|n| n.body).collect();
    bodies.sort();
    assert_eq!(bodies, ["n1 from the first space", "n2 from the second space"], "neither space deleted the other's note");
    assert!(store::load_coverage(&dir).unwrap().hunks[&hunk0.id].marked);
}

#[test]
fn review_2_a_save_that_fails_is_tried_again_on_the_next_tick_and_again_when_the_view_closes_with_one_toast_per_streak() {
    use std::os::unix::fs::PermissionsExt;
    let mut w = window("save-retry", true);
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    let dir = file_of(&w.s).parent().unwrap().to_owned();
    let set_mode = |mode: u32| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    let mut tx = Tx::default();
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (f, _, _) = first_hunk(v, "a.rs");
        v.cursor = v.rows.iter().position(|r| *r == Row::Hunk { f, h: 0 }).unwrap();
        set_mode(0o555);
        v.mark(false, 1.0, &mut rune::Tx::default()).unwrap();
    }
    for i in 0..12 {
        w.s.poll_change_at(1.2 + 0.2 * f64::from(i), &mut tx);
    }
    let failures = |w: &mut Win| w.toasts().iter().filter(|t| t.starts_with("Could not save coverage")).count();
    assert_eq!(failures(&mut w), 1, "a dozen ticks that failed said so once");
    assert!(!dir.join(store::COVERAGE_FILE).exists() && w.view().cover.unsaved());
    // The folder is writable again: the next tick that is due writes it.
    set_mode(0o755);
    w.s.poll_change_at(10.0, &mut tx);
    assert!(store::load_coverage(&dir).unwrap().hunks.values().any(|e| e.marked) && !w.view().cover.unsaved());
    // Closing the view while the disk is failing again: the write is tried, and still wanted afterwards.
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        let (f, _, _) = first_hunk(v, "a.rs");
        v.cursor = v.rows.iter().position(|r| *r == Row::Hunk { f, h: 1 }).unwrap();
        v.mark(false, 11.0, &mut rune::Tx::default()).unwrap();
    }
    set_mode(0o555);
    w.s.close_change(&mut tx);
    w.s.change_flush(true);
    assert!(w.view().cover.unsaved(), "not forgotten");
    set_mode(0o755);
    w.s.change_flush(true);
    assert_eq!(store::load_coverage(&dir).unwrap().hunks.values().filter(|e| e.marked).count(), 2, "retried at close or quit");
}

// ---- a walkthrough that outlives its range --------------------------------------------------------------------------------------

/// The window's walkthrough is made for the worktree's range (the fake model: three steps, on `a.rs`'s two hunks and `b.rs`'s one), step one is read, then one
/// commit edits the first line of `b.rs` (the one excerpt of step three) and leaves `a.rs` alone, and the view refreshes. What it holds then is the copy carried
/// into the new range. Returns the window, the head the walkthrough was written for, the original file's bytes and its path.
fn after_a_push(name: &str) -> (Win, String, Vec<u8>, PathBuf) {
    let mut w = window(name, true);
    w.answer("Written for the first range");
    w.run("change.generate", Value::Null);
    assert!(w.finish());
    let original = w.file();
    let old_head = w.view().change.as_ref().unwrap().head.clone();
    let bytes = std::fs::read(&original).unwrap();
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        assert!(v.mark_step(0, 1.0), "step one's lines are read");
        assert_eq!(v.check_of(0), steps::Check::Done);
    }
    std::fs::write(w.wt.join("b.rs"), "fn bee() {}\nfn c() {}\n").unwrap();
    git(&w.wt, &["commit", "-am", "four"]);
    let (folder, id) = w.s.begin_check_newer("sp1").unwrap();
    w.s.change_newer_checked("sp1", id, refresh::newer_of(&folder));
    let job = w.s.begin_refresh().unwrap();
    let loaded = job.run();
    w.s.change_refreshed(&job.space, job.load_id, loaded, 5.0);
    (w, old_head, bytes, original)
}

fn said(rt: &Runtime<Rundr>, key: &str) -> Option<String> {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text.clone())
}

/// Draws a few frames of the window, after what the test did to its state (the runtime draws again only when told).
fn frames(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn a_refresh_carries_the_walkthrough_refitted_with_the_live_excerpts_and_their_coverage_and_leaves_the_original_alone() {
    let (w, old_head, bytes, original) = after_a_push("stale-carry");
    let v = w.view();
    let carried = v.walkthrough.as_ref().expect("the range has a walkthrough again");
    assert!(carried.is_stale() && carried.kind == WalkthroughKind::Walkthrough);
    assert_eq!((carried.excerpt_total(), carried.stale_excerpts()), (3, 1), "b.rs's first line changed under step three's excerpt");
    assert_eq!(carried.meta.stale_from.as_ref().map(|f| f.head.as_str()), Some(old_head.as_str()));
    assert_eq!(carried.title, "Written for the first range");
    assert_ne!(w.file(), original, "it is in the new range's session");
    // The live excerpts are re-anchored on the new diff, and what was read of them is carried by the hunk's id.
    assert_eq!((v.check_of(0), v.check_of(1), v.check_of(2)), (steps::Check::Done, steps::Check::Open, steps::Check::Outdated));
    assert!(v.steps()[2].is_outdated() && !v.steps()[0].is_outdated() && !v.steps()[1].is_outdated());
    let index = v.index.as_ref().unwrap();
    for n in 0..2 {
        let e = v.steps()[n].excerpt_at(0).unwrap();
        assert!(!e.stale && index.files.iter().flat_map(|f| &f.hunks).any(|h| h.id == e.hunk_id), "step {n} is on a hunk of this diff");
    }
    assert_eq!(std::fs::read(&original).unwrap(), bytes, "the walkthrough in the old range's session is byte for byte what it was");
}

#[test]
fn the_chip_counts_what_still_matches_in_its_popover_and_regenerate_asks_first_and_nothing_runs_until_the_danger_button() {
    let (mut w, old_head, ..) = after_a_push("stale-banner");
    let asked = w.fake.calls();
    w.answer("Rewritten for this range");
    w.s.settings.walk_layout = crate::settings::WalkLayout::Read;
    let mut rt = runtime(w.s, (1600.0, 1000.0));
    frames(&mut rt);
    assert_eq!(said(&rt, "change-stale-text").as_deref(), Some("Walkthrough out of date"), "a chip of the sub-bar");
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("change-rewrite")), "the button is in the popover, which is closed");
    rt.state.change_notices_open_act();
    frames(&mut rt);
    let in_notice = |rt: &Runtime<Rundr>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains("notice-change-stale")).and_then(|e| e.text);
    assert_eq!(in_notice(&rt, "detail-0"), Some(format!("Written for {} \u{b7} 2 of 3 excerpts still match", &old_head[..7])));
    let button = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("change-rewrite")).expect("the Regenerate button of the popover");
    assert!(button.path.contains("change-notices"), "{}", button.path);
    assert!(!button.focusable, "no key reaches it: Regenerate is a press, never a key");
    // The button is the header's regenerate: with a file there it asks, and the model is not asked until the Danger button says so.
    let mut tx = Tx::default();
    assert_eq!(rt.state.run_as("change.generate", Value::Null, true, &mut tx)["ok"], true);
    let (title, action, command, args) = confirm_of(&rt.state).expect("the replace dialog");
    assert_eq!((title, action, command, &args["confirmed"]), ("Regenerate walkthrough?", "Regenerate", "change.generate", &json!(true)));
    assert!(!rt.state.changes["sp1"].generation.running() && w.fake.calls() == asked, "asking starts nothing");
    rt.state.close_overlay();
    assert!(rt.state.changes["sp1"].walkthrough.as_ref().unwrap().is_stale(), "cancelled: it is still the carried one");
    rt.state.run_as("change.generate", json!({ "confirmed": true }), true, &mut tx);
    let mut now = 100.0;
    assert!(wait_for(30.0, || {
        now += 0.1;
        rt.state.poll_change_at(now, &mut Tx::default());
        !rt.state.changes["sp1"].generation.running()
    }));
    assert_eq!(w.fake.calls(), asked + 1);
    let v = &rt.state.changes["sp1"];
    assert_eq!(v.walkthrough.as_ref().map(|x| x.title.as_str()), Some("Rewritten for this range"));
    assert!(!v.walkthrough.as_ref().unwrap().is_stale(), "a rewrite is written for this range");
    frames(&mut rt);
    frames(&mut rt);
    assert!(rt.elements().iter().all(|e| e.exiting || e.key.as_deref() != Some("change-stale")), "and the chip is gone");
}

#[test]
fn a_stale_excerpt_is_folded_with_its_words_and_a_disclosure_that_shows_the_old_text_and_nothing_of_it_is_a_place_in_the_diff() {
    let (mut w, ..) = after_a_push("stale-fold");
    w.s.settings.walk_layout = crate::settings::WalkLayout::Read;
    w.s.changes.get_mut("sp1").unwrap().walk.goto(2, walk::Arrival::Manual, 6.0);
    let mut rt = runtime(w.s, (1600.0, 1000.0));
    frames(&mut rt);
    assert_eq!(said(&rt, "stale-words").as_deref(), Some("This excerpt no longer matches the change"));
    assert!(rt.elements().iter().any(|e| e.path.contains("stale-toggle-0") && e.text.as_deref() == Some("Show old text")), "the disclosure says what it shows");
    let code_rows = |rt: &Runtime<Rundr>| rt.elements().iter().filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.len() > 1 && k.starts_with('l') && k[1..].chars().all(|c| c.is_ascii_digit()))).count();
    assert_eq!(code_rows(&rt), 0, "folded: none of its lines is drawn");
    let head = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("read-head-0")).expect("its header");
    assert_ne!(head.role, "button", "it opens nothing in Review");
    rt.state.change_stale_toggle(0);
    frames(&mut rt);
    assert!(code_rows(&rt) >= 2, "the old text is drawn, dimmed");
    rt.state.change_stale_toggle(0);
    frames(&mut rt);
    assert_eq!(code_rows(&rt), 0);
    // Not jumpable, and it marks nothing: the lines are not in the change.
    let mut tx = Tx::default();
    let v = rt.state.changes.get_mut("sp1").unwrap();
    let seen = v.total().lines_seen;
    assert!(v.open_in_review(7.0, &mut tx).unwrap_err().contains("no longer matches"));
    assert!(!v.mark_excerpt(2, 0, 8.0) && v.total().lines_seen == seen);
    assert_eq!(v.mode, Mode::Walkthrough, "nothing moved");
}

#[test]
fn the_live_excerpts_of_a_carried_walkthrough_are_jumpable_in_review_on_their_new_place() {
    let (mut w, ..) = after_a_push("stale-jump");
    let mut tx = Tx::default();
    let v = w.s.changes.get_mut("sp1").unwrap();
    v.walk.goto(1, walk::Arrival::Manual, 6.0);
    v.open_in_review(7.0, &mut tx).expect("step two's excerpt is in this diff");
    assert_eq!(v.mode, Mode::Review);
    let e = v.steps()[1].excerpt_at(0).unwrap();
    let (f, h) = v.excerpt_place(&e).expect("a place");
    assert_eq!(v.rows[v.cursor], Row::Line { f, h, i: e.line_start }, "the cursor is on the excerpt's first line");
    assert_eq!(v.step_at_cursor(), Some(1));
}

#[test]
fn an_outdated_step_is_skipped_by_next_and_previous_unless_it_is_picked_and_is_not_in_the_count_of_steps_read() {
    let (mut w, ..) = after_a_push("stale-skip");
    {
        let v = w.s.changes.get_mut("sp1").unwrap();
        v.walk.goto(1, walk::Arrival::Manual, 6.0);
        v.walk_next(6.1);
        assert_eq!((v.walk.step, v.walk.closing), (1, false), "step three is outdated: next goes nowhere, and there is no rest to close on");
        assert_eq!(v.read_next(), read::Next::Finish, "the footer's button finishes the review instead of naming it");
        v.walk.goto(2, walk::Arrival::Manual, 6.2);
        assert_eq!(v.walk.step, 2, "a step picked directly is shown");
        v.walk.previous(6.3);
        assert_eq!(v.walk.step, 1);
        v.walk.goto(0, walk::Arrival::Manual, 6.4);
        v.walk.next(6.5);
        assert_eq!(v.walk.step, 1);
    }
    // The dropdown (the card is narrow at 1000): "1 of 2 read", the outdated step struck and said so.
    w.s.changes.get_mut("sp1").unwrap().rail.focus = true;
    let mut rt = runtime(w.s, (1000.0, 700.0));
    frames(&mut rt);
    assert_eq!(said(&rt, "steps-read").as_deref(), Some("1 of 2 steps done"));
    let row = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("step-2")).expect("step three's row");
    assert!(row.label.as_deref().is_some_and(|l| l.ends_with("outdated")), "{:?}", row.label);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("outdated") && e.path.contains("step-2")));
}

#[test]
fn the_rail_has_the_outdated_step_struck_through_with_its_word_in_review() {
    let (mut w, ..) = after_a_push("stale-rail");
    let v = w.s.changes.get_mut("sp1").unwrap();
    v.mode = Mode::Review;
    let mut rt = runtime(w.s, (1600.0, 1000.0));
    frames(&mut rt);
    let row = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("step-2")).expect("step three's row in the rail");
    assert!(row.label.as_deref().is_some_and(|l| l.contains("outdated")), "{:?}", row.label);
    let subtitle = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("subtitle") && e.path.contains("step-2")).and_then(|e| e.text);
    assert_eq!(subtitle.as_deref(), Some("b.rs \u{b7} outdated"));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("change-stale")), "the chip is there in Review too");
}

#[test]
fn the_export_and_the_closing_summary_say_the_walkthrough_was_stale() {
    let (mut w, old_head, ..) = after_a_push("stale-export");
    let note = format!("Walkthrough written for {}; 1 excerpt outdated", &old_head[..7]);
    let mut tx = Tx::default();
    w.s.change_export(&mut tx);
    let md = std::fs::read_to_string(w.file().parent().unwrap().join("notes.md")).unwrap();
    assert!(md.contains(&format!("- Notes: 0\n- {note}")), "{md}");
    w.s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    w.s.change_open_summary("sp1", &mut tx);
    let mut rt = runtime(w.s, (1280.0, 800.0));
    frames(&mut rt);
    assert_eq!(said(&rt, "summary-stale"), Some(note));
}

#[test]
fn pressing_every_bound_key_and_every_sequence_over_a_stale_walkthrough_starts_no_run_and_opens_no_dialog() {
    use crate::keys::{Keymap, Section};
    let (mut w, ..) = after_a_push("stale-keys");
    w.answer("Never asked for");
    let before = w.sha().unwrap();
    let asked = w.fake.calls();
    let bound: Vec<String> = Keymap::defaults().listing().into_iter().filter(|(s, ..)| *s == Section::Change).map(|(_, label, _)| label).collect();
    let mut tx = Tx::default();
    let mut now = 10.0;
    for mode in [Mode::Walkthrough, Mode::Review] {
        let mut presses: Vec<Vec<rune::KeyEvent>> = bound.iter().map(|l| vec![event_of(l)]).collect();
        presses.extend(keys::BINDINGS.iter().map(|(keys, _)| keys.iter().map(|k| event_of(if *k == "space" { "Space" } else { k })).collect()));
        for keys in presses {
            w.s.open_change(None, &mut tx).unwrap();
            let v = w.s.changes.get_mut("sp1").unwrap();
            v.mode = mode;
            v.reset_layers();
            v.search.open = false;
            w.s.overlays.clear();
            for ev in &keys {
                now += 0.01;
                w.s.poll_change_at(now, &mut tx);
                w.s.change_key(ev, &mut tx);
            }
            now += 1.0;
            w.s.poll_change_at(now, &mut tx);
            assert!(!w.s.changes["sp1"].generation.running(), "{keys:?} in {mode:?} started a run");
            assert!(confirm_of(&w.s).is_none(), "{keys:?} in {mode:?} opened the dialog");
            assert_eq!(w.fake.calls(), asked, "{keys:?} in {mode:?} asked a model");
            assert_eq!(w.sha(), Some(before.clone()), "{keys:?} in {mode:?} changed the file");
        }
    }
}
