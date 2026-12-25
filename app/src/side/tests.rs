//! The side region in the window: who has the keyboard, what the commands that move it do, what the region keeps out of the layout the core is sent, what a command that acts on a pane may do
//! while the terminals are hidden, and what a restart restores. In process, over the `change-*` scenes' state (the region is maximised there, as the tab was). How it looks is `scripts/look.sh shell changes files`.

use crate::change::tests::{reading, restart, scene, seen};
use crate::state::Rundr;
use rundr_core::mirror::{Document, View};
use rundr_feature_side::{By, Focus, State, Tabs};
use rundr_ui::window::Panel::{Changes, Files};
use rune::Tx;
use serde_json::{Value, json};

fn run(s: &mut Rundr, name: &str, args: Value) -> Value {
    s.run_as(name, args, false, &mut Tx::default())
}

fn is_ok(answer: &Value) -> bool {
    answer.get("error").is_none()
}

fn beside(focus: Focus) -> State {
    State::Open { tabs: Tabs::one(Changes), focus }
}

#[test]
fn the_keyboard_has_one_owner_and_a_key_typed_for_one_never_reaches_the_other() {
    let mut s = scene("side-owner", "change-review");
    // Beside the terminals with the keyboard in the terminal: a terminal takes the keys, the panel none (a typed `a` or `c` must not ask the agent or open a note).
    s.side_put("sp1", beside(Focus::Terminal));
    assert!(s.keyboard_key().is_some(), "the focused pane has the keyboard");
    assert!(!s.change_has_keys() && !s.side_keys());
    // With the keyboard in the panel (or maximised, where there is no terminal to give it to) no terminal takes a key.
    for state in [beside(Focus::Panel), State::Maximised { tabs: Tabs::one(Changes), by: By::Person }, State::Maximised { tabs: Tabs::one(Changes), by: By::Narrow }] {
        s.side_put("sp1", state);
        assert!(s.keyboard_key().is_none(), "{state:?}: no terminal has the keyboard");
        assert!(s.change_has_keys() && s.side_keys(), "{state:?}: the panel has it");
    }
    // A region that is closed has none, and the view is not in front.
    s.side_put("sp1", State::Closed);
    assert!(s.keyboard_key().is_some() && !s.side_keys() && s.change_front().is_none());
}

#[test]
fn a_terminal_chosen_gets_the_keyboard_and_a_maximised_panel_gives_the_room_back_and_the_panel_stays() {
    let mut s = scene("side-reveal", "change-review");
    assert!(s.side_state().is_maximised());
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "id": "tab2" }))));
    assert_eq!(s.side_state(), beside(Focus::Terminal), "the terminals are beside the panel again, with the keyboard");
    assert_eq!(s.model.active_tab().map(|t| t.id.as_str()), Some("tab2"));
    // The keyboard goes to the panel and a terminal is chosen again: back to the terminal, the panel stays.
    assert!(is_ok(&run(&mut s, "side.focus", Value::Null)));
    assert_eq!(s.side_state(), beside(Focus::Panel));
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "id": "tab1" }))));
    assert_eq!(s.side_state(), beside(Focus::Terminal));
    assert!(s.change_front().is_some(), "the panel stays open beside the terminal");
    // A closed region has nothing to focus.
    s.side_put("sp1", State::Closed);
    assert!(!is_ok(&run(&mut s, "side.focus", Value::Null)));
}

#[test]
fn escape_with_nothing_to_peel_gives_the_keyboard_back_and_q_closes_the_panel() {
    let mut s = scene("side-escape", "change-review");
    s.side_put("sp1", beside(Focus::Panel));
    assert!(is_ok(&run(&mut s, "change.peel", Value::Null)));
    assert_eq!(s.side_state(), beside(Focus::Terminal), "the panel stays, the keyboard is the terminal's");
    s.side_put("sp1", beside(Focus::Panel));
    assert!(is_ok(&run(&mut s, "change.back", Value::Null)));
    assert_eq!(s.side_state(), State::Closed);
}

#[test]
fn closing_the_panel_ends_no_terminal_and_needs_no_layout_while_a_real_tab_does() {
    let mut s = scene("side-close", "change-review");
    let tabs = s.model.space("sp1").unwrap().tabs.len();
    assert!(is_ok(&run(&mut s, "change.close", Value::Null)));
    assert_eq!(s.side_state(), State::Closed);
    assert_eq!(s.model.space("sp1").unwrap().tabs.len(), tabs, "no real tab was closed, and so no terminal ended");
    // A real tab's close, with the panel open beside the terminals: closes that tab, and the panel stays.
    s.open_change(None, &mut Tx::default()).unwrap();
    assert!(s.change_front().is_some());
    assert!(is_ok(&run(&mut s, "tab.close", json!({ "id": "tab2" }))));
    assert_eq!(s.model.space("sp1").unwrap().tabs.len(), tabs - 1);
    assert!(s.change_front().is_some());
    // With the core's layout gone the panel still closes (it is not in the layout); a real tab does not.
    s.link.documents.get_mut("").unwrap().available = false;
    assert!(is_ok(&run(&mut s, "side.close", Value::Null)));
    assert_eq!(s.side_state(), State::Closed);
    assert!(!is_ok(&run(&mut s, "tab.close", json!({ "id": "tab1" }))), "a real tab needs the layout");
}

/// What a core is sent for the layout (`doc.set`'s `value`) and what is kept for this screen (`view.json`): serialised.
fn written(s: &Rundr) -> (String, String) {
    let doc = json!({ "name": "herdr-app", "on": null, "version": 7, "value": Document::capture(&s.model, None) });
    (serde_json::to_string(&doc).unwrap(), serde_json::to_string(&View::capture(&s.model)).unwrap())
}

#[test]
fn the_layout_sent_to_the_core_is_byte_for_byte_the_same_whatever_the_state_of_the_region() {
    let mut s = scene("side-doc", "change-review");
    let mut tx = Tx::default();
    s.run_as("change.close", Value::Null, false, &mut tx);
    let closed = written(&s);
    let sensitive = {
        // The check can tell a layout change: moving a tab is one.
        let mut other = scene("side-doc-control", "change-review");
        other.run_as("tab.move", json!({ "id": "tab1", "index": 2 }), false, &mut Tx::default());
        written(&other)
    };
    assert_ne!(closed.0, sensitive.0, "a moved tab is a different layout");
    for (what, name, args) in [
        ("opened beside the terminals", "change.open", Value::Null),
        ("a terminal chosen", "tab.select", json!({ "id": "tab1" })),
        ("the panel focused", "side.focus", Value::Null),
        ("maximised", "side.maximize", Value::Null),
        ("walked to the next tab", "tab.next", Value::Null),
        ("restored", "side.maximize", Value::Null),
        ("closed", "side.close", Value::Null),
    ] {
        assert!(is_ok(&s.run_as(name, args, false, &mut tx)), "{what}");
        assert_eq!(written(&s).0, closed.0, "{what}: the layout document");
    }
    let fresh = scene("side-doc-fresh", "change-review");
    assert_eq!(written(&fresh).0, closed.0, "a state that never had the panel open (its ui.json empty) writes the same");
}

#[test]
fn commands_that_need_a_pane_refuse_while_the_panel_is_maximised_over_them_and_act_beside_them() {
    let mut s = scene("side-refuse", "change-review");
    let before = written(&s);
    let focus = s.model.focused_pane();
    let refused = [
        ("tab.rename", json!({})),
        ("tab.settle", json!({})),
        ("pane.split", json!({ "direction": "right" })),
        ("pane.close", json!({})),
        ("pane.zoom", json!({})),
        ("terminal.show", json!({})),
        ("terminal.open", json!({ "place": "right" })),
        ("terminal.keep", json!({ "terminal": "t9", "place": "down" })),
    ];
    for (name, args) in refused.clone() {
        let answer = s.run_as(name, args.clone(), true, &mut Tx::default());
        let error = answer["error"].as_str().unwrap_or_else(|| panic!("{name} {args}: {answer}"));
        assert!(error.contains("the side panel is maximised"), "{name}: {error}");
        assert!(s.over.overlays.is_empty(), "{name}: no prompt was opened for a pane that is not shown");
        assert_eq!(written(&s), before, "{name}: the layout is as it was");
        assert_eq!(s.model.focused_pane(), focus, "{name}: the focus is where it was");
    }
    assert!(s.change_front().is_some() && s.side_state().is_maximised());
    // Copy and paste have no terminal to reach: no terminal has the keyboard while the panel does.
    assert!(s.keyboard_key().is_none());
    for name in ["terminal.copy", "terminal.paste", "terminal.paste_image"] {
        assert!(is_ok(&s.run_as(name, Value::Null, false, &mut Tx::default())), "{name} does nothing and does not fail");
    }
    // Beside the terminals the focused pane is in view, and none of them is refused for that reason.
    s.side_put("sp1", beside(Focus::Terminal));
    for (name, args) in refused {
        let answer = s.run_as(name, args, false, &mut Tx::default());
        assert!(answer["error"].as_str().is_none_or(|e| !e.contains("maximised")), "{name}: {answer}");
    }
}

#[test]
fn what_is_read_is_what_is_visible_a_terminal_with_the_keyboard_beside_the_panel_reads_on_and_a_closed_or_covered_panel_reads_nothing() {
    let dwell = crate::change::seams::line_secs();
    let mut tx = Tx::default();
    // Beside the terminals with the keyboard in the terminal: the lines in sight were moved to and are still in sight, and are read.
    let mut s = reading("side-reads");
    assert!(crate::change::tests::press(&mut s, "j", &mut tx));
    s.poll_change_at(10.0, &mut tx);
    s.side_put("sp1", beside(Focus::Terminal));
    s.poll_change_at(10.0 + dwell + 0.5, &mut tx);
    assert!(seen(&s) > 0, "visible beside the terminal: read");
    // Closed, or covered by the Files panel in front of it, or by the Settings page: nothing is.
    for (what, state, page) in [
        ("the region is closed", State::Closed, false),
        ("the Files panel is in front of it", State::Open { tabs: Tabs { front: Files, behind: Some(Changes), last: None }, focus: Focus::Panel }, false),
        ("the Settings page covers it", beside(Focus::Panel), true),
    ] {
        let mut s = reading("side-hidden");
        assert!(crate::change::tests::press(&mut s, "j", &mut tx));
        s.poll_change_at(10.0, &mut tx);
        s.side_put("sp1", state);
        s.page.open = page;
        s.poll_change_at(10.0 + dwell / 2.0, &mut tx);
        s.poll_change_at(10.0 + dwell + 5.0, &mut tx);
        assert_eq!(seen(&s), 0, "{what}: nothing is read");
    }
}

#[test]
fn a_restart_restores_the_region_with_the_keyboard_in_the_terminals_and_remembers_the_terminals_width() {
    let mut s = scene("side-restart", "change-review");
    s.side_put("sp1", State::Open { tabs: Tabs { front: Files, behind: Some(Changes), last: None }, focus: Focus::Panel });
    s.ui.side.get_mut("sp1").unwrap().terminal_width = Some(777.0);
    s.save_ui();
    let again = restart("side-restart");
    assert_eq!(again.ui.side["sp1"].state, State::Open { tabs: Tabs { front: Files, behind: Some(Changes), last: None }, focus: Focus::Terminal });
    assert_eq!(again.ui.side["sp1"].terminal_width, Some(777.0));
}
