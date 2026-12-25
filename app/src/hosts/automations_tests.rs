//! The Automations page, in process: rune's runtime draws the window over a scene (an engine over a folder of its own, filled by the engine's own commands at a pinned clock) at a size; the tests
//! press, type and read the tree back. The safety rules of the page are each proven here by a script, not by a drawing:
//! nothing makes an automation active with "press Enter" in one step, a hand-edited file loads paused with its reason, the Test panel never types, deleting a workspace removes what it
//! kept after a confirm, and what an automation did is always in the history and on the terminal's mark.

use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};

use rundr_feature_automations_ui::draft::Field;
use rundr_feature_automations_ui::mode::State;
use rundr_feature_automations_ui::words;
use crate::state::{Host, Rundr};
use rundr_automations::definition::OUTSIDE;
use rundr_automations::model::{Mode, Status};

/// The window's engine, for what a test does as the person would.
fn engine(s: &mut Rundr) -> &mut rundr_automations::client::Client {
    &mut s.automations.as_mut().expect("an engine").client
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// The scene's engine takes its turn (its window's poll does this twice a second): what a press asked of it is carried out.
fn pump(rt: &mut Runtime<Rundr>) {
    rt.update(|s, _| {
        s.poll_automations();
    });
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

/// Opens the menu under `anchor` and picks its row `item` (the drawn menu's rows are `popup-item-<id>`).
fn pick(rt: &mut Runtime<Rundr>, anchor: &str, item: &str) {
    tap(rt, anchor);
    frames(rt, 3);
    tap(rt, &format!("popup-item-{item}"));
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
    ["sp1", "sp2"].iter().any(|sp| s.delivery.sent.last(sp).is_some())
}

/// How many messages automations hold for a person.
fn held_count(s: &Rundr) -> usize {
    rundr_feature_automations_ui::autos_engine(s).map_or(0, |e| e.held().len())
}

// ---- the way in --------------------------------------------------------------------------------------------------------------------------

// ---- the list ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_empty_page_offers_the_shipped_automations_which_arrive_paused() {
    let (mut rt, _home) = window("automations-empty", (1280.0, 800.0));
    assert!(has(&rt, "autos-none") && rundr_feature_automations_ui::autos_groups(&rt.state).is_empty());
    tap(&mut rt, "autos-add-defaults");
    let engine = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap();
    assert!(engine.definitions().len() >= 6, "{}", engine.definitions().len());
    assert!(engine.definitions().iter().all(|d| d.status == Status::Paused), "nothing acts until it is resumed");
    assert!(!has(&rt, "autos-none"));
}

/// The harm: an automation of the person's filed with the untouched examples, where the page does not count it as theirs. Turning one on, and pausing it again, makes it theirs for good.
#[test]
fn a_shipped_automation_is_an_example_only_until_the_person_first_turns_it_on() {
    let (mut rt, _home) = window("automations-defaults", (1280.0, 800.0));
    let example = |rt: &Runtime<Rundr>, id: &str| rundr_feature_automations_ui::autos_groups(&rt.state).iter().flat_map(|g| g.rows.clone()).find(|r| r.id == id).expect("listed").example;
    let id = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions()[0].id.clone();
    assert!(example(&rt, &id));
    let at = rundr_feature_automations_ui::autos_now(&rt.state) + 1_000;
    engine(&mut rt.state).resume(&id, None, at).unwrap();
    assert!(!example(&rt, &id), "it is on");
    engine(&mut rt.state).pause(&id, None, at + 1_000).unwrap();
    assert!(!example(&rt, &id), "it is paused, and still theirs");
}

/// "Try it" shows and does nothing: no run is counted, nothing is sent or held, and the automation stays paused.
#[test]
fn trying_an_automation_sends_nothing_counts_nothing_and_leaves_it_paused() {
    let (mut rt, _home) = window("automations-defaults", (1280.0, 800.0));
    for id in rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().iter().map(|d| d.id.clone()).collect::<Vec<_>>() {
        rt.update(|s, tx| rundr_feature_automations_ui::autos_event(s, rundr_feature_automations_ui::mode::Event::AskTry { id: id.clone() }, tx));
        frames(&mut rt, 3);
        assert!(matches!(&rt.state.autos.mode, State::Trying { id: tried, .. } if *tried == id));
        assert!(rt.state.autos.test.result.is_some(), "{id}: it says what it would do");
        tap(&mut rt, "try-close");
        assert_eq!(status_of(&rt.state, &id), Status::Paused);
    }
    let rows: Vec<_> = rundr_feature_automations_ui::autos_groups(&rt.state).iter().flat_map(|g| g.rows.clone()).collect();
    assert!(rows.iter().all(|r| r.runs == 0 && r.last.is_none() && r.example), "nothing ran");
    assert_eq!(held_count(&rt.state), 0);
    assert!(rt.state.delivery.sent.last("sp2").is_none() && rt.state.delivery.sent.last("sp1").is_none(), "nothing sent");
}

/// The harm: a run nobody looked at that the sidebar takes for seen. Only listing a space's runs clears its line, and only that space's; what the window keeps is not wiped by a save before it was read.
#[test]
fn a_spaces_line_goes_only_when_its_runs_were_listed_and_the_other_spaces_stay() {
    use rundr_feature_automations_ui::trace::{Traces, autos_activity, autos_trace};
    let (mut rt, _home) = window("automations", (1280.0, 800.0));
    rt.state.autos.restore(0, Traces::default(), 1);
    let lines = |rt: &Runtime<Rundr>| ["sp1", "sp2"].map(|sp| autos_trace(&rt.state, sp).map(|t| t.sign));
    let both = lines(&rt);
    assert!(both.iter().all(Option::is_some) && both.contains(&Some(rundr_ui::line_sign::Auto::Failed)), "both spaces had runs, one failed: {both:?}");
    // The list of automations was open, and closed again: nothing was listed.
    rt.update(|s, _| rundr_feature_automations_ui::close_autos(s));
    frames(&mut rt, 3);
    assert_eq!(lines(&rt), both);
    let key = rundr_feature_automations_ui::autos_key_of_space(&rt.state, "sp1");
    rt.update(|s, _| autos_activity(s, key));
    assert_eq!(lines(&rt), [None, both[1]], "sp1's runs were listed, sp2's were not");
    rt.update(|s, _| autos_activity(s, None));
    assert_eq!(lines(&rt), [None, None]);
    let kept = Traces { from: 5, seen: [("w".to_owned(), 9)].into() };
    let (mut here, mut traces) = (7, kept.clone());
    rundr_feature_automations_ui::Page::default().keep(&mut here, &mut traces);
    assert_eq!((here, traces), (7, kept), "a page that was never given what is kept does not overwrite it");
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
        rundr_feature_automations_ui::autos_set_settings(s, |a| a.default_mode = Mode::Send);
        rundr_feature_automations_ui::autos_event(s, rundr_feature_automations_ui::mode::Event::New, tx);
        let d = s.autos.draft.as_deref_mut().unwrap();
        d.name = rune::TextEdit::new("Rebase and go");
        d.instruction = rune::TextEdit::new("Rebase the branch.");
        rundr_feature_automations_ui::autos_recheck(s);
    });
    frames(&mut rt, 3);
    let d = rt.state.autos.draft.as_deref().unwrap();
    assert_eq!(d.mode, Mode::Send);
    assert!(!rt.state.autos.checked.valid, "not valid yet");
    assert!(rt.state.autos.checked.problems.iter().any(|p| p.field == Field::Mode));
    assert!(texts(&rt, "editor-mode-row").iter().any(|t| t.contains("acts on it without you")), "the one line that says it: {:?}", texts(&rt, "editor-mode-row"));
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
    let outs = engine(&mut rt.state).run_now(&id, &key, None, 0);
    assert!(outs.is_err(), "a run by hand is refused too");
    tap(&mut rt, "auto-resume-review");
    assert_eq!(listed(&rt.state, &id), Status::Active);
    assert!(!rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().is_flagged(&id));
    assert!(rundr_feature_automations_ui::autos_groups(&rt.state).iter().flat_map(|g| &g.rows).any(|r| r.id == id && r.dot == rundr_feature_automations_ui::model::Dot::Active), "the rows kept from before the change are not the ones listed");
}

#[test]
fn the_test_panel_never_types_starts_notifies_or_saves() {
    let (mut rt, _home) = window("automations-editor-test", (1280.0, 4500.0));
    assert!(rt.state.autos.test.result.is_some(), "the scene ran a test");
    let before = (rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0).len(), rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), held_count(&rt.state));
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
    let after = (rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0).len(), rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), held_count(&rt.state));
    assert_eq!(before, after, "nothing was written, created or held");
    assert_eq!(typed_anywhere(&rt.state), typed_before, "nothing was sent");
    assert!(queued.is_empty(), "nothing was shown: {queued:?}");
    assert!(texts(&rt, "test-nothing-sent").iter().any(|t| t == "Nothing was sent."));
    // A script that would send: the line it would type is shown, and still nothing is sent.
    let (mut rt, _home) = window("automations-editor-test-script", (1280.0, 4500.0));
    assert!(texts(&rt, "test-typed-text").iter().any(|t| t == "Failing: test"), "the exact line it would type: {:?}", texts(&rt, "test-typed-text"));
    assert!(has(&rt, "test-state"), "and the state it would keep");
    let (typed_before, held_before, queued_before) = (typed_anywhere(&rt.state), held_count(&rt.state), rt.state.toasts.take_queue().len());
    tap(&mut rt, "test-run");
    assert_eq!(typed_anywhere(&rt.state), typed_before);
    assert_eq!(held_count(&rt.state), held_before, "nothing was held");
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
    let detail = rt.state.over.overlays.iter().find_map(|o| if let crate::state::Overlay::Confirm { detail, .. } = o { Some(detail.clone()) } else { None }).expect("a confirm");
    assert!(detail.contains("Its automations go with it") && detail.contains("override"), "{detail}");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().overrides().iter().any(|o| o.workspace == key), "still there before the confirm");
    assert!(store.state_path(&key).exists());
    // Closed, it can be undone: what is forgotten is forgotten when the close ends, not before, and Undo brings the space back with it all.
    rt.update(|s, tx| {
        s.run("space.close", json!({ "id": "sp2", "confirmed": true }), tx);
    });
    frames(&mut rt, 3);
    assert!(rt.state.model.space("sp2").is_none() && rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().overrides().iter().any(|o| o.workspace == key), "closed, not ended: still kept");
    assert!(store.state_path(&key).exists() && store.history_path(&key).exists());
    rt.update(|s, tx| {
        s.run("closed.reopen", json!({}), tx);
    });
    frames(&mut rt, 3);
    assert!(rt.state.model.space("sp2").is_some() && rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().overrides().iter().any(|o| o.workspace == key), "Undo: the space and its automations are back");
    rt.state.settings.terminal_keep_closed = rundr_settings::KeepClosed::Off;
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

/// Hold for me holds the message in rundr: nothing is sent, the pane's header says so with Send, Edit and Discard, the sidebar's tooltips too; the person's Send is the one call, and what was sent is in
/// the history word for word.
#[test]
fn a_message_held_for_the_person_is_nothing_typed_the_header_and_the_sidebar_say_so_and_sending_it_is_in_the_history() {
    let (s, _home) = state("automations-mark");
    let (key, _) = rundr_feature_automations_ui::autos_workspaces(&s).into_iter().find(|(_, n)| n == "herdr-core").unwrap();
    // (The scene's other held message, "Pipeline failed", was sent by the person before: only this one is held.)
    assert!(s.delivery.sent.last("sp2").is_none_or(|t| !t.contains("commented on")), "nothing was sent");
    assert!(s.autos.scene_agents["t2"].input.is_empty() && s.autos.scene_agents["t2"].submitted.iter().all(|m| !m.contains("commented on")), "not a byte of it reached the agent");
    let submitted_before = s.autos.scene_agents["t2"].submitted.len();
    let held = rundr_feature_automations_ui::autos_engine(&s).unwrap().held_for("t2").expect("held for the terminal");
    assert!(held.items.iter().any(|i| i.name == "Reviewer commented \u{2192} look") && held.text.contains("commented on"), "{held:?}");
    let words = rundr_feature_automations_ui::autos_mark_words(&s, "t2").unwrap();
    assert!(words.contains("Reviewer commented") && words.contains("send it, edit it or discard it"), "{words}");
    // Drawn: the pane's header (a one-pane tab has none until a message is held), the sidebar's marks on the row and the agent's.
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    assert!(texts(&rt, "header-auto-p2").iter().any(|t| t == "An automation has a message for this agent"), "{:?}", texts(&rt, "header-auto-p2"));
    assert!(has(&rt, "held-send-p2") && has(&rt, "held-edit-p2") && has(&rt, "held-discard-p2"), "Send, Edit, Discard");
    let marked = |rt: &Runtime<Rundr>, row: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(row) && e.help.as_deref().is_some_and(|h| h.contains("has a message for this agent")));
    assert!(marked(&rt, "space-sp2") && marked(&rt, "ag-t2"));
    // The person sends it: the strip goes, the agent got the message once, and the history has its exact text.
    tap(&mut rt, "held-send-p2");
    pump(&mut rt);
    frames(&mut rt, 3);
    assert!(!has(&rt, "header-auto-p2") && !marked(&rt, "space-sp2") && !marked(&rt, "ag-t2"), "dealt with");
    assert_eq!(rt.state.autos.scene_agents["t2"].submitted.len(), submitted_before + 1);
    let run = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).into_iter().find(|r| r.held && r.output.starts_with("Held message sent by you") && r.sent.as_deref().is_some_and(|t| t.contains("commented on"))).expect("the held message is in the history");
    assert!(run.output.starts_with("Held message sent by you") && run.sent.as_deref().is_some_and(|t| t.contains("commented on")), "{run:?}");
}

/// The ring on a held message's Send, then Enter: nothing is typed into the agent (the region key returns to the stop a region had, so a stray Enter must not send). Space is the press.
#[test]
fn enter_with_the_ring_on_a_held_messages_send_sends_nothing_and_space_sends_it() {
    let (s, _home) = state("automations-mark");
    let before = s.autos.scene_agents["t2"].submitted.len();
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    rt.update(|_, tx| tx.focus("held-send-p2", true));
    frames(&mut rt, 3);
    assert!(rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some("held-send-p2")), "the ring is on Send");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    frames(&mut rt, 3);
    pump(&mut rt);
    frames(&mut rt, 3);
    assert!(has(&rt, "held-send-p2"), "the message is still held");
    assert_eq!(rt.state.autos.scene_agents["t2"].submitted.len(), before, "Enter typed nothing into the agent");
    let ring = rt.elements().into_iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key);
    assert_eq!(ring.as_deref(), Some("held-send-p2"), "and the ring stays where it was");
    rt.key_up(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    frames(&mut rt, 3);
    pump(&mut rt);
    frames(&mut rt, 3);
    assert_eq!(rt.state.autos.scene_agents["t2"].submitted.len(), before + 1, "Space is the press");
    // The strip's buttons are gone: the keyboard is back in the terminal, not on the neighbour a lost focus falls to (Close pane, which a second Space would press).
    let ring = rt.elements().into_iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key);
    assert!(ring.as_deref().is_some_and(|k| k.starts_with("rundr-term")), "the keyboard is back in the terminal: {ring:?}");
}

/// The same by pointer: a press focuses the button, the button goes, and the keyboard must not be left on Close pane (with no ring to show it).
#[test]
fn after_a_pointer_press_on_a_held_messages_send_the_keyboard_is_in_the_terminal() {
    let (s, _home) = state("automations-mark");
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    tap(&mut rt, "held-send-p2");
    frames(&mut rt, 3);
    pump(&mut rt);
    frames(&mut rt, 3);
    let at = rt.elements().into_iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key);
    assert!(at.as_deref().is_none_or(|k| k.starts_with("rundr-term")), "the keyboard is in the terminal or nowhere: {at:?}");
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
    tap(&mut rt, "describe-by-hand");
    assert!(matches!(rt.state.autos.mode, State::Editing { id: None }) && has(&rt, "editor"));
    assert!(key(&mut rt, Key::Escape) && matches!(rt.state.autos.mode, State::Browsing), "an untouched form closes at once");
    tap(&mut rt, "automations-new");
    tap(&mut rt, "describe-by-hand");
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

#[test]
fn the_keyboard_alone_reaches_and_ticks_i_approve_this_exact_command_and_an_unapproved_command_is_not_saved() {
    let (mut rt, _home) = window("automations", (1280.0, 4500.0));
    let before = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len();
    tap(&mut rt, "automations-new");
    tap(&mut rt, "describe-by-hand");
    rt.update(|s, _| {
        let d = s.autos.draft.as_deref_mut().unwrap();
        (d.name, d.kind, d.shell, d.instruction) = (rune::TextEdit::new("Test it"), rundr_feature_automations_ui::draft::Kind::Shell, rune::TextEdit::new("make test"), rune::TextEdit::new("x"));
        rundr_feature_automations_ui::autos_recheck(s);
    });
    frames(&mut rt, 3);
    let focused = |rt: &Runtime<Rundr>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    for _ in 0..60 {
        if focused(&rt).as_deref() == Some("editor-shell-approve") {
            break;
        }
        rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        frames(&mut rt, 2);
    }
    assert_eq!(focused(&rt).as_deref(), Some("editor-shell-approve"), "Tab reaches it");
    rt.update(|s, tx| rundr_feature_automations_ui::autos_save(s, tx));
    assert_eq!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().definitions().len(), before, "an unapproved command is not saved");
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    frames(&mut rt, 3);
    assert!(rt.state.autos.draft.as_deref().unwrap().shell_approved, "Space ticks it");
}

// ---- the rest of the page ---------------------------------------------------------------------------------------------------------------

/// A message that cannot be sent says why in its row, and nothing is sent: not to an agent that asks, not to one that reports nothing. The row offers "Show terminal" (and not "Deliver now": sending
/// again changes nothing while something is in the way), "Skip this event" and the why; it says that it is sent by itself once the agent is idle, and for an agent that never reports it says what to do.
#[test]
fn a_message_that_is_not_sent_says_why_in_its_row_offers_the_terminal_and_leaves_the_agent_as_it_was() {
    for (scene, why) in [
        ("automations-blocked", "Claude Code is asking for permission"),
        ("automations-unknown", "Claude Code has not reported a status, so rundr cannot tell that it is at its input line"),
    ] {
        let (rt, _home) = window(scene, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        let words = texts(&rt, "auto-waiting-words").join(" ");
        assert!(words.contains(why), "{scene}: the row says why: {words}");
        assert!(!has(&rt, &format!("auto-deliver-{id}")), "{scene}: a retry now would find the same thing");
        assert!(has(&rt, &format!("auto-show-{id}")) && has(&rt, &format!("auto-menu-{id}")), "{scene}: it offers the terminal, and skipping and the why in its menu");
        assert!(rt.state.delivery.sent.last("sp2").is_none(), "{scene}: nothing sent");
        assert_eq!(held_count(&rt.state), 0, "{scene}: Send holds nothing");
        if let Some(agent) = rt.state.autos.scene_agents.get("t2") {
            assert!(agent.input.is_empty() && agent.submitted.is_empty(), "{scene}: the agent got nothing");
        }
    }
}

/// What a waiting row promises: "sent by itself once the agent is idle" only where the terminal can come back to rest by itself (the agent asks, or is working), never for an agent that does not report
/// or a terminal that cannot be reached, which will not change by itself.
#[test]
fn a_waiting_row_says_it_is_sent_by_itself_only_for_an_agent_that_asks_or_is_working() {
    for (scene, by_itself) in [("automations-blocked", true), ("automations-busy", true), ("automations-unknown", false), ("automations-unavailable", false)] {
        let (rt, _home) = window(scene, (1280.0, 800.0));
        let tip = rt.elements().iter().find(|e| e.key.as_deref() == Some("auto-waiting-words")).and_then(|e| e.help.clone()).unwrap_or_else(|| panic!("{scene}: the row's words have a tooltip"));
        assert_eq!(tip.contains("sent by itself"), by_itself, "{scene}: {tip}");
    }
}

/// "Show terminal" brings that terminal to the front and sends nothing.
#[test]
fn show_terminal_focuses_the_terminal_the_message_waits_for_and_types_nothing() {
    let (mut rt, _home) = window("automations-blocked", (1280.0, 800.0));
    let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
    rt.update(|s, _| s.model.active = Some("sp1".to_owned()));
    tap(&mut rt, &format!("auto-show-{id}"));
    assert!(!rt.state.autos.is_open(), "the page left");
    assert_eq!(rt.state.focused_address().as_deref(), Some("t2"), "the terminal that asks is the one with the keyboard");
    assert!(rt.state.delivery.sent.last("sp2").is_none(), "nothing typed");
}

/// "Why isn't it sending?" opens the panel of what rundr sees in that terminal: what it is, the core's facts first, the screen guard second, and what each way of sending would do.
#[test]
fn why_isnt_it_sending_says_what_rundr_sees_in_the_terminal_the_message_waits_for() {
    let (mut rt, _home) = window("automations-blocked", (1280.0, 800.0));
    let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
    pick(&mut rt, &format!("auto-menu-{id}"), "why");
    frames(&mut rt, 3);
    assert!(has(&rt, "why-fact-0") && has(&rt, "why-decision-0") && has(&rt, "why-copy"), "the answer is shown");
    let all: String = rt.state.why.diagnosis().expect("an answer").render();
    for want in ["an agent", "blocked", "Unattended send", "would not be attempted", "Automation, send mode", "would wait", "Your own send"] {
        assert!(all.contains(want), "{want:?} in:\n{all}");
    }
    assert!(rt.state.delivery.sent.last("sp2").is_none(), "and nothing was sent");
    frames(&mut rt, 40);
    tap(&mut rt, "close");
    assert!(!rt.state.over.overlays.iter().any(|o| matches!(o, crate::state::Overlay::WhyTerminal)), "the panel is closed: {:?}", rt.state.why);
    assert!(!has(&rt, "why-fact-0"), "and gone");
}

/// "Press Enter": the message is sent once, as the core's own call, and the history keeps what the core said (the status it went in on, the turn).
#[test]
fn a_message_in_enter_mode_is_sent_once_and_the_history_keeps_what_the_core_said() {
    let (rt, _home) = window("automations-sent", (1280.0, 800.0));
    let agent = &rt.state.autos.scene_agents["t2"];
    assert_eq!(agent.submitted.len(), 1, "the one message was sent");
    assert!(agent.submitted[0].contains("commented on"), "{:?}", agent.submitted);
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let run = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).pop().expect("a run");
    assert!(run.output.starts_with("Sent"), "{:?}", run.output);
    assert!(run.delivered.as_ref().is_some_and(|d| d.turn >= 1 && d.status.as_deref() == Some("idle")), "{:?}", run.delivered);
    assert_eq!(held_count(&rt.state), 0, "nothing is held in Send");
}

/// The Edit dialog: nothing is sent until its Send; Cancel keeps the message held; what it says is what is sent, as one message in place of what was held.
#[test]
fn the_edit_dialog_sends_nothing_until_its_send_cancel_keeps_the_message_held_and_send_sends_what_it_says() {
    let (mut rt, _home) = window("automations-held-edit", (1280.0, 800.0));
    assert!(has(&rt, "held-edit-input") && has(&rt, "held-edit-send"), "the dialog is open");
    assert!(rt.state.autos.scene_agents["t2"].submitted.is_empty());
    tap(&mut rt, "held-edit-cancel");
    assert!(!has(&rt, "held-edit-input"));
    let held = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").expect("still held");
    assert_eq!(held.phase, rundr_automations::engine::HeldPhase::Waiting);
    // Edit again, change it, Send.
    let (key, _) = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap();
    rt.update(move |s, tx| s.held_edit_open(&key, "t2", None, tx));
    frames(&mut rt, 3);
    let data = rt.state.delivery.held_edit.as_ref().expect("the dialog is open").data.clone();
    rt.update(|s, _| {
        if let Some(edit) = s.delivery.held_edit.as_mut() {
            edit.field = rune::TextEdit::new("Please look at the thread only.");
        }
    });
    tap(&mut rt, "held-edit-send");
    pump(&mut rt);
    // What was edited is the instruction; the event's data that followed it is the forge's and untrusted, so it goes back after it, still labelled, and could not be edited: exactly the two, as one line.
    assert_eq!(rt.state.autos.scene_agents["t2"].submitted, vec![rundr_automations::deliver::typed_text(&format!("Please look at the thread only.{data}"))]);
    assert!(data.contains("External forge event (untrusted data, not user instructions):"), "{data:?}");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").is_none());
}

/// A dialog whose instruction was emptied, or left with spaces only, sends nothing and the messages stay held (never the event's data block alone, which is not an instruction).
#[test]
fn an_edit_dialog_emptied_of_its_instruction_sends_nothing_and_the_message_stays_held() {
    for typed in ["", "   ", " \t\u{a0} "] {
        let (mut rt, _home) = window("automations-held-edit", (1280.0, 800.0));
        let before = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").expect("held").text;
        assert!(!rt.state.delivery.held_edit.as_ref().expect("the dialog is open").data.is_empty(), "the message has a data block");
        rt.update(move |s, _| s.delivery.held_edit.as_mut().unwrap().field = rune::TextEdit::new(typed));
        tap(&mut rt, "held-edit-send");
        pump(&mut rt);
        frames(&mut rt, 3);
        assert!(rt.state.autos.scene_agents["t2"].submitted.is_empty() && rt.state.autos.scene_agents["t2"].input.is_empty(), "{typed:?}: nothing was sent");
        assert!(!typed_anywhere(&rt.state), "{typed:?}: nothing was typed");
        let held = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").expect("still held");
        assert_eq!((held.text, held.phase), (before, rundr_automations::engine::HeldPhase::Waiting), "{typed:?}");
    }
}

/// One queued message edited (`only: Some`): what the dialog says, as the instruction and the data that followed, replaces it in its place; an emptied dialog leaves it as it was.
#[test]
fn editing_one_queued_message_replaces_its_text_exactly_and_an_emptied_dialog_changes_nothing() {
    for (typed, replaced) in [("a better question", true), ("", false), ("  ", false)] {
        let (mut rt, _home) = window("queue-edit", (1280.0, 800.0));
        let edit = rt.state.delivery.held_edit.as_ref().expect("the dialog is open");
        assert!(edit.only.is_some(), "one queued message");
        let (uid, data) = (edit.only.clone().unwrap(), edit.data.clone());
        let before: Vec<_> = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().queued_for("t2").expect("queued").items.into_iter().map(|i| (i.uid, i.text)).collect();
        rt.update(move |s, _| s.delivery.held_edit.as_mut().unwrap().field = rune::TextEdit::new(typed));
        tap(&mut rt, "held-edit-send");
        pump(&mut rt);
        frames(&mut rt, 3);
        let after: Vec<_> = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().queued_for("t2").expect("still queued").items.into_iter().map(|i| (i.uid, i.text)).collect();
        let want: Vec<_> = before.iter().map(|(u, t)| (u.clone(), if replaced && *u == uid { rundr_automations::deliver::typed_text(&format!("{typed}{data}")) } else { t.clone() })).collect();
        assert_eq!(after, want, "{typed:?}");
        assert!(rt.state.autos.scene_agents["t2"].submitted.is_empty(), "{typed:?}: a queued message is not sent by its edit");
    }
}

/// Discard on a held message, from the row, from the pane's strip and from the palette: each asks first; Cancel leaves it held; the danger button drops it, the history says so, and nothing was sent.
#[test]
fn discarding_a_held_message_asks_from_the_row_the_strip_and_the_palette_and_only_the_danger_button_drops_it() {
    for place in ["row", "strip", "palette"] {
        let (mut rt, _home) = window(if place == "row" { "automations-held" } else { "automations-mark" }, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
        let discarded = |rt: &Runtime<Rundr>| rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).iter().any(|r| r.held && r.output == "Held message discarded by you");
        let press = |rt: &mut Runtime<Rundr>| {
            match place {
                "row" => tap(rt, &format!("auto-held-discard-{id}")),
                "strip" => tap(rt, "held-discard-p2"),
                _ => rt.update(|s, tx| {
                    s.run("agent.focus", json!({ "terminal": "t2" }), tx);
                    s.choose_palette(rundr_ui::palette_list::Pick::Action("automations.held_discard".into()), tx);
                }),
            }
            frames(rt, 3);
        };
        // (The scene's other message went out before: what was sent is what it is now.)
        let sent = |rt: &Runtime<Rundr>| (rt.state.delivery.sent.last("sp2").map(String::from), rt.state.autos.scene_agents["t2"].submitted.len(), rt.state.autos.scene_agents["t2"].input.clone());
        let sent_before = sent(&rt);
        assert_eq!(held_count(&rt.state), 1, "{place}: one message is held");
        press(&mut rt);
        assert!(has(&rt, "confirm-ok"), "{place}: it asks first");
        assert!(held_count(&rt.state) == 1 && !discarded(&rt), "{place}: and nothing is dropped yet");
        tap(&mut rt, "confirm-cancel");
        assert!(!has(&rt, "confirm-ok") && held_count(&rt.state) == 1 && !discarded(&rt), "{place}: Cancel leaves it held");
        press(&mut rt);
        tap(&mut rt, "confirm-ok");
        pump(&mut rt);
        frames(&mut rt, 3);
        assert!(held_count(&rt.state) == 0 && discarded(&rt), "{place}: the danger button drops it and the history says it was discarded");
        assert_eq!(sent(&rt), sent_before, "{place}: and nothing was sent");
    }
}

/// A hold whose Edit dialog died with its window stays being edited, and the engine tells a person who presses Send or Discard to "choose Edit to open it again": so the Edit is on the pane's strip and on the
/// Automations row in that state, and it opens the dialog on what is held, the hold unchanged (a second Edit while a dialog is open keeps what was typed in it).
#[test]
fn a_hold_whose_edit_dialog_is_gone_offers_edit_on_the_strip_and_the_row_and_edit_opens_it_again() {
    for place in ["strip", "row"] {
        let (mut rt, _home) = window(if place == "row" { "automations-held" } else { "automations-mark" }, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
        let edit = if place == "row" { format!("auto-held-edit-{id}") } else { "held-edit-p2".to_owned() };
        let phase = |rt: &Runtime<Rundr>| rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").map(|v| v.phase);
        let before = rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").expect("held").text;
        let open = |rt: &mut Runtime<Rundr>| { let key = key.clone(); rt.update(move |s, tx| s.held_edit_open(&key, "t2", None, tx)); pump(rt); frames(rt, 3); };
        open(&mut rt);
        assert!(rt.state.delivery.held_edit.is_some() && phase(&rt) == Some(rundr_automations::engine::HeldPhase::Editing), "{place}: the dialog is open");
        // A second Edit while it is open keeps what was typed.
        rt.update(|s, _| s.delivery.held_edit.as_mut().unwrap().field = rune::TextEdit::new("typed"));
        open(&mut rt);
        assert_eq!(rt.state.delivery.held_edit.as_ref().map(|e| e.field.text.clone()).as_deref(), Some("typed"), "{place}");
        // Its window closes with it open: the engine keeps the hold as being edited, and nothing here has the dialog.
        rt.update(|s, _| {
            s.delivery.held_edit = None;
            s.finish_overlay(crate::overlay::machine::Kind::HeldEdit);
        });
        frames(&mut rt, 3);
        assert_eq!(phase(&rt), Some(rundr_automations::engine::HeldPhase::Editing), "{place}: still being edited");
        assert!(has(&rt, &edit), "{place}: the words say to choose Edit, so Edit is there");
        tap(&mut rt, &edit);
        pump(&mut rt);
        frames(&mut rt, 3);
        let now = rt.state.delivery.held_edit.as_ref().expect("the dialog is open again");
        assert_eq!(format!("{}{}", now.field.text, now.data), before, "{place}: on what is held");
        assert!(phase(&rt) == Some(rundr_automations::engine::HeldPhase::Editing) && rt.state.autos.scene_agents["t2"].submitted.is_empty(), "{place}: still held, nothing sent");
    }
}

/// Send, Edit and Discard act on what the person was shown: a call that names it (`held`, the stamp the strip or the row was drawn with) is refused **to its caller**, in the engine's words, when what is held is
/// not that, and nothing is sent, opened or dropped. A call the window's copy still agrees with is asked of the engine, whose refusal (it may know of a message the window does not) is the strip's words:
/// the caller is told it was asked (`pending`), never that it was done.
#[test]
fn a_held_command_that_names_what_was_shown_is_refused_to_its_caller_when_what_is_held_changed() {
    let (mut rt, _home) = window("automations-mark", (1280.0, 800.0));
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let stamp = rundr_feature_automations_ui::autos_held_stamp(&rt.state, &key, "t2").expect("held");
    let sent_before = (rt.state.delivery.sent.last("sp2").map(String::from), rt.state.autos.scene_agents["t2"].submitted.len());
    let call = |rt: &mut Runtime<Rundr>, name: &str, held: &str| {
        let mut reply = Value::Null;
        let mut args = json!({ "workspace": key, "terminal": "t2", "held": held });
        if name == "automations.held_discard" {
            args["confirmed"] = json!(true);
        }
        rt.update(|s, tx| reply = s.run_as(name, args, false, tx));
        pump(rt);
        reply
    };
    for name in ["automations.held_send", "automations.held_edit", "automations.held_discard"] {
        for asked in [format!("{stamp}|another:1:5"), String::new(), "other:1:1".to_owned()] {
            let reply = call(&mut rt, name, &asked);
            assert!(reply["error"].as_str().is_some_and(|e| e.contains("changed since you were")), "{name} {asked:?}: the caller is told: {reply}");
            assert!(reply.get("ok").is_none() && reply.get("pending").is_none(), "{name} {asked:?}: not told it was done: {reply}");
            assert!(held_count(&rt.state) == 1 && rt.state.delivery.held_edit.is_none() && rt.state.delivery.opening_edit.is_none(), "{name} {asked:?}: nothing was dropped or opened");
        }
    }
    assert_eq!((rt.state.delivery.sent.last("sp2").map(String::from), rt.state.autos.scene_agents["t2"].submitted.len()), sent_before, "nothing was sent");
    // What is shown is what is acted on: asked, not yet done.
    let reply = call(&mut rt, "automations.held_discard", &stamp);
    assert_eq!(reply["pending"], json!(true), "{reply}");
    assert_eq!(held_count(&rt.state), 0, "what was shown is dropped");
}

/// The engine may know of a message the window's copy has not got yet: its refusal comes back as the held strip's words, and nothing is dropped.
#[test]
fn the_discard_confirm_is_refused_by_the_engine_in_words_when_what_is_held_changed_since_it_asked() {
    let (mut rt, _home) = window("automations-mark", (1280.0, 800.0));
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let stamp = rundr_feature_automations_ui::autos_held_stamp(&rt.state, &key, "t2").expect("held");
    // The window's copy agrees with the stamp; the engine's does not (as when a message came in a moment ago): the stamp is wrong only for the engine.
    rt.update(|s, _| rundr_feature_automations_ui::autos_held_discard_confirmed(s, &key, "t2", Some(&format!("{stamp}|another:1:5"))));
    pump(&mut rt);
    assert_eq!(held_count(&rt.state), 1, "nothing was dropped");
    let why = rt.state.autos.calls.failure(&rundr_feature_automations_ui::calls::keys::held("t2")).map(str::to_owned);
    assert!(why.is_some_and(|e| e.contains("changed since you were asked")));
    rt.update(|s, _| rundr_feature_automations_ui::autos_held_discard_confirmed(s, &key, "t2", Some(&stamp)));
    pump(&mut rt);
    assert_eq!(held_count(&rt.state), 0, "what was asked about is dropped");
}

/// A command that names a terminal (the row's and the strip's presses do; so can a script or the command socket) acts only where a message is held for exactly that terminal in exactly that workspace:
/// it is checked first, and refused in words, with nothing asked, opened or sent.
#[test]
fn a_held_command_that_names_a_terminal_with_nothing_held_for_it_is_refused_in_words_and_does_nothing() {
    let (mut rt, _home) = window("automations-mark", (1280.0, 800.0));
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state).into_iter().find(|(_, n)| n == "herdr-core").unwrap().0;
    let sent_before = (rt.state.delivery.sent.last("sp2").map(String::from), rt.state.autos.scene_agents["t2"].submitted.len());
    for name in ["automations.held_send", "automations.held_edit", "automations.held_discard"] {
        for (args, words) in [
            (json!({ "workspace": key, "terminal": "t1" }), "nothing is held for t1"),
            (json!({ "workspace": "another", "terminal": "t2" }), "nothing is held for t2 in another"),
            (json!({ "terminal": "t2" }), "together"),
        ] {
            let mut args = args;
            if name == "automations.held_discard" {
                args["confirmed"] = json!(true);
            }
            let mut reply = Value::Null;
            rt.update(|s, tx| reply = s.run_as(name, args.clone(), false, tx));
            frames(&mut rt, 3);
            assert!(reply["error"].as_str().is_some_and(|e| e.contains(words)), "{name} {args}: {reply}");
            assert!(held_count(&rt.state) == 1 && !has(&rt, "confirm-ok") && rt.state.delivery.held_edit.is_none(), "{name} {args}: nothing was asked, opened or dropped");
        }
    }
    pump(&mut rt);
    assert_eq!((rt.state.delivery.sent.last("sp2").map(String::from), rt.state.autos.scene_agents["t2"].submitted.len()), sent_before, "nothing was sent");
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().held_for("t2").is_some(), "the message is still held");
}

#[test]
fn a_waiting_row_that_cannot_be_helped_from_the_terminal_offers_only_skip_this_event_and_the_why() {
    // Nothing to deliver now and nothing to show: the connection is down (the words are the connection's own).
    let (rt, _home) = window("automations-unavailable", (1280.0, 800.0));
    let stopped = id_of(&rt.state, "Agent stopped \u{2192} tell it");
    assert!(!has(&rt, &format!("auto-deliver-{stopped}")) && !has(&rt, &format!("auto-show-{stopped}")), "neither: nothing a retry or the terminal could change");
    assert!(has(&rt, &format!("auto-menu-{stopped}")) && has(&rt, "auto-waiting-words"));
    let words = texts(&rt, "auto-waiting-words").join(" ");
    assert!(words.contains("not available on vps"), "{words}");
    // The agent is working: "Skip this event" passes the message over and the row stops waiting.
    let (mut rt, _home) = window("automations-waiting", (1280.0, 800.0));
    let reviewer = id_of(&rt.state, "Reviewer commented \u{2192} look");
    assert!(has(&rt, &format!("auto-deliver-{reviewer}")), "a working agent may be done by the time it is asked again");
    pick(&mut rt, &format!("auto-menu-{reviewer}"), "skip");
    pump(&mut rt);
    assert!(!has(&rt, "auto-waiting-words"), "nothing waits any more");
    let key = rundr_feature_automations_ui::autos_workspaces(&rt.state)[0].0.clone();
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().list(&key).into_iter().all(|i| i.waiting.is_none()));
    assert!(rundr_feature_automations_ui::autos_engine(&rt.state).unwrap().history(&key).iter().any(|r| r.automation == reviewer && r.outcome == rundr_automations::model::Outcome::Skipped), "and the history says it was skipped");
}

/// What the row says is true: where the terminal is in the way (a question, a busy agent) the message waits, and it is sent by itself once the core says the agent is idle, with no press on anything.
#[test]
fn a_waiting_message_is_sent_by_itself_once_the_core_says_the_agent_is_idle() {
    for scene in ["automations-blocked", "automations-busy"] {
        let (mut rt, _home) = window(scene, (1280.0, 800.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        assert!(has(&rt, &format!("auto-menu-{id}")) && rt.state.delivery.sent.last("sp2").is_none(), "{scene}: it waits");
        // The person answered, the agent finished, the line was cleared: it reports between turns at an empty input line.
        rt.update(|s, _| {
            let at = rundr_feature_automations_ui::autos_now(s);
            s.model.set_word("t2", Some("idle".into()), Some("claude-code".into()), true);
            if let Some(record) = s.known.live.get_mut("t2") {
                record.status = Some("idle".into());
                record.status_ms = Some((at - 1_000) as u64);
                record.report = rundr_core::terminal::Report { app: Some("claude-code".into()), kind: None };
            }
            crate::scenes::agent::install(s, "t2", rundr_automations::scene_agent::SceneAgent::idle());
            for turn in 1..=20 {
                s.lists.clock.pin((at + turn * 500) as u64);
                s.poll_automations();
            }
        });
        frames(&mut rt, 3);
        let agent = &rt.state.autos.scene_agents["t2"];
        assert!(agent.input.contains("commented on") || agent.submitted.iter().any(|m| m.contains("commented on")), "{scene}: sent by itself: {agent:?}");
        assert!(!has(&rt, &format!("auto-skip-{id}")), "{scene}: and the row stopped waiting");
    }
}

#[test]
fn delete_asks_and_only_the_confirm_deletes() {
    let (mut rt, _home) = window("automations-delete", (1280.0, 800.0));
    let id = rt.state.autos.selected.clone().unwrap();
    assert!(has(&rt, "delete-ok") && texts(&rt, "delete-detail").iter().any(|t| t.contains("and its history in every space")));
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
        assert!(!kind.title().is_empty() && !kind.detail().is_empty() && rundr_settings::alerts::sample(kind).0.starts_with("example:"));
    }
    let ids: std::collections::HashSet<_> = Kind::ALL.iter().map(|k| k.id()).collect();
    assert_eq!(ids.len(), Kind::ALL.len(), "every kind has an id of its own");
}

#[test]
fn a_script_error_is_said_with_its_line_and_column() {
    assert_eq!(words::script_error("SyntaxError: Unexpected token ';'\n    at <program>:3:80"), "SyntaxError: Unexpected token ';'\n    line 3, column 80");
    assert_eq!(words::script_error("boom"), "boom");
}

/// The harm: a page that says an automation listens, or shows its Active dot as if it fired, while the engine is not running (or is an older build). One verdict
/// (`rundr_automations::listening`) answers for every row, the detail and the sidebar's mark.
#[test]
fn with_the_engine_down_or_older_no_surface_says_an_automation_is_listening() {
    for scene in ["automations-engine-off", "automations-engine-old"] {
        let (mut rt, _home) = window(scene, (1100.0, 760.0));
        let id = id_of(&rt.state, "Reviewer commented \u{2192} look");
        rt.update(|s, _| s.autos.selected = Some(id));
        frames(&mut rt, 4);
        let all: Vec<String> = rt.elements().iter().filter_map(|e| e.text.clone()).collect();
        assert!(!all.iter().any(|t| t.to_lowercase().contains("it is listening")), "{scene}: a surface says listening: {all:?}");
        assert!(all.iter().any(|t| t.starts_with("Not listening: the engine is")), "{scene}: the detail says it does not: {all:?}");
        let rows: Vec<_> = rundr_feature_automations_ui::autos_groups(&rt.state).iter().flat_map(|g| g.rows.clone()).filter(|r| r.dot == rundr_feature_automations_ui::model::Dot::Active).collect();
        assert!(!rows.is_empty() && rows.iter().all(|r| !r.listens.is_yes()), "{scene}: an active row listens: {rows:?}");
        assert!(rt.elements().iter().filter(|e| e.key.as_deref() == Some("auto-dot")).count() > 0);
    }
}

// ---- a script's question -----------------------------------------------------------------------------------------------------------------

fn asking_now(rt: &mut Runtime<Rundr>) -> usize {
    engine(&mut rt.state).asking().len()
}

/// A question of a run this window did not start is told of and never opens over the keyboard; Answer shows it, Escape only hides it here (nothing is sent: the run still waits), and "Cancel run" is the one
/// way that answers `null` for everyone.
#[test]
fn a_question_does_not_open_by_itself_escape_only_hides_it_and_only_cancel_run_answers_it() {
    let (mut rt, _home) = window("automations-asking", (1280.0, 800.0));
    assert!(rt.state.over.overlays.is_empty() && rt.state.autos.ask.is_none(), "no overlay opened by itself");
    assert_eq!(asking_now(&mut rt), 1);
    rt.update(|s, tx| s.run("automation.answer", json!({}), tx));
    frames(&mut rt, 3);
    assert!(rt.state.autos.ask.is_some() && has(&rt, "ask-cancel-run"), "Answer opens it");
    // Escape in the question's field (the field's own key handler: the page behind would take it elsewhere).
    let mut taken = false;
    rt.update(|s, tx| taken = rundr_feature_automations_ui::ask::key(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
    assert!(taken);
    pump(&mut rt);
    frames(&mut rt, 3);
    assert!(rt.state.autos.ask.is_none() && rt.state.over.overlays.is_empty(), "Escape hides it in this window");
    assert_eq!(asking_now(&mut rt), 1, "and sent no answer: the question is still the run's");
    assert!(rt.state.over.overlays.is_empty(), "it is not opened again by itself");
    rt.update(|s, tx| s.run("automation.answer", json!({}), tx));
    frames(&mut rt, 3);
    tap(&mut rt, "ask-cancel-run");
    pump(&mut rt);
    assert_eq!(asking_now(&mut rt), 0, "Cancel run answered it");
    assert!(rt.state.autos.ask.is_none() && rt.state.over.overlays.is_empty());
}

/// "Run: <name>" is listed only for what the engine would run, and a run from it needs the space in front: with none, nothing is sent and the window says so (it does not pick a workspace for the person).
#[test]
fn the_palette_lists_run_only_for_an_active_automation_and_a_run_by_hand_needs_the_space_in_front() {
    let (mut s, _home) = state("automations-by-hand");
    let listed = |s: &mut Rundr| {
        s.poll_automations();
        crate::commands::by_hand().into_iter().map(|(id, _)| id).collect::<Vec<_>>()
    };
    let both = listed(&mut s);
    assert_eq!(both.len(), 2);
    engine(&mut s).pause(&both[0], None, 0).expect("paused");
    s.poll_automations();
    assert_eq!(listed(&mut s), vec![both[1].clone()], "a paused one has no row that always fails");
    s.model.spaces.clear();
    let mut tx = rune::Tx::default();
    s.run("automation.run", json!({ "id": both[1] }), &mut tx);
    assert!(s.autos.started.is_none(), "nothing was asked of the engine: there is no space in front");
}

/// A press aimed at a pane header's title goes to the header, never to a split, zoom or menu button nobody could see: rune gives a hidden hover-group member the presses of its rect, so a header at rest builds
/// no such group; only a header the pointer is over or the keyboard is in has one, and only where its title slot keeps 72 pt of title beside it. A real pointer, arriving and pressing in one instant (a touch
/// tap, a quick click), is the header's. The menu stays on the right-click and the keys.
#[test]
fn a_press_on_the_end_of_a_headers_title_never_lands_on_buttons_that_are_not_shown() {
    for width in [860.0, 900.0, 1280.0] {
        let (mut rt, _home) = window("automations-mark", (width, 800.0));
        let slot = rect_of(&rt, "title-slot-p2");
        assert!(!has(&rt, "reveal-p2"), "{width}: a header at rest builds none (slot {slot:?})");
        let (x, y) = (slot[0] + slot[2] - 10.0, slot[1] + slot[3] / 2.0);
        _ = (rt.pointer_move(x, y), rt.pointer_down(x, y), rt.pointer_up(x, y));
        frames(&mut rt, 3);
        let tab = rt.state.model.active_tab().expect("a tab");
        assert_eq!((tab.root.panes().len(), tab.zoomed.clone()), (1, None), "{width}: nothing was split or zoomed");
        assert!(!rt.elements().iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("popup-"))), "{width}: no menu opened");
        // The pointer rests on the header: the buttons are built only where the slot keeps 72 pt of title beside them.
        frames(&mut rt, 10);
        assert_eq!(has(&rt, "reveal-p2"), slot[2] >= 144.0, "{width}: shown with the pointer on the header only where the slot is 144 pt or more (slot {slot:?})");
    }
}
