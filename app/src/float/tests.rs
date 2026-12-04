//! The floating pane in the window, in process over the `change-review` scene (space `sp1`, tab `tab1` with `p1`, `tab2` with `p2`): the keyboard's one owner, one attach in every tab, a card on
//! screen counting as in view, the layout keeping the pane, `ui.json`. How it looks is `scripts/look.sh shell`.

use crate::change::tests::scene;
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
