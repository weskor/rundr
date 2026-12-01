//! The Agents sidebar's unfolding rows, in process: the `agents` scenes drawn by rune's runtime at 1280x800 and read back as elements (keys, rects,
//! text, fills), pressed with the pointer and the keyboard. No GPU and no core. The scenes pin the activity clock, so a time reads the same in every run;
//! a test moves it with `activity_clock.pin`.

use crate::scenes::activity_scenes::NOW;
use crate::settings::{self, Theme};
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rune_kit::shell::{INDENT, ROW_HEIGHT};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

thread_local! {
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("activity-test");
}

fn window(scene: &str, dark: bool) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.clone()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, super::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s.settings.theme = if dark { Theme::Dark } else { Theme::Light };
    crate::theme::apply(&s.settings);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, super::view, (1280.0, 800.0), Env::new(dark, 1.0), text);
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn find(rt: &Runtime<Rundr>, key: &str) -> Option<rune::ElementInfo> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn get(rt: &Runtime<Rundr>, key: &str) -> rune::ElementInfo {
    find(rt, key).unwrap_or_else(|| panic!("no element {key:?}"))
}

fn press(rt: &mut Runtime<Rundr>, key: &str) {
    let [x, y, w, h] = get(rt, key).rect;
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 30);
}

fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    get(rt, key).text.unwrap_or_default()
}

#[test]
fn a_chevron_is_on_the_rows_that_have_something_to_unfold_and_not_on_the_one_that_has_nothing() {
    let rt = window("agents", true);
    // t1 and t4 have a last line and sub-agents, t2 a line and one; t3 reports no title and has no sub-agents.
    for t in ["t1", "t2", "t4"] {
        let chevron = get(&rt, &format!("ag-toggle-{t}"));
        assert_eq!(chevron.label.as_deref(), Some("Show activity"), "{t}");
        assert_eq!(chevron.role, "button");
        assert!(chevron.focusable, "{t}: Tab reaches it");
    }
    assert!(find(&rt, "ag-t3").is_some(), "the omp agent has its row");
    assert!(find(&rt, "ag-toggle-t3").is_none(), "no empty disclosure");
    // Folded: none of the unfolded rows are there, and no sub-agent is drawn twice (the old tree lines are gone).
    assert!(rt.elements().iter().all(|e| !e.key.as_deref().is_some_and(|k| k.starts_with("act-") || k.starts_with("sub-"))));
}

#[test]
fn pressing_the_chevron_unfolds_the_agent_one_indent_in_on_the_row_height_and_pressing_it_again_folds_it() {
    let mut rt = window("agents", true);
    let row = get(&rt, "ag-t1").rect;
    press(&mut rt, "ag-toggle-t1");
    assert_eq!(rt.state.ui.agents_open, ["t1"], "the choice is kept in the app's own state");
    assert_eq!(get(&rt, "ag-toggle-t1").label.as_deref(), Some("Hide activity"));
    assert_eq!(get(&rt, "ag-toggle-t1").help.as_deref(), Some("Hide activity"));
    let mut under = row[1] + row[3];
    for key in ["act-t1", "sub-t11", "sub-t12", "sub-t13"] {
        let r = get(&rt, key).rect;
        assert_eq!((r[0], r[3]), (row[0] + INDENT, ROW_HEIGHT), "{key}: one indent in, a row high");
        assert_eq!(r[2], row[2] - INDENT, "{key}: to the row's end");
        assert!((r[1] - under).abs() < 0.5, "{key}: directly under the one before it ({r:?}, expected y {under})");
        under = r[1] + r[3];
    }
    assert_eq!(text_of(&rt, "act-time-t1"), "3m 05s", "the agent's state last changed 185 s before the pinned moment");
    assert_eq!(get(&rt, "act-t1").help.as_deref(), Some("Add the activity rows to the Agents sidebar"), "the whole line is the tooltip");
    // The agents that stayed folded are untouched.
    assert!(find(&rt, "act-t2").is_none() && find(&rt, "sub-t21").is_none());
    press(&mut rt, "ag-toggle-t1");
    assert!(find(&rt, "act-t1").is_none() && find(&rt, "sub-t11").is_none(), "folded again");
    assert!(rt.state.ui.agents_open.is_empty());
}

#[test]
fn the_chevron_is_reached_by_tab_and_opened_with_space_without_pressing_the_row_it_is_in() {
    let mut rt = window("agents", true);
    let focused = |rt: &Runtime<Rundr>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    let mut reached = false;
    for _ in 0..80 {
        rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        frames(&mut rt, 2);
        if focused(&rt).as_deref() == Some("ag-toggle-t2") {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab never reached the chevron of t2");
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    frames(&mut rt, 30);
    assert_eq!(rt.state.ui.agents_open, ["t2"]);
    assert!(find(&rt, "sub-t21").is_some());
    assert_eq!(rt.state.is_peeking(), None, "the row's own press did not run");
}

#[test]
fn a_press_on_a_sub_agent_row_peeks_at_it_and_the_chevron_does_not_focus_the_agent() {
    let mut rt = window("agents-open", true);
    press(&mut rt, "sub-t12");
    assert_eq!(rt.state.is_peeking(), Some("t12"));
    let mut rt = window("agents", true);
    let before = rt.state.model.focused_pane();
    press(&mut rt, "ag-toggle-t2");
    assert_eq!(rt.state.model.focused_pane(), before, "unfolding is not a press on the agent's row");
}

#[test]
fn the_clock_asks_for_a_frame_only_when_a_time_on_screen_reads_differently() {
    let mut rt = window("agents-open", true);
    let tick = |rt: &mut Runtime<Rundr>, ms: u64| {
        rt.state.activity_clock.pin(ms);
        rt.state.activity_tick()
    };
    // Counting in seconds: each second reads differently.
    assert!(tick(&mut rt, NOW + 1_000), "the first look finds what the view has not been told");
    assert!(!tick(&mut rt, NOW + 1_500), "half a second on reads the same second");
    assert!(tick(&mut rt, NOW + 2_000));
    assert!(tick(&mut rt, NOW + 3_000));
    // Counting in minutes (an hour and more): at most one word of each of the four times (two lines, two sub-agents) changes in a minute, not one a second.
    assert!(tick(&mut rt, NOW + 3_600_000));
    let asked = (1..=60).filter(|s| tick(&mut rt, NOW + 3_600_000 + s * 1_000)).count();
    assert!((1..=4).contains(&asked), "{asked} of 60 seconds asked");
}

#[test]
fn a_running_sub_agent_counts_on_with_the_clock_and_a_done_one_keeps_the_time_it_ran() {
    let mut rt = window("agents-open", true);
    assert_eq!(text_of(&rt, "sub-time-t11"), "2m 05s", "running: since it started");
    assert_eq!(text_of(&rt, "sub-time-t12"), "1m 00s", "done: from its start to its last change");
    assert_eq!(text_of(&rt, "sub-time-t13"), "1m 00s", "failed: the same, frozen");
    assert_eq!(text_of(&rt, "sub-time-t21"), "1m 10s", "waiting for an answer counts on");
    rt.update(|s, _| s.activity_clock.pin(NOW + 3_600_000));
    frames(&mut rt, 40);
    assert_eq!(text_of(&rt, "sub-time-t11"), "1h 02m");
    assert_eq!(text_of(&rt, "sub-time-t21"), "1h 01m");
    assert_eq!(text_of(&rt, "sub-time-t12"), "1m 00s");
    assert_eq!(text_of(&rt, "sub-time-t13"), "1m 00s");
}

#[test]
fn the_empty_list_is_one_faint_line_and_the_old_paragraph_is_gone() {
    for dark in [true, false] {
        let rt = window("agents-empty", dark);
        let line = get(&rt, "no-agents");
        assert_eq!(line.rect[3], 28.0, "one line, not a paragraph");
        let said: Vec<_> = rt.elements().into_iter().filter(|e| e.text.as_deref().is_some_and(|t| t.contains("agent"))).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].text.as_deref(), Some("No agents"));
        assert_eq!(said[0].text_color, Some(crate::theme::kit(dark).c.text_faint), "dark: {dark}");
        assert!(!rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.contains("status yet"))));
    }
}

#[test]
fn the_sub_agents_marks_are_the_status_dot_in_each_state_s_colour_in_both_themes_and_a_spinner_while_it_works() {
    for dark in [true, false] {
        let rt = window("agents-open", dark);
        let pal = crate::theme::pal(dark);
        for (sub, state) in [("t12", "connected"), ("t13", "failed"), ("t21", "needs_auth")] {
            let mark = get(&rt, &format!("sub-mark-{sub}"));
            let dot = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("mcp-status-dot") && within(&e.path, &format!("sub-mark-{sub}"))).unwrap_or_else(|| panic!("{sub}: no dot in {mark:?}"));
            assert_eq!(dot.fill, opencode_ui::widgets::status_ink(pal, state), "{sub} ({state}), dark: {dark}");
        }
        let running = rt.elements().into_iter().any(|e| e.key.as_deref() == Some("ring") && within(&e.path, "sub-mark-t11"));
        assert!(running, "the running sub-agent has the ring spinner, dark: {dark}");
        assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("mcp-status-dot") && within(&e.path, "sub-mark-t11")), "and no dot");
    }
}

fn within(path: &str, key: &str) -> bool {
    path.split('/').any(|seg| seg == key)
}

#[test]
fn the_group_headers_counts_and_status_marks_of_the_rows_are_as_they_were() {
    let rt = window("agents-open", true);
    assert_eq!(text_of(&rt, "agents-count-sec-4"), "2");
    assert_eq!(text_of(&rt, "agents-count-sec-3"), "1");
    // The agent's own status mark is still the last thing in its row, and the chevron is before it.
    let row = get(&rt, "ag-t1").rect;
    let chevron = get(&rt, "ag-toggle-t1").rect;
    assert!(chevron[0] + chevron[2] < row[0] + row[2] - 20.0 && chevron[0] > row[0] + 100.0, "{chevron:?} in {row:?}");
}

#[test]
fn the_rail_has_no_rows_and_no_chevrons() {
    let rt = window("agents-rail", true);
    assert!(rt.elements().iter().all(|e| !e.key.as_deref().is_some_and(|k| k.starts_with("ag-") || k.starts_with("act-") || k.starts_with("sub-"))));
}

#[test]
fn an_open_choice_is_saved_in_ui_json_never_in_the_layout_and_an_old_file_without_it_loads_folded() {
    let mut ui = crate::state::Ui::default();
    assert!(!serde_json::to_string(&ui).unwrap().contains("agents_open"), "nothing open, nothing written");
    ui.agents_open = vec!["t1".into(), "vps/t20".into()];
    let back: crate::state::Ui = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
    assert_eq!(back.agents_open, ["t1", "vps/t20"]);
    let old: crate::state::Ui = serde_json::from_str(r#"{"sidebar_width": 300.0}"#).unwrap();
    assert!(old.agents_open.is_empty());
}

#[test]
fn an_agent_that_ended_is_forgotten_but_one_of_a_machine_not_heard_from_yet_is_kept() {
    use crate::agents::{Kid, forget_ended};
    let kid = |address: &str, live: bool| Kid { address: address.into(), parent: None, live, status: None };
    let mut open: Vec<String> = ["t1", "t2", "vps/t5"].map(String::from).into();
    assert!(forget_ended(&mut open, &[kid("t1", true), kid("t2", false)]));
    assert_eq!(open, ["t1", "vps/t5"], "t2 ended; vps has not listed anything yet");
    assert!(!forget_ended(&mut open, &[kid("t1", true), kid("vps/t5", true)]));
}
