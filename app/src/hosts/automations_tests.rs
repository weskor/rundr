//! The Automations page, in process: rune's runtime draws the window over a scene (an engine over a folder of its own, filled by the engine's own commands at a pinned clock) at a size; the tests
//! press, type and read the tree back. The safety rules of the page are each proven here by a script, not by a drawing:
//! nothing makes an automation active with "press Enter" in one step, a hand-edited file loads paused with its reason, the Test panel never types, deleting a workspace removes what it
//! kept after a confirm, and what an automation did is always in the history and on the terminal's mark.

use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};

use rundr_feature_automations_ui::draft::Field;
use rundr_feature_automations_ui::mode::State;
use rundr_feature_automations_ui::{mark, words};
use crate::state::{Host, Rundr};
use rundr_automations::definition::OUTSIDE;
use rundr_automations::model::{Mode, Status};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The scene `name` as a state of its own (no window), over a settings folder of its own.
fn state(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("autopage-{name}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no scene {name}"));
    build(&mut s);
    (s, home)
}

/// The scene drawn at `size`.
fn window(name: &str, size: (f32, f32)) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let (s, home) = state(name);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    (rt, home)
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn rect_of(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

fn press_at(rt: &mut Runtime<Rundr>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rect_of(rt, key);
    press_at(rt, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

fn texts(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    rt.elements().iter().filter(|e| (e.key.as_deref() == Some(key) || e.path.contains(&format!("/{key}/"))) && e.text.is_some()).filter_map(|e| e.text.clone()).collect()
}

fn key(rt: &mut Runtime<Rundr>, key: Key) -> bool {
    let ev = KeyEvent { key, mods: Mods::default() };
    let mut taken = false;
    rt.update(|s, tx| taken = s.handle_key(&ev, tx, false));
    frames(rt, 3);
    taken
}

fn id_of(s: &Rundr, name: &str) -> String {
    rundr_feature_automations_ui::autos_engine(s).expect("an engine").definitions().iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no automation {name}")).id.clone()
}

fn status_of(s: &Rundr, id: &str) -> Status {
    rundr_feature_automations_ui::autos_engine(s).expect("an engine").definitions().iter().find(|d| d.id == id).expect("a definition").status
}

/// The status the workspaces see an automation in: what runs, whatever the file says.
fn listed(s: &Rundr, id: &str) -> Status {
    let engine = rundr_feature_automations_ui::autos_engine(s).expect("an engine");
    let key = rundr_feature_automations_ui::autos_workspaces(s)[0].0.clone();
    engine.list(&key).into_iter().find(|i| i.id == id).expect("listed").status
}

fn typed_anywhere(s: &Rundr) -> bool {
    ["sp1", "sp2"].iter().any(|sp| s.tell.last(sp).is_some())
}

// ---- the way in --------------------------------------------------------------------------------------------------------------------------

// ---- the list ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_empty_page_offers_the_shipped_automations_which_arrive_paused() {
    let (mut rt, _home) = window("automations-empty", (1280.0, 800.0));
    assert!(has(&rt, "autos-empty") && rundr_feature_automations_ui::autos_groups(&rt.state).is_empty());
    tap(&mut rt, "autos-add-defaults");
    let engine = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap();
    assert!(engine.definitions().len() >= 6, "{}", engine.definitions().len());
    assert!(engine.definitions().iter().all(|d| d.status == Status::Paused), "nothing acts until it is resumed");
    assert!(!has(&rt, "autos-empty"));
}

// ---- the safety rules ---------------------------------------------------------------------------------------------------------------------

#[test]
fn no_key_or_palette_path_makes_an_automation_active_with_press_enter_in_one_step() {
    let (mut rt, _home) = window("automations-resume-enter", (1280.0, 800.0));
    // The scene paused "Rebase when behind" (it presses Enter) and pressed Resume: the page asks, and the automation is still paused.
    let id = id_of(&rt.state, "Rebase when behind");
    assert!(matches!(&rt.state.autos.mode, State::Resuming { id: asked } if *asked == id), "{:?}", rt.state.autos.mode);
    assert!(has(&rt, "resume-ok") && texts(&rt, "resume-detail").iter().any(|t| t.contains("without you")));
    assert_eq!(status_of(&rt.state, &id), Status::Paused);
    // Every other way in leaves it paused: the commands (the master switch only turns the others' work on or off), Escape, the keys.
    for command in ["automations.pause_all", "automations.resume_all"] {
        rt.update(|s, tx| {
            s.run(command, Value::Null, tx);
        });
        assert_eq!(status_of(&rt.state, &id), Status::Paused, "{command} must not resume an automation that presses Enter");
    }
    rt.update(|s, tx| {
        rundr_feature_automations_ui::autos_event(s, rundr_feature_automations_ui::mode::Event::Dismiss, tx);
    });
    assert_eq!(status_of(&rt.state, &id), Status::Paused);
    // The row's own Resume asks first, and only the button that names it does it.
    rt.update(|s, tx| rundr_feature_automations_ui::autos_resume_ask(s, &id, tx));
    frames(&mut rt, 3);
    assert!(has(&rt, "resume-ok"));
    assert_eq!(status_of(&rt.state, &id), Status::Paused);
    tap(&mut rt, "resume-cancel");
    assert_eq!(status_of(&rt.state, &id), Status::Paused, "Cancel keeps it paused");
    rt.update(|s, tx| rundr_feature_automations_ui::autos_resume_ask(s, &id, tx));
    frames(&mut rt, 3);
    tap(&mut rt, "resume-ok");
    assert_eq!(status_of(&rt.state, &id), Status::Active, "the second, explicit step does it");
}

#[test]
fn a_new_automation_cannot_be_saved_with_press_enter_until_the_person_presses_that_choice_themselves() {
    let (mut rt, _home) = window("automations", (1280.0, 4500.0));
    let before = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len();
    // Even with Enter as the Settings' default mode, a new form starts on it without having chosen it.
    rt.update(|s, tx| {
        rundr_feature_automations_ui::autos_set_settings(s, |a| a.default_mode = Mode::Enter);
        rundr_feature_automations_ui::autos_event(s, rundr_feature_automations_ui::mode::Event::New, tx);
        let d = s.autos.draft.as_deref_mut().unwrap();
        d.name = rune::TextEdit::new("Rebase and go");
        d.instruction = rune::TextEdit::new("Rebase the branch.");
        rundr_feature_automations_ui::autos_recheck(s);
    });
    frames(&mut rt, 3);
    let d = rt.state.autos.draft.as_deref().unwrap();
    assert_eq!(d.mode, Mode::Enter);
    assert!(!rt.state.autos.checked.valid, "not valid yet");
    assert!(rt.state.autos.checked.problems.iter().any(|p| p.field == Field::Mode));
    assert!(texts(&rt, "editor-mode-row").iter().any(|t| t.contains("The agent then acts on it without you")), "the one line that says it: {:?}", texts(&rt, "editor-mode-row"));
    rt.update(|s, tx| rundr_feature_automations_ui::autos_save(s, tx));
    assert_eq!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), before, "Save did nothing");
    // The person presses "Type it and press Enter" (the right half of the control): now it is their choice.
    let r = rect_of(&rt, "editor-mode");
    press_at(&mut rt, r[0] + r[2] * 0.75, r[1] + r[3] / 2.0);
    assert!(rt.state.autos.draft.as_deref().unwrap().enter_chosen && rt.state.autos.checked.valid, "{:?}", rt.state.autos.checked.problems);
    tap(&mut rt, "editor-save");
    assert_eq!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), before + 1);
}

#[test]
fn a_hand_edited_definitions_file_is_loaded_paused_with_its_reason_and_the_page_says_so() {
    let (mut rt, _home) = window("automations-outside", (1280.0, 800.0));
    let id = id_of(&rt.state, "Pipeline failed \u{2192} fix it");
    assert_eq!(listed(&rt.state, &id), Status::Paused, "as the workspaces see it: paused");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().is_flagged(&id));
    let row = rundr_feature_automations_ui::autos_selected_row(&rt.state).unwrap();
    assert_eq!(row.reason.as_deref(), Some(OUTSIDE));
    assert_eq!(OUTSIDE, "changed outside rundr: review and resume");
    assert!(has(&rt, "auto-banner-review"));
    assert!(texts(&rt, "auto-banner-review").iter().any(|t| t.contains(OUTSIDE)), "{:?}", texts(&rt, "auto-banner-review"));
    // Nothing runs it meanwhile, and only the person's Resume lifts it.
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0.clone();
    let outs = rundr_feature_automations_ui::autos_engine_mut(&mut rt.state).unwrap().run_now(&id, &key, None, 0);
    assert!(outs.is_err(), "a run by hand is refused too");
    tap(&mut rt, "auto-resume-review");
    assert_eq!(status_of(&rt.state, &id), Status::Active);
    assert_eq!(listed(&rt.state, &id), Status::Active);
    assert!(!rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().is_flagged(&id));
}

#[test]
fn the_test_panel_never_types_starts_notifies_or_saves() {
    let (mut rt, _home) = window("automations-editor-test", (1280.0, 4500.0));
    assert!(rt.state.autos.test.result.is_some(), "the scene ran a test");
    let before = (rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0).len(), rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), rt.state.autos.marks.len());
    let typed_before = typed_anywhere(&rt.state);
    // Every sample, one after the other, and the same for a script.
    let n = rundr_feature_automations_ui::autos_test_samples(&rt.state).len();
    assert!(n >= 10, "a sample for every kind: {n}");
    for i in 0..n {
        rt.update(|s, tx| {
            s.autos.test.sample = i;
            rundr_feature_automations_ui::autos_test(s, tx);
        });
        frames(&mut rt, 2);
        assert!(rt.state.autos.test.result.is_some());
    }
    let queued = rt.state.toasts.take_queue();
    let after = (rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0).len(), rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), rt.state.autos.marks.len());
    assert_eq!(before, after, "nothing was written, created or marked");
    assert_eq!(typed_anywhere(&rt.state), typed_before, "nothing was typed");
    assert!(queued.is_empty(), "nothing was shown: {queued:?}");
    assert!(texts(&rt, "test-nothing-sent").iter().any(|t| t == "Nothing was sent."));
    // A script that would send: the line it would type is shown, and still nothing is typed.
    let (mut rt, _home) = window("automations-editor-test-script", (1280.0, 4500.0));
    assert!(texts(&rt, "test-typed-text").iter().any(|t| t == "Failing: test"), "the exact line it would type: {:?}", texts(&rt, "test-typed-text"));
    assert!(has(&rt, "test-state"), "and the state it would keep");
    let (typed_before, marks_before, queued_before) = (typed_anywhere(&rt.state), rt.state.autos.marks.clone(), rt.state.toasts.take_queue().len());
    tap(&mut rt, "test-run");
    assert_eq!(typed_anywhere(&rt.state), typed_before);
    assert_eq!(rt.state.autos.marks, marks_before, "no mark was left");
    assert!(rt.state.toasts.take_queue().len() <= queued_before, "nothing was shown");
}

#[test]
fn deleting_a_workspace_removes_its_overrides_state_and_own_automations_after_a_confirm() {
    let (mut rt, _home) = window("automations-workspace", (1280.0, 800.0));
    let (key, _) = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap();
    let store = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().store().clone();
    let global = id_of(&rt.state, "Idle agent \u{2192} nudge it");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().overrides().iter().any(|o| o.workspace == key), "the scene gave it overrides");
    assert!(store.state_path(&key).exists() && store.history_path(&key).exists(), "and it kept state and history");
    // The confirm says what goes with it, and nothing is touched until it is confirmed.
    rt.update(|s, tx| {
        s.run("space.close", json!({ "id": "sp2" }), tx);
    });
    frames(&mut rt, 3);
    let detail = rt.state.overlays.iter().find_map(|o| if let crate::state::Overlay::Confirm { detail, .. } = o { Some(detail.clone()) } else { None }).expect("a confirm");
    assert!(detail.contains("Its automations go with it") && detail.contains("override"), "{detail}");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().overrides().iter().any(|o| o.workspace == key), "still there before the confirm");
    assert!(store.state_path(&key).exists());
    rt.update(|s, tx| {
        s.run("space.close", json!({ "id": "sp2", "confirmed": true }), tx);
    });
    frames(&mut rt, 3);
    let engine = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap();
    assert!(engine.overrides().iter().all(|o| o.workspace != key), "its overrides are gone");
    assert!(!store.state_path(&key).exists() && !store.history_path(&key).exists(), "and its state and history");
    assert!(engine.definitions().iter().all(|d| d.name != "Rebase when behind"), "the automation that belonged only to it too");
    assert!(engine.definitions().iter().any(|d| d.id == global), "the global ones stay");
}

#[test]
fn a_workspace_that_shares_its_folder_with_another_keeps_what_is_kept_when_one_closes() {
    let (mut s, _home) = state("automations-workspace");
    // A second space in the same folder: one workspace for the engine.
    s.model.add_space("sp3", "herdr-core again", "/work/herdr-core", rundr_core::model::Tab::new("tab9", "main", "p9", "t2"));
    s.poll_automations();
    assert!(rundr_feature_automations_ui::autos_space_forgetting(&s, "sp2").is_none(), "another space still has the folder: nothing is forgotten with this one");
}

#[test]
fn what_an_automation_did_is_in_the_history_and_on_the_terminals_mark_and_the_header_says_so() {
    let (s, _home) = state("automations-mark");
    let (key, _) = rundr_feature_automations_ui::autos_workspaces(&s).into_iter().find(|(_, n)| n == "herdr-core").unwrap();
    let runs = rundr_feature_automations_ui::autos_engine(&s).unwrap().history(&key);
    let run = runs.iter().find(|r| r.name == "Reviewer commented \u{2192} look").expect("a history entry");
    assert_eq!(run.to.as_deref(), Some("t2"));
    assert!(run.sent.as_deref().is_some_and(|t| t.contains("commented on")), "the exact text typed is kept: {:?}", run.sent);
    let mark = s.autos.marks.get("t2").expect("the terminal has its mark");
    assert!(matches!(mark, mark::State::Waiting { by, .. } if by == "Reviewer commented \u{2192} look"), "{mark:?}");
    assert_eq!(mark.header(), Some("Automation typed a message \u{b7} press Enter to send or clear it"));
    let words = rundr_feature_automations_ui::autos_mark_words(&s, "t2").unwrap();
    assert!(words.contains("Reviewer commented") && words.contains("waits for you"), "{words}");
    // Drawn: the pane's header (a one-pane tab has none until a message waits), the sidebar's mark on the row and the agent's.
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    assert!(texts(&rt, "header-auto-p2").iter().any(|t| t == "Automation typed a message \u{b7} press Enter to send or clear it"), "{:?}", texts(&rt, "header-auto-p2"));
    // The sidebar's rows have one mark each and this agent is working, so the spinner is it: the automation's message is in the rows' tooltips (the space's and the agent's).
    let marked = |rt: &Runtime<Rundr>, row: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(row) && e.help.as_deref().is_some_and(|h| h.contains("waits for you")));
    assert!(marked(&rt, "space-sp2") && marked(&rt, "ag-t2"));
    // The person submits the line: the mark and the header go.
    rt.update(|s, _| s.person_typed("p2", b"\r"));
    frames(&mut rt, 3);
    assert!(rt.state.autos.marks.get("t2").is_none_or(|m| m.header().is_none()), "the mark is dealt with");
    assert!(!has(&rt, "header-auto-p2"), "and so is the header");
    assert!(!marked(&rt, "space-sp2") && !marked(&rt, "ag-t2"), "and the words in the sidebar's tooltips");
}

// ---- the editor ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn simple_conditions_write_the_script_and_the_script_editor_says_where_it_is_wrong() {
    let (rt, _home) = window("automations-editor-conditions", (1280.0, 4500.0));
    assert!(texts(&rt, "editor-generated").iter().any(|t| t.contains("jobMatches(\"lint\")")), "{:?}", texts(&rt, "editor-generated"));
    let (rt, _home) = window("automations-editor-script", (1280.0, 4500.0));
    assert!(!rt.state.autos.checked.valid, "a script that does not read cannot be saved");
    let problem = rt.state.autos.checked.problems.iter().find(|p| p.field == Field::Script).expect("a problem with the script");
    assert!(problem.text.contains("line 3, column"), "the error says where: {}", problem.text);
    assert!(has(&rt, "editor-script-problem") && !has(&rt, "editor-script-ok"));
}

#[test]
fn closing_a_changed_form_asks_first_and_keyboard_only_use_gets_back_where_it_was() {
    let (mut rt, _home) = window("automations", (1280.0, 4500.0));
    tap(&mut rt, "automations-new");
    assert!(matches!(rt.state.autos.mode, State::Editing { id: None }) && has(&rt, "editor"));
    assert!(key(&mut rt, Key::Escape) && matches!(rt.state.autos.mode, State::Browsing), "an untouched form closes at once");
    tap(&mut rt, "automations-new");
    rt.update(|s, _| {
        s.autos.draft.as_deref_mut().unwrap().name = rune::TextEdit::new("half");
        rundr_feature_automations_ui::autos_recheck(s);
    });
    assert!(key(&mut rt, Key::Escape));
    assert!(matches!(rt.state.autos.mode, State::Discarding { .. }) && has(&rt, "discard-keep"), "a changed one asks");
    tap(&mut rt, "discard-keep");
    assert!(matches!(rt.state.autos.mode, State::Editing { .. }), "Keep editing keeps the form");
    assert_eq!(rt.state.autos.draft.as_deref().unwrap().name.text, "half");
    assert!(key(&mut rt, Key::Escape));
    tap(&mut rt, "discard-ok");
    assert!(matches!(rt.state.autos.mode, State::Browsing) && rt.state.autos.draft.is_none());
    assert!(has(&rt, "auto-list"), "the list is back");
}

// ---- the rest of the page ---------------------------------------------------------------------------------------------------------------

/// A message that cannot be typed says why in its row, and nothing is typed: not after the dialog, not after the draft, not into an agent that reports nothing. The row offers "Show terminal" (and
/// not "Deliver now": delivering again changes nothing while something is in the way), "Skip this event" and the why; it says that it types by itself once the terminal is back at an empty
/// input line, and for an agent that never reports it says what to do.
#[test]
fn a_message_that_is_not_typed_says_why_in_its_row_offers_the_terminal_and_leaves_the_agent_as_it_was() {
    for (scene, why, input) in [
        ("automations-blocked", "Claude Code is asking for permission", ""),
        ("automations-unknown", "Claude Code has not reported a status, so rundr cannot tell that it is at its input line", ""),
        ("automations-draft", "there is text on Claude Code's input line already", "also rename the queue"),
    ] {
        let (rt, _home) = window(scene, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        let words = texts(&rt, "auto-waiting-words").join(" ");
        assert!(words.contains(why), "{scene}: the row says why: {words}");
        assert!(!has(&rt, &format!("auto-deliver-{id}")), "{scene}: a retry now would find the same thing");
        assert!(has(&rt, &format!("auto-show-{id}")) && has(&rt, &format!("auto-skip-{id}")) && has(&rt, &format!("auto-why-{id}")), "{scene}: it offers the terminal, skipping and the why");
        // It says it types by itself where the terminal can come back to rest (an answer, a cleared line), and not for an agent that never reports: that will not change by itself.
        assert_eq!(has(&rt, "auto-waiting-itself"), scene != "automations-unknown", "{scene}");
        if scene != "automations-unknown" {
            assert!(texts(&rt, "auto-waiting-itself").join(" ").contains("by itself once the terminal is back at an empty input line"), "{scene}");
        }
        // Nothing was typed into any terminal of the workspace, and no pane carries a mark.
        assert!(rt.state.tell.last("sp2").is_none(), "{scene}: nothing typed");
        assert!(rt.state.autos.marks.is_empty(), "{scene}: no mark: nothing was left on any terminal");
        if let Some(agent) = rt.state.autos.scene_agents.get("t2") {
            assert_eq!(agent.input, input, "{scene}");
            assert!(agent.submitted.is_empty(), "{scene}: nothing was sent");
        }
    }
}

/// "Show terminal" brings that terminal to the front and types nothing.
#[test]
fn show_terminal_focuses_the_terminal_the_message_waits_for_and_types_nothing() {
    let (mut rt, _home) = window("automations-blocked", (1280.0, 800.0));
    let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
    rt.update(|s, _| s.model.active = Some("sp1".to_owned()));
    tap(&mut rt, &format!("auto-show-{id}"));
    assert!(!rt.state.autos.is_open(), "the page left");
    assert_eq!(rt.state.focused_address().as_deref(), Some("t2"), "the terminal that asks is the one with the keyboard");
    assert!(rt.state.tell.last("sp2").is_none(), "nothing typed");
}

/// "Why isn't it typing?" opens the panel of what rundr sees in that terminal: what it is, the report, the screen, and what each way of typing would do, and it types nothing.
#[test]
fn why_isnt_it_typing_says_what_rundr_sees_in_the_terminal_the_message_waits_for() {
    let (mut rt, _home) = window("automations-blocked", (1280.0, 800.0));
    let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
    tap(&mut rt, &format!("auto-why-{id}"));
    assert!(has(&rt, "why-looking"), "it looks first: two looks, a moment apart");
    // The second look is due 400 ms after the first.
    let at = rundr_feature_automations_ui::autos_now(&rt.state);
    rt.update(move |s, tx| {
        s.activity_clock.pin((at + 500) as u64);
        s.poll(tx);
    });
    frames(&mut rt, 3);
    assert!(has(&rt, "why-fact-0") && has(&rt, "why-decision-0") && has(&rt, "why-copy"), "the answer is shown");
    let all: String = rt.state.why.diagnosis().expect("an answer").render();
    for want in ["an agent", "blocked", "numbered-options", "Automation in wait mode", "would wait", "Your own send", "would type nothing"] {
        assert!(all.contains(want), "{want:?} in:\n{all}");
    }
    assert!(rt.state.tell.last("sp2").is_none(), "and nothing was typed");
    frames(&mut rt, 40);
    let (close, last) = (rect_of(&rt, "why-close"), rect_of(&rt, "why-decision-2"));
    assert!(last[1] + last[3] <= close[1], "the footer is under the last line, not over it: {last:?} {close:?}");
    tap(&mut rt, "why-close");
    assert!(!rt.state.overlays.iter().any(|o| matches!(o, crate::state::Overlay::WhyTerminal)), "the panel is closed: {:?}", rt.state.why);
    assert!(!has(&rt, "why-fact-0"), "and gone");
}

/// The palette's "Automations: what rundr sees in this terminal" is the same panel, for the terminal that has the keyboard.
#[test]
fn the_palette_command_says_what_rundr_sees_in_the_terminal_that_has_the_keyboard() {
    let (mut rt, _home) = window("automations-draft", (1280.0, 800.0));
    rt.update(|s, tx| {
        rundr_feature_automations_ui::close_autos(s);
        s.model.active = Some("sp2".to_owned());
        s.run("automations.why", Value::Null, tx);
    });
    frames(&mut rt, 3);
    assert!(has(&rt, "why-looking"));
    let at = rundr_feature_automations_ui::autos_now(&rt.state);
    rt.update(move |s, tx| {
        s.activity_clock.pin((at + 500) as u64);
        s.poll(tx);
    });
    frames(&mut rt, 3);
    let shown = rt.state.why.diagnosis().expect("an answer").clone();
    assert_eq!(shown.observed.address, rt.state.focused_address().unwrap());
    assert!(shown.render().contains("no: there is text on it"), "the draft the scene left on the input line: {}", shown.render());
    assert!(crate::commands::find("automations.why").is_some());
}

#[test]
fn enter_is_pressed_after_the_text_is_seen_on_the_input_line_and_not_when_it_cannot_be() {
    let (rt, _home) = window("automations-confirmed", (1280.0, 800.0));
    let agent = &rt.state.autos.scene_agents["t2"];
    assert_eq!(agent.submitted.len(), 1, "the one message was sent");
    assert!(agent.submitted[0].contains("commented on"), "{:?}", agent.submitted);
    assert!(agent.input.is_empty() && agent.working.is_some(), "the agent is working on it");
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let run = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).pop().expect("a run");
    assert!(run.output.starts_with("Typed and sent"), "{:?}", run.output);
    assert!(rt.state.autos.marks.contains_key("t2"), "the terminal that got the text is marked");
    // The same where the program does not show what was typed: the text is in, Enter is not pressed, and the run says why.
    let (rt, _home) = window("automations-unconfirmed", (1280.0, 800.0));
    let agent = &rt.state.autos.scene_agents["t2"];
    assert!(agent.submitted.is_empty() && agent.working.is_none(), "no Enter");
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let run = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).pop().expect("a run");
    assert!(run.output.starts_with("Typed, not sent: could not confirm that the text is on the input line"), "{:?}", run.output);
    assert!(rt.state.tell.last("sp2").is_some(), "the text itself went in");
    assert!(rt.state.autos.marks.contains_key("t2"), "and the pane says the line waits for the person");
}

#[test]
fn a_waiting_row_that_cannot_be_helped_from_the_terminal_offers_only_skip_this_event_and_the_why() {
    // Nothing to deliver now and nothing to show: the connection is down (the words are the connection's own).
    let (rt, _home) = window("automations-unavailable", (1280.0, 800.0));
    let stopped = id_of(&rt.state, "Agent stopped \u{2192} tell it");
    assert!(!has(&rt, &format!("auto-deliver-{stopped}")) && !has(&rt, &format!("auto-show-{stopped}")), "neither: nothing a retry or the terminal could change");
    assert!(has(&rt, &format!("auto-skip-{stopped}")) && has(&rt, &format!("auto-why-{stopped}")) && has(&rt, "auto-waiting-words"));
    let words = texts(&rt, "auto-waiting-words").join(" ");
    assert!(words.contains("not available on vps: ssh: connection reset by peer"), "{words}");
    assert!(!has(&rt, "auto-waiting-itself"), "and it does not say it types by itself when the terminal is back: it is not about the terminal");
    // The person typed in the terminal a moment ago: the same, and "Skip this event" passes the message over and the row stops waiting.
    let (mut rt, _home) = window("automations-waiting", (1280.0, 800.0));
    let reviewer = id_of(&rt.state, "Reviewer commented \u{2192} look");
    assert!(!has(&rt, &format!("auto-deliver-{reviewer}")) && !has(&rt, &format!("auto-show-{reviewer}")), "typing again now would type over the person");
    tap(&mut rt, &format!("auto-skip-{reviewer}"));
    assert!(!has(&rt, &format!("auto-skip-{reviewer}")), "nothing waits any more");
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0.clone();
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().list(&key).into_iter().all(|i| i.waiting.is_none()));
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).iter().any(|r| r.automation == reviewer && r.outcome == rundr_automations::model::Outcome::Skipped), "and the history says it was skipped");
}

/// What the row says is true: where the terminal is in the way (a question, a busy agent, text left on the line) the message waits, and it is typed by itself once the terminal is back at an empty
/// input line, with no press on anything.
#[test]
fn a_waiting_message_is_typed_by_itself_once_the_terminal_is_back_at_an_empty_input_line() {
    for scene in ["automations-blocked", "automations-busy", "automations-draft"] {
        let (mut rt, _home) = window(scene, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        assert!(has(&rt, &format!("auto-skip-{id}")) && rt.state.tell.last("sp2").is_none(), "{scene}: it waits");
        // The person answered, the agent finished, the line was cleared: it reports between turns at an empty input line.
        rt.update(|s, _| {
            let at = rundr_feature_automations_ui::autos_now(s);
            s.model.set_word("t2", Some("idle".into()), Some("claude-code".into()), true);
            if let Some(record) = s.live.get_mut("t2") {
                record["status"] = json!("idle");
                record["status_ms"] = json!(at - 1_000);
                record["report"] = json!({ "state": "idle", "app": "claude-code", "kind": null });
            }
            crate::scenes::agent::install(s, "t2", rundr_automations::scene_agent::SceneAgent::idle());
            for turn in 1..=20 {
                s.activity_clock.pin((at + turn * 500) as u64);
                s.poll_automations();
            }
        });
        frames(&mut rt, 3);
        let agent = &rt.state.autos.scene_agents["t2"];
        assert!(agent.input.contains("commented on") || agent.submitted.iter().any(|m| m.contains("commented on")), "{scene}: typed by itself: {agent:?}");
        assert!(!has(&rt, &format!("auto-skip-{id}")), "{scene}: and the row stopped waiting");
    }
}

#[test]
fn delete_asks_and_only_the_confirm_deletes() {
    let (mut rt, _home) = window("automations-delete", (1280.0, 800.0));
    let id = rt.state.autos.selected.clone().unwrap();
    assert!(has(&rt, "delete-ok") && texts(&rt, "delete-detail").iter().any(|t| t.contains("It will not fire again")));
    tap(&mut rt, "delete-cancel");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().iter().any(|d| d.id == id));
    rt.update(|s, tx| rundr_feature_automations_ui::autos_event(s, rundr_feature_automations_ui::mode::Event::AskDelete { id: id.clone() }, tx));
    frames(&mut rt, 3);
    tap(&mut rt, "delete-ok");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().iter().all(|d| d.id != id));
}

#[test]
fn a_workspace_can_switch_a_global_automation_off_customise_it_and_reset_it() {
    let (mut rt, _home) = window("automations-workspace", (1280.0, 800.0));
    let (key, _) = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap();
    let pipeline = id_of(&rt.state, "Pipeline failed \u{2192} fix it");
    let overrides = |s: &Rundr| rundr_feature_automations_ui::autos_engine(s).unwrap().overrides().iter().filter(|o| o.automation == pipeline && o.workspace == key).cloned().collect::<Vec<_>>();
    assert!(overrides(&rt.state).is_empty());
    rt.update(|s, _| rundr_feature_automations_ui::autos_switch(s, &pipeline, &key, true));
    assert!(overrides(&rt.state).iter().all(|o| o.disabled) && overrides(&rt.state).len() == 1, "off for this workspace");
    assert_eq!(status_of(&rt.state, &pipeline), Status::Active, "and active everywhere else");
    rt.update(|s, _| rundr_feature_automations_ui::autos_switch(s, &pipeline, &key, false));
    rt.update(|s, tx| rundr_feature_automations_ui::autos_customise(s, &pipeline, &key, tx));
    frames(&mut rt, 3);
    assert!(rt.state.autos.customising.is_some() && has(&rt, "editor-instruction"), "the editor shows what the workspace can change");
    assert!(!has(&rt, "editor-kinds") && !has(&rt, "editor-name"), "and not the trigger or the name");
    rt.update(|s, _| {
        s.autos.draft.as_deref_mut().unwrap().instruction = rune::TextEdit::new("Here: look at the failing job {job} only.");
        rundr_feature_automations_ui::autos_recheck(s);
    });
    tap(&mut rt, "editor-save");
    assert!(overrides(&rt.state).iter().any(|o| o.action.is_some()), "saved as this workspace's own version");
    let row = rundr_feature_automations_ui::autos_groups(&rt.state).iter().flat_map(|g| g.rows.clone()).find(|r| r.id == pipeline).unwrap();
    assert!(row.customised && matches!(&row.def.action, rundr_automations::model::Action::Prompt { prompt, .. } if prompt.starts_with("Here:")), "seen from the workspace it is its own version");
    rt.update(|s, _| rundr_feature_automations_ui::autos_reset(s, &pipeline, &key));
    assert!(overrides(&rt.state).is_empty(), "Reset to global removes it");
}

#[test]
fn the_settings_section_has_the_master_switch_the_allowlist_and_the_read_only_limits() {
    let (mut rt, _home) = window("settings-automations", (1280.0, 4500.0));
    for key in ["automations-run", "automations-catch-up", "automations-mode", "automations-history", "automations-allowlist", "automations-shell", "automations-agents", "automations-limits", "limit-memory", "limit-tools"] {
        assert!(has(&rt, key), "no row {key}");
    }
    assert!(rundr_feature_automations_ui::autos_settings(&rt.state).run, "Run automations is on by default");
    assert!(!rundr_feature_automations_ui::autos_settings(&rt.state).allow_shell && !rundr_feature_automations_ui::autos_settings(&rt.state).agents_activate, "and the two powers are off");
    assert_eq!(rundr_feature_automations_ui::autos_settings(&rt.state).allowlist, ["alice", "bob"]);
    // The allowlist takes a login and drops one.
    rt.update(|s, _| s.autos.login = rune::TextEdit::new("@carol"));
    tap(&mut rt, "allowlist-add");
    assert_eq!(rundr_feature_automations_ui::autos_settings(&rt.state).allowlist, ["alice", "bob", "carol"]);
    tap(&mut rt, "allowlist-remove-0");
    assert_eq!(rundr_feature_automations_ui::autos_settings(&rt.state).allowlist, ["bob", "carol"]);
    // The switches apply at once.
    let r = rect_of(&rt, "automations-run");
    press_at(&mut rt, r[0] + r[2] - 40.0, r[1] + r[3] / 2.0);
    assert!(!rundr_feature_automations_ui::autos_settings(&rt.state).run, "the master switch");
}

#[test]
fn the_settings_notifications_have_a_row_for_each_automation_kind() {
    use rundr_settings::alerts::Kind;
    for kind in [Kind::AutomationTyped, Kind::AutomationNotice, Kind::AutomationPaused] {
        assert!(Kind::ALL.contains(&kind));
        assert!(!kind.title().is_empty() && !kind.detail().is_empty() && crate::alerts::sample(kind).0.starts_with("example:"));
    }
    let ids: std::collections::HashSet<_> = Kind::ALL.iter().map(|k| k.id()).collect();
    assert_eq!(ids.len(), Kind::ALL.len(), "every kind has an id of its own");
}

#[test]
fn a_script_error_is_said_with_its_line_and_column() {
    assert_eq!(words::script_error("SyntaxError: Unexpected token ';'\n    at <program>:3:80"), "SyntaxError: Unexpected token ';'\n    line 3, column 80");
    assert_eq!(words::script_error("boom"), "boom");
}
