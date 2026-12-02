//! Tabs and panes dragged by a scripted pointer, in process: rune's runtime lays the `drag` scene out and takes the presses, moves and releases; what
//! is read back is the model (the order of the tabs, the panes of a tab, the terminals there are) and the drawing (the lifted copy, the line, the rings).
//! Every kind of drop is made and every way of not dropping: Escape, the pointer taken away, a release over nothing, a target that is refused. No
//! terminal is lost in any of them (the test counts them before and after).

use super::machine::{Event, State};
use crate::settings;
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime, Tx};
use serde_json::json;

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

thread_local! {
    /// The folder the windows of this test keep their files in (see `views::window_tests`).
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("drag-test");
}

pub(crate) fn window(scene: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.clone()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let _ = std::fs::remove_dir_all(&home);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    settle(&mut rt);
    rt
}

pub(crate) fn settle(rt: &mut Runtime<Rundr>) {
    // Long enough for what the drag drew to have left (its elements fade as they go) and for the springs to land.
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
}

pub(crate) fn rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

pub(crate) fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some(key))
}

pub(crate) fn centre(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// Presses on the middle of `key` and moves along `path`, a frame between moves; the button stays down.
fn lift(rt: &mut Runtime<Rundr>, key: &str, path: &[(f32, f32)]) {
    let (x, y) = centre(rect(rt, key));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    for (px, py) in path {
        rt.pointer_move(*px, *py);
        rt.frame(1.0 / 60.0);
    }
}

fn release(rt: &mut Runtime<Rundr>, at: (f32, f32)) {
    rt.pointer_up(at.0, at.1);
    settle(rt);
}

pub(crate) fn escape(rt: &mut Runtime<Rundr>) {
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    settle(rt);
}

/// The tabs of a space in order, and the panes of each tab (the model, not the drawing).
pub(crate) fn shape(s: &Rundr) -> Vec<String> {
    s.model.spaces.iter().map(|sp| format!("{}[{}]", sp.id, sp.tabs.iter().map(|t| format!("{}({})", t.id, t.root.panes().iter().map(|n| n.id.as_str()).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(" "))).collect()
}

pub(crate) fn terminals(s: &Rundr) -> usize {
    s.model.all_addresses().len()
}

const WIDE: (f32, f32) = (1280.0, 800.0);

/// A point on the left edge of pane `p`, a quarter in: where a drop splits it to its left.
fn edge_of(rt: &Runtime<Rundr>, pane: &str, left: bool) -> (f32, f32) {
    let r = rect(rt, &format!("pane-{pane}"));
    (if left { r[0] + 6.0 } else { r[0] + r[2] - 6.0 }, r[1] + r[3] / 2.0)
}

fn dragged_nothing(rt: &Runtime<Rundr>) {
    assert!(matches!(rt.state.drag.state, State::Idle | State::Dropped), "{:?}", rt.state.drag.state);
    for key in ["drag-lifted-tab", "drag-lifted-pane", "drag-line", "drag-combine", "drag-join", "drop-preview"] {
        assert!(!has(rt, key), "{key} is still drawn");
    }
}

// ---- the drops -------------------------------------------------------------------------------------------------------------------

#[test]
fn a_tab_dragged_along_the_strip_lands_where_the_line_showed_and_is_the_shown_one() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let (c3, y) = centre(rect(&rt, "t-tab3"));
    lift(&mut rt, "t-tab1", &[(c3 - 20.0, y), (c3 + 40.0, y)]);
    // Lifted: its copy hangs from the pointer, the line is where it would land, the tab it left is dimmed in its place.
    assert!(has(&rt, "drag-lifted-tab") && has(&rt, "drag-line"), "the copy and the line");
    settle(&mut rt);
    let line = rect(&rt, "drag-line");
    let right_of_3 = rect(&rt, "t-tab3");
    assert!((line[0] + 1.0 - (right_of_3[0] + right_of_3[2] + 3.0)).abs() < 1.5, "the line is at the seam after tab3: {line:?} {right_of_3:?}");
    assert_eq!(line[2], 2.0, "2 pt wide");
    release(&mut rt, (c3 + 40.0, y));
    assert_eq!(shape(&rt.state)[0], "sp1[tab2(p3) tab3(p4) tab1(p1,p2)]");
    assert_eq!(rt.state.model.active_tab().map(|t| t.id.as_str()), Some("tab1"), "the tab carried is the shown one");
    assert_eq!(terminals(&rt.state), before);
    dragged_nothing(&rt);
}

#[test]
fn a_tab_dropped_on_another_spaces_row_moves_there_with_its_panes() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let row = centre(rect(&rt, "space-sp2"));
    lift(&mut rt, "t-tab3", &[(row.0, row.1 - 40.0), row]);
    assert!(has(&rt, "drag-join"), "the row that would take it is ringed");
    release(&mut rt, row);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab2(p3)]");
    assert_eq!(shape(&rt.state)[1], "sp2[tab4(p5) tab3(p4)]");
    assert_eq!(terminals(&rt.state), before);
    assert_eq!(rt.state.model.active.as_deref(), Some("sp1"), "the person stays where they are");
    dragged_nothing(&rt);
}

#[test]
fn a_tab_dropped_on_a_pane_edge_splits_the_shown_tab_with_it() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let at = edge_of(&rt, "p1", true);
    lift(&mut rt, "t-tab2", &[(at.0 + 80.0, at.1), at]);
    assert!(has(&rt, "drop-preview"), "the half it would take");
    let wash = rect(&rt, "drop-preview");
    let frame = rect(&rt, "pane-p1");
    assert!((wash[2] - frame[2] / 2.0).abs() < 1.5 && (wash[0] - frame[0]).abs() < 1.5, "the left half: {wash:?} of {frame:?}");
    release(&mut rt, at);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p3,p1,p2) tab3(p4)]", "tab2's pane is now the first of tab1");
    assert_eq!(rt.state.model.active_tab().map(|t| t.id.as_str()), Some("tab1"));
    assert_eq!(terminals(&rt.state), before);
}

#[test]
fn a_tab_held_over_another_combines_with_it_after_the_dwell_and_not_before() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let over = centre(rect(&rt, "t-tab1"));
    lift(&mut rt, "t-tab3", &[(over.0 + 30.0, over.1), over]);
    settle(&mut rt);
    assert!(has(&rt, "drag-line") && !has(&rt, "drag-combine"), "until it is held the place is a line");
    let due = rt.state.drag.state.dwell_due().expect("a count is running over another tab");
    // The clock reaches it: the ring.
    rt.state.drag_step(Event::Tick { now: due + 0.001 }, &mut Tx::default());
    rt.invalidate();
    settle(&mut rt);
    assert!(has(&rt, "drag-combine") && !has(&rt, "drag-line"), "armed: the tab rings");
    release(&mut rt, over);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p4,p2) tab2(p3)]", "tab3's pane went beside the focused pane of tab1 (p1), on its right");
    assert_eq!(terminals(&rt.state), before);
    // A release before the dwell is a place, not a combine: over the middle of the first tab, tab3 lands after it.
    let mut rt = window("drag", WIDE);
    let over = centre(rect(&rt, "t-tab1"));
    lift(&mut rt, "t-tab3", &[(over.0 + 30.0, over.1), over]);
    release(&mut rt, over);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab3(p4) tab2(p3)]");
}

#[test]
fn a_pane_header_dropped_on_another_panes_edge_goes_beside_it_and_on_its_middle_swaps() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let at = edge_of(&rt, "p2", false);
    lift(&mut rt, "header-p1", &[(at.0 - 120.0, at.1), at]);
    assert!(has(&rt, "drag-lifted-pane") && has(&rt, "drop-preview"));
    release(&mut rt, at);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p2,p1) tab2(p3) tab3(p4)]");
    assert_eq!(terminals(&rt.state), before);
    // The middle swaps the two back.
    let mut rt = window("drag", WIDE);
    let mid = centre(rect(&rt, "pane-p2"));
    lift(&mut rt, "header-p1", &[(mid.0 - 120.0, mid.1), mid]);
    release(&mut rt, mid);
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p2,p1) tab2(p3) tab3(p4)]");
    assert_eq!(terminals(&rt.state), before);
}

#[test]
fn a_pane_header_dropped_on_the_strip_becomes_a_tab_of_its_own() {
    let mut rt = window("drag", WIDE);
    let before = terminals(&rt.state);
    let r = rect(&rt, "t-tab2");
    let at = (r[0] + r[2] - 4.0, r[1] + r[3] / 2.0);
    lift(&mut rt, "header-p2", &[(at.0, at.1 + 80.0), at]);
    assert!(has(&rt, "drag-line"), "a place between two tabs");
    release(&mut rt, at);
    let shape = shape(&rt.state);
    assert!(shape[0].starts_with("sp1[tab1(p1) tab2(p3) ") && shape[0].contains("(p2)") && shape[0].ends_with("tab3(p4)]"), "{shape:?}");
    assert_eq!(rt.state.model.active_tab().map(|t| t.root.panes().len()), Some(1), "the new tab is shown");
    assert_eq!(terminals(&rt.state), before);
}

// ---- the ways of not dropping ------------------------------------------------------------------------------------------------------

/// Every drag of the lot, lifted to a place that takes it: (the element to take, where to carry it).
fn lifts(rt: &Runtime<Rundr>) -> Vec<(&'static str, (f32, f32))> {
    vec![
        ("t-tab1", centre(rect(rt, "t-tab3"))),
        ("t-tab3", centre(rect(rt, "space-sp2"))),
        ("t-tab2", edge_of(rt, "p1", true)),
        ("header-p1", edge_of(rt, "p2", false)),
        ("header-p2", centre(rect(rt, "t-tab2"))),
    ]
}

#[test]
fn escape_mid_drag_puts_everything_back_for_every_kind_of_drag() {
    for n in 0..5 {
        let mut rt = window("drag", WIDE);
        let (key, to) = lifts(&rt)[n];
        let (shape_before, terminals_before) = (shape(&rt.state), terminals(&rt.state));
        lift(&mut rt, key, &[(to.0 + 20.0, to.1 + 2.0), to]);
        assert!(rt.state.drag.state.active() && rt.state.drag.state.intent().is_some(), "{key} is lifted over a target");
        escape(&mut rt);
        assert_eq!(shape(&rt.state), shape_before, "{key}: Escape leaves the layout as it was");
        assert_eq!(terminals(&rt.state), terminals_before);
        dragged_nothing(&rt);
        // The button comes up later: nothing happens then either.
        release(&mut rt, to);
        assert_eq!(shape(&rt.state), shape_before, "{key}: the release after an Escape drops nothing");
        dragged_nothing(&rt);
    }
}

#[test]
fn the_pointer_taken_away_cancels_a_drag_the_same_way() {
    for n in 0..5 {
        let mut rt = window("drag", WIDE);
        let (key, to) = lifts(&rt)[n];
        let shape_before = shape(&rt.state);
        lift(&mut rt, key, &[(to.0 + 20.0, to.1 + 2.0), to]);
        rt.cancel_pointer();
        settle(&mut rt);
        assert_eq!(shape(&rt.state), shape_before, "{key}");
        dragged_nothing(&rt);
    }
}

#[test]
fn a_release_over_nothing_drops_nothing_and_loses_nothing() {
    for (key, to) in [("t-tab1", (458.0, 400.0)), ("t-tab3", (458.0, 400.0)), ("header-p1", (60.0, 780.0)), ("header-p2", (60.0, 780.0))] {
        let mut rt = window("drag", WIDE);
        let (shape_before, terminals_before) = (shape(&rt.state), terminals(&rt.state));
        lift(&mut rt, key, &[(to.0 + 20.0, to.1), to]);
        release(&mut rt, to);
        assert_eq!(shape(&rt.state), shape_before, "{key} released over nothing");
        assert_eq!(terminals(&rt.state), terminals_before);
        dragged_nothing(&rt);
    }
}

#[test]
fn a_target_that_is_refused_shows_nothing_and_drops_nothing() {
    let mut rt = window("drag", WIDE);
    let shape_before = shape(&rt.state);
    // Another machine's space; the tab's own panes (it is the shown tab); the middle of a pane for a tab.
    let vps = centre(rect(&rt, "space-vps/sp3"));
    lift(&mut rt, "t-tab3", &[(vps.0, vps.1 - 30.0), vps]);
    assert!(!has(&rt, "drag-join"), "a tab does not move to the machine its terminals are not on");
    release(&mut rt, vps);
    let mid = centre(rect(&rt, "pane-p1"));
    lift(&mut rt, "t-tab1", &[(mid.0 + 20.0, mid.1), mid]);
    assert!(!has(&rt, "drop-preview"), "the shown tab is not dropped on its own panes");
    release(&mut rt, mid);
    lift(&mut rt, "t-tab2", &[(mid.0 + 20.0, mid.1), mid]);
    assert!(!has(&rt, "drop-preview"), "the middle of a pane takes no tab");
    release(&mut rt, mid);
    assert_eq!(shape(&rt.state), shape_before);
}

#[test]
fn the_last_tab_of_a_space_does_not_move_to_another() {
    let mut rt = window("drag", WIDE);
    let before = (shape(&rt.state), terminals(&rt.state));
    rt.state.run("space.select", json!({ "id": "sp2" }), &mut Tx::default());
    rt.invalidate();
    settle(&mut rt);
    let sp1 = centre(rect(&rt, "space-sp1"));
    lift(&mut rt, "t-tab4", &[(sp1.0, sp1.1 + 40.0), sp1]);
    assert!(!has(&rt, "drag-join"));
    release(&mut rt, sp1);
    assert_eq!((shape(&rt.state), terminals(&rt.state)), before);
}

#[test]
fn a_press_without_a_drag_is_still_a_click_that_selects() {
    let mut rt = window("drag", WIDE);
    let (x, y) = centre(rect(&rt, "t-tab3"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.model.active_tab().map(|t| t.id.as_str()), Some("tab3"));
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab2(p3) tab3(p4)]", "a click moves nothing");
    dragged_nothing(&rt);
}

#[test]
fn a_finished_drag_leaves_a_window_that_settles_and_draws_no_more() {
    let mut rt = window("drag", WIDE);
    let to = centre(rect(&rt, "t-tab3"));
    lift(&mut rt, "t-tab1", &[(to.0 + 40.0, to.1)]);
    release(&mut rt, (to.0 + 40.0, to.1));
    // The strip and the overlays settle, and then an idle frame draws nothing.
    let mut frames = 0;
    while rt.frame(1.0 / 60.0) {
        frames += 1;
        assert!(frames < 240, "still drawing after four seconds");
    }
    assert!(!rt.frame(1.0 / 60.0), "the next frame is idle too");
}

// ---- the keyboard's equivalents are the drops ---------------------------------------------------------------------------------------

/// The layout after running `command` in a fresh world, and after `drop` in another: they are one.
fn same(drop: impl FnOnce(&mut Runtime<Rundr>), command: &str, args: serde_json::Value) {
    let mut by_hand = window("drag", WIDE);
    drop(&mut by_hand);
    let mut by_key = window("drag", WIDE);
    let answer = by_key.state.run_as(command, args, false, &mut Tx::default());
    assert!(answer.get("error").is_none(), "{command}: {answer}");
    // The carried tab is selected by a drop and the command leaves the selection as it is: what is compared is the layout.
    assert_eq!(shape(&by_key.state), shape(&by_hand.state), "{command} is the drop");
}

#[test]
fn every_drop_has_its_command_and_the_two_make_one_layout() {
    // A tab along the strip: the place is `tab.move` (and `tab.shift` for a step).
    same(
        |rt| {
            let c3 = centre(rect(rt, "t-tab3"));
            lift(rt, "t-tab1", &[(c3.0 + 40.0, c3.1)]);
            release(rt, (c3.0 + 40.0, c3.1));
        },
        "tab.move",
        json!({ "id": "tab1", "index": 3 }),
    );
    // A tab on a space's row.
    same(
        |rt| {
            let row = centre(rect(rt, "space-sp2"));
            lift(rt, "t-tab3", &[(row.0, row.1 - 40.0), row]);
            release(rt, row);
        },
        "tab.to_space",
        json!({ "id": "tab3", "space": "sp2" }),
    );
    // A tab on a pane's edge.
    same(
        |rt| {
            let at = edge_of(rt, "p1", true);
            lift(rt, "t-tab2", &[(at.0 + 80.0, at.1), at]);
            release(rt, at);
        },
        "tab.merge",
        json!({ "id": "tab2", "into": "tab1", "pane": "p1", "edge": "left" }),
    );
    // A pane on a pane's edge, and its middle.
    same(
        |rt| {
            let at = edge_of(rt, "p2", false);
            lift(rt, "header-p1", &[(at.0 - 120.0, at.1), at]);
            release(rt, at);
        },
        "pane.move",
        json!({ "pane": "p1", "target": "p2", "edge": "right" }),
    );
    same(
        |rt| {
            let mid = centre(rect(rt, "pane-p2"));
            lift(rt, "header-p1", &[(mid.0 - 120.0, mid.1), mid]);
            release(rt, mid);
        },
        "pane.move",
        json!({ "pane": "p1", "target": "p2" }),
    );
}

#[test]
fn the_keyboards_commands_make_each_move_and_refuse_what_a_drop_refuses() {
    let mut rt = window("drag", WIDE);
    let run = |rt: &mut Runtime<Rundr>, name: &str, args: serde_json::Value| rt.state.run_as(name, args, false, &mut Tx::default());
    let before = terminals(&rt.state);
    // A step along the strip, to its ends.
    assert!(run(&mut rt, "tab.shift", json!({ "to": "right", "id": "tab1" })).get("error").is_none());
    assert_eq!(shape(&rt.state)[0], "sp1[tab2(p3) tab1(p1,p2) tab3(p4)]");
    run(&mut rt, "tab.shift", json!({ "to": "last", "id": "tab1" }));
    run(&mut rt, "tab.shift", json!({ "to": "left", "id": "tab1" }));
    assert_eq!(shape(&rt.state)[0], "sp1[tab2(p3) tab1(p1,p2) tab3(p4)]");
    run(&mut rt, "tab.shift", json!({ "to": "first", "id": "tab1" }));
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab2(p3) tab3(p4)]");
    assert!(run(&mut rt, "tab.shift", json!({ "to": "sideways", "id": "tab1" })).get("error").is_some());
    // To another space: by neighbour, and refused for another machine's.
    assert!(run(&mut rt, "tab.to_space", json!({ "space": "next", "id": "tab3" })).get("error").is_none());
    assert_eq!(shape(&rt.state)[1], "sp2[tab4(p5) tab3(p4)]", "the next space of this machine, which is not the other machine's");
    assert!(run(&mut rt, "tab.to_space", json!({ "space": "vps/sp3", "id": "tab2" })).get("error").is_some());
    assert!(run(&mut rt, "tab.to_space", json!({ "space": "previous", "id": "tab3" })).get("error").is_none());
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab2(p3) tab3(p4)]", "and back, to the end of the space");
    // Into the next tab; a pane to a tab and a pane docked.
    assert!(run(&mut rt, "tab.merge", json!({ "into": "next", "id": "tab2" })).get("error").is_none());
    assert_eq!(shape(&rt.state)[0], "sp1[tab1(p1,p2) tab3(p4,p3)]");
    assert!(run(&mut rt, "pane.to_tab", json!({ "pane": "p3" })).get("error").is_none());
    assert!(shape(&rt.state)[0].contains("(p3)"), "{:?}", shape(&rt.state));
    assert!(run(&mut rt, "pane.dock", json!({ "direction": "left", "pane": "p2" })).get("error").is_none());
    assert_eq!(rt.state.model.tab("tab1").unwrap().root.panes().iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["p2", "p1"]);
    // A tab's only pane is a tab already, and a tab is not merged into itself.
    assert!(run(&mut rt, "pane.to_tab", json!({ "pane": "p5" })).get("error").is_some());
    assert!(run(&mut rt, "tab.merge", json!({ "into": "tab1", "id": "tab1" })).get("error").is_some());
    assert_eq!(terminals(&rt.state), before, "none of it ended a terminal");
}

#[test]
fn a_dragged_state_does_not_outlive_the_tab_it_was_lifted_from() {
    let mut rt = window("drag", WIDE);
    let to = centre(rect(&rt, "t-tab3"));
    lift(&mut rt, "t-tab1", &[(to.0 + 20.0, to.1)]);
    // The tab is closed by another way while it is held (a script, a core event): the release finds nothing to move.
    rt.state.run_as("tab.close", json!({ "id": "tab1", "confirmed": true }), false, &mut Tx::default());
    let terminals_after_close = terminals(&rt.state);
    release(&mut rt, (to.0 + 20.0, to.1));
    assert_eq!(terminals(&rt.state), terminals_after_close, "a drop of a tab that is gone moves and ends nothing");
    assert!(rt.state.model.tab("tab1").is_none());
}
