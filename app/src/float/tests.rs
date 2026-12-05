//! The floating pane in the window, in process over the `change-review` scene (space `sp1`, tab `tab1` with `p1`, `tab2` with `p2`): the keyboard's one owner, one attach in every tab, a card on
//! screen counting as in view, the layout keeping the pane, `ui.json`. How it looks is `scripts/look.sh shell`.

use crate::change::tests::scene;
use crate::drag::pointer_tests::{has, settle, window};
use crate::state::{Rundr, Ui};
use rundr_core::layout::Axis;
use rundr_feature_float::{Event, Keys, State};
use rundr_feature_side::{By, Focus, State as Side, Tabs};
use rundr_ui::window::Panel::Changes;
use rune::Tx;
use serde_json::{Value, json};

fn run(s: &mut Rundr, name: &str, args: Value) {
    s.run_as(name, args, false, &mut Tx::default());
}

/// `tab1` split into `p1` and `p9` (focused), shown; `tab2` has `p2`.
fn two_tabs(name: &str) -> Rundr {
    let mut s = scene(name, "change-review");
    s.side_put("sp1", Side::Closed);
    s.model.split("p1", Axis::Row, "p9", "t9");
    s.model.select_tab("tab1");
    s
}

#[test]
fn the_keyboard_has_one_owner_with_a_floating_pane() {
    let mut s = two_tabs("float-owner");
    s.ui.float.step("sp1", Event::Float { pane: "p1".into(), area: [1000.0, 700.0] });
    // The card has it: its terminal takes the keys and no panel does, however the region stands.
    let open = |focus| Side::Open { tabs: Tabs::one(Changes), focus };
    for side in [Side::Closed, open(Focus::Panel), open(Focus::Terminal), Side::Maximised { tabs: Tabs::one(Changes), by: By::Person }] {
        s.side_put("sp1", side);
        assert_eq!(s.keyboard_key().as_deref(), Some("p1"), "{side:?}");
        assert!(!s.side_keys() && !s.change_has_keys(), "{side:?}");
    }
    // Away from it, the pane that is not drawn never has the keyboard: its tab's focus moved to one that is.
    s.ui.float.step("sp1", Event::Yield);
    s.side_put("sp1", Side::Closed);
    assert_ne!(s.keyboard_key().as_deref(), Some("p1"));
    assert_eq!(s.model.focused_pane().as_deref(), Some("p9"));
}

#[test]
fn floating_keeps_the_terminal_attached_in_every_tab_and_the_pane_in_the_layout() {
    let mut s = two_tabs("float-attached");
    run(&mut s, "pane.float", json!({ "pane": "p1" }));
    run(&mut s, "tab.select", json!({ "id": "tab2" }));
    let wanted = s.wanted_terms();
    assert_eq!(wanted.iter().filter(|(k, _)| k == "p1").count(), 1, "attached once, though its tab is not the shown one: {wanted:?}");
    assert!(s.model.tab("tab1").is_some_and(|t| t.root.find("p1").is_some()), "the shared layout still has it where it was docked");
    run(&mut s, "float.dock", Value::Null);
    run(&mut s, "tab.select", json!({ "id": "tab1" }));
    assert!(s.float_pane().is_none() && s.wanted_terms().iter().any(|(k, _)| k == "p1"));
}

#[test]
fn a_card_on_screen_is_in_view_in_any_tab_a_capsule_is_not() {
    let mut s = two_tabs("float-in-view");
    run(&mut s, "pane.float", json!({ "pane": "p1" }));
    run(&mut s, "tab.select", json!({ "id": "tab2" }));
    assert!(s.visible_addresses().contains(&"t1".to_owned()) && s.terminal_in_view("t1"), "no 'Sent to … in another tab' for a card that is on screen");
    run(&mut s, "float.minimise", Value::Null);
    assert!(!s.visible_addresses().contains(&"t1".to_owned()) && !s.terminal_in_view("t1"));
    run(&mut s, "tab.select", json!({ "id": "tab1" }));
    assert!(!s.visible_addresses().contains(&"t1".to_owned()), "minimised, it is drawn nowhere");
    assert!(!s.terminal_in_view("t1"), "a capsule in its own selected tab is not in view either: the sent-elsewhere toast is told");
}

#[test]
fn floating_another_pane_docks_the_first_and_a_closed_pane_stops_floating() {
    let mut s = two_tabs("float-one");
    run(&mut s, "pane.float", json!({ "pane": "p1" }));
    run(&mut s, "pane.float", json!({ "pane": "p9" }));
    assert!(s.float_pane() == Some("p9") && s.model.tab_of("p1").is_some());
    s.model.remove_pane("p9");
    assert!(s.poll_float() && s.float_pane().is_none());
}

#[test]
fn what_ui_json_keeps_and_what_an_older_one_lacks() {
    let older: Ui = serde_json::from_str(r#"{ "sidebar_width": 260.0 }"#).unwrap();
    assert_eq!(*older.float.of("sp1"), State::default());
    let mut ui = Ui::default();
    ui.float.step("sp1", Event::Float { pane: "p1".into(), area: [1000.0, 700.0] });
    let kept: Ui = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
    assert!(matches!(kept.float.restored().of("sp1"), State::Floating { keys: Keys::Away, .. }), "back where it was, the keyboard with the terminals");
    assert!(!serde_json::to_string(&Ui::default()).unwrap().contains("spaces"), "a space that floats nothing writes nothing");
}

/// How many elements draw a terminal's slot: each terminal element has its own key, so a slot drawn twice (the tree and the card) is two elements of one key.
fn drawn_twice(rt: &rune::Runtime<Rundr>) -> Vec<String> {
    let elements = rt.elements();
    let mut keys: Vec<&str> = elements.iter().filter(|e| !e.exiting).filter_map(|e| e.key.as_deref()).filter(|k| k.starts_with("rundr-term-")).collect();
    keys.sort_unstable();
    keys.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0].to_owned()).collect()
}

#[test]
fn the_floating_pane_is_drawn_once_in_every_scene_that_has_one() {
    for scene in ["float-terminals", "float-over-changes", "float-capsule", "float-dragging", "float-only-pane"] {
        let rt = window(scene, (1280.0, 800.0));
        assert_eq!(drawn_twice(&rt), Vec::<String>::new(), "{scene}: a terminal slot is drawn by the tree and by the card");
        assert!(has(&rt, "float-card") || has(&rt, "float-capsule"), "{scene}");
    }
    // A tab with nothing else to draw says where its pane is, with the way back.
    assert!(has(&window("float-only-pane", (1280.0, 800.0)), "float-empty-dock"));
}

/// The window drawn again after the test changed its state (a resize is what draws a frame without an input).
fn redraw(rt: &mut rune::Runtime<Rundr>, size: (f32, f32)) {
    rt.set_viewport(size, 1.0);
    settle(rt);
}

#[test]
fn zoom_never_lands_on_the_floating_pane_and_a_zoom_that_did_is_not_drawn() {
    let mut rt = window("float-terminals", (1280.0, 800.0));
    rt.state.run_as("pane.zoom", json!({ "pane": "p9" }), false, &mut Tx::default());
    assert!(rt.state.model.tab("tab1").unwrap().zoomed.is_none(), "refused: the card draws it");
    // A layout that comes back zoomed on it (restored, or set by another client): the tree draws the others and the card draws it.
    rt.state.model.tab_mut("tab1").unwrap().zoomed = Some("p9".into());
    redraw(&mut rt, (1281.0, 800.0));
    assert_eq!(drawn_twice(&rt), Vec::<String>::new());
    assert!(has(&rt, "pane-p1") && has(&rt, "float-card"));
}

#[test]
fn a_narrow_window_never_shows_the_floating_pane_alone_in_the_tree() {
    let mut rt = window("split-three", (700.0, 800.0));
    let space = rt.state.model.active.clone().unwrap();
    rt.state.ui.float.step(&space, Event::Float { pane: "p2".into(), area: [600.0, 700.0] });
    // p2 has the tab's focus, as a restored layout can leave it.
    rt.state.model.tab_mut("tab1").unwrap().focused = Some("p2".into());
    redraw(&mut rt, (701.0, 800.0));
    assert_eq!(drawn_twice(&rt), Vec::<String>::new());
    assert!(has(&rt, "pane-switcher") && has(&rt, "pane-p1") && !has(&rt, "pane-p3"), "the first pane the tree draws is shown alone");
    assert!(!has(&rt, "pane-chip-p2"), "the switcher lists the panes of the tree");
}
