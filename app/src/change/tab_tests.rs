//! The Change view as a tab of the space's tab strip: what the strip shows while the view is open, how its tab is selected, what the
//! tab commands do with it, what the commands that need a real tab or pane do while it is in front, and that none of it is in the
//! layout the core is sent. In process, over the `change-*` scenes' state; the scripted presses, the middle press and the drags
//! are `app/tests/change.rs`.

use super::tests::{runtime, scene};
use super::{CHANGES_TAB, Place};
use crate::state::Rundr;
use rundr_core::mirror::{Document, View};
use rune::{Runtime, Tx};
use serde_json::{Value, json};

/// The tabs the strip draws, left to right, by id (`t-<id>` is each one's key).
fn strip(rt: &Runtime<Rundr>) -> Vec<String> {
    let mut tabs: Vec<_> = rt.elements().into_iter().filter(|e| e.role == "tab" && !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("t-"))).collect();
    tabs.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    tabs.iter().map(|e| e.key.as_deref().unwrap()[2..].to_owned()).collect()
}

/// The ids of the tabs the strip draws as selected.
fn selected(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| e.role == "tab" && !e.exiting && e.item_selected).filter_map(|e| e.key.map(|k| k[2..].to_owned())).collect()
}

fn settle(rt: &mut Runtime<Rundr>) {
    // The state was changed outside a handler: the next frame runs the view again.
    rt.invalidate();
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
}

fn window(s: Rundr) -> Runtime<Rundr> {
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    rt
}

/// The answer to a command run as a script runs it.
fn run(s: &mut Rundr, name: &str, args: Value) -> Value {
    s.run_as(name, args, false, &mut Tx::default())
}

fn is_ok(answer: &Value) -> bool {
    answer.get("error").is_none()
}

/// What the strip would have shown: the shown real tab, or the Changes tab when it is in front.
fn shown(s: &Rundr) -> Option<Place> {
    s.strip_selected()
}

fn tab(id: &str) -> Place {
    Place::Tab(id.to_owned())
}

#[test]
fn the_strip_has_the_changes_tab_after_the_real_tabs_only_while_the_view_is_open() {
    let mut rt = window(scene("tab-strip", "change-review"));
    assert_eq!(strip(&rt), ["tab1", "tab2", CHANGES_TAB]);
    // It is a tab like the others: the kit's own, with its close button, and it is the one the strip lets the peek land in.
    let tabs: Vec<_> = rt.elements().into_iter().filter(|e| e.role == "tab").collect();
    assert!(tabs.iter().all(|e| e.key.as_deref().is_some_and(|k| k.starts_with("t-"))));
    assert!(rt.elements().iter().any(|e| e.path.contains(&format!("t-{CHANGES_TAB}/")) && e.key.as_deref() == Some("close")), "a close button");
    rt.state.close_change(&mut Tx::default());
    settle(&mut rt);
    assert_eq!(strip(&rt), ["tab1", "tab2"], "closed: no extra tab");
    rt.state.open_change(None, &mut Tx::default()).unwrap();
    settle(&mut rt);
    assert_eq!(strip(&rt), ["tab1", "tab2", CHANGES_TAB]);
    // A space whose view is not open has none, and another space's open view is not drawn in it.
    let mut s = scene("tab-strip-other", "change-review");
    s.run_as("space.select", json!({ "id": "sp2" }), false, &mut Tx::default());
    let rt = window(s);
    assert_eq!(strip(&rt), ["tab3"]);
}

#[test]
fn the_tab_is_selected_while_the_view_is_in_front_and_then_no_real_tab_is() {
    let mut rt = window(scene("tab-selected", "change-review"));
    assert_eq!(selected(&rt), [CHANGES_TAB]);
    assert!(rt.state.change_front().is_some());
    assert_eq!(rt.state.strip_selected(), Some(Place::Changes));
    // A real tab shown: it is the selected one, the view is open behind it and its tab is still there.
    run(&mut rt.state, "tab.select", json!({ "id": "tab2" }));
    settle(&mut rt);
    assert_eq!(selected(&rt), ["tab2"]);
    assert_eq!(strip(&rt), ["tab1", "tab2", CHANGES_TAB]);
    assert!(rt.state.change_front().is_none() && rt.state.change_open());
    // And back.
    run(&mut rt.state, "tab.select", json!({ "id": CHANGES_TAB }));
    settle(&mut rt);
    assert_eq!(selected(&rt), [CHANGES_TAB]);
    assert!(rt.state.change_front().is_some());
}

#[test]
fn tab_select_counts_the_changes_tab_as_the_position_after_the_last_tab() {
    let mut s = scene("tab-select", "change-review");
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "index": 1 }))));
    assert_eq!(shown(&s), Some(tab("tab1")));
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "index": 2 }))));
    assert_eq!(shown(&s), Some(tab("tab2")));
    assert!(s.change_open() && s.change_front().is_none());
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "index": 3 }))), "two real tabs: 3 is the Changes tab");
    assert_eq!(shown(&s), Some(Place::Changes));
    assert!(!is_ok(&run(&mut s, "tab.select", json!({ "index": 4 }))), "nothing after it");
    assert!(!is_ok(&run(&mut s, "tab.select", json!({ "index": 0 }))));
    assert_eq!(shown(&s), Some(Place::Changes), "a refused select changes nothing");
    // Without the view the same position is not there.
    s.close_change(&mut Tx::default());
    assert!(!is_ok(&run(&mut s, "tab.select", json!({ "index": 3 }))));
    assert!(!is_ok(&run(&mut s, "tab.select", json!({ "id": CHANGES_TAB }))), "and no tab has that id");
    // A tab put away is not a position (the lists do not show it), so the Changes tab moves up one.
    s.open_change(None, &mut Tx::default()).unwrap();
    s.model.settle("tab2", 1);
    s.model.select_tab("tab1");
    assert!(is_ok(&run(&mut s, "tab.select", json!({ "index": 2 }))));
    assert_eq!(shown(&s), Some(Place::Changes));
}

#[test]
fn next_and_previous_walk_the_strip_in_order_and_wrap_through_the_changes_tab() {
    let mut s = scene("tab-cycle", "change-review");
    assert_eq!(shown(&s), Some(Place::Changes));
    // Forwards from the last place: the first tab, the second, the Changes tab, round again.
    for expect in [tab("tab1"), tab("tab2"), Place::Changes, tab("tab1")] {
        assert!(is_ok(&run(&mut s, "tab.next", Value::Null)));
        assert_eq!(shown(&s), Some(expect.clone()), "tab.next");
        assert_eq!(s.change_front().is_some(), expect == Place::Changes, "the view is in front exactly when its tab is shown");
    }
    // Backwards from the first tab: the Changes tab (the strip's last place), then the second tab, then the first.
    for expect in [Place::Changes, tab("tab2"), tab("tab1"), Place::Changes] {
        assert!(is_ok(&run(&mut s, "tab.prev", Value::Null)));
        assert_eq!(shown(&s), Some(expect), "tab.prev");
    }
    // The view closed: the real tabs only, as before.
    s.close_change(&mut Tx::default());
    assert_eq!(shown(&s), Some(tab("tab1")), "the tab shown before the view (the last the walk was on) is back");
    run(&mut s, "tab.next", Value::Null);
    assert_eq!(shown(&s), Some(tab("tab2")));
    run(&mut s, "tab.prev", Value::Null);
    assert_eq!(shown(&s), Some(tab("tab1")));
    // A tab put away is not in the strip, so the walk skips it.
    s.open_change(None, &mut Tx::default()).unwrap();
    s.model.settle("tab2", 1);
    s.model.select_tab("tab1");
    s.leave_change(&mut Tx::default());
    assert_eq!(s.strip_places(), [tab("tab1"), Place::Changes]);
    run(&mut s, "tab.next", Value::Null);
    assert_eq!(shown(&s), Some(Place::Changes));
    run(&mut s, "tab.next", Value::Null);
    assert_eq!(shown(&s), Some(tab("tab1")));
}

#[test]
fn closing_the_tab_closes_the_view_and_brings_back_the_tab_that_was_shown_before_it() {
    // By the command with no id, which is what the close key runs while the tab is in front.
    let mut s = scene("tab-close", "change-review");
    run(&mut s, "tab.select", json!({ "id": "tab2" }));
    run(&mut s, "tab.select", json!({ "id": CHANGES_TAB }));
    assert_eq!(shown(&s), Some(Place::Changes));
    let tabs = s.model.space("sp1").unwrap().tabs.len();
    assert!(is_ok(&run(&mut s, "tab.close", Value::Null)));
    assert!(!s.change_open(), "the view is closed");
    assert_eq!(shown(&s), Some(tab("tab2")), "the tab that was shown before it");
    assert_eq!(s.model.space("sp1").unwrap().tabs.len(), tabs, "no real tab was closed, and so no terminal ended");
    // By the tab's own close button, which gives its id; the same, with another tab behind.
    s.open_change(None, &mut Tx::default()).unwrap();
    run(&mut s, "tab.select", json!({ "id": "tab1" }));
    assert!(is_ok(&run(&mut s, "tab.close", json!({ "id": CHANGES_TAB }))));
    assert!(!s.change_open());
    assert_eq!(shown(&s), Some(tab("tab1")));
    assert_eq!(s.model.space("sp1").unwrap().tabs.len(), tabs);
    // A real tab's own close button, while the view is in front, closes that tab and leaves the view where it is.
    s.open_change(None, &mut Tx::default()).unwrap();
    assert!(is_ok(&run(&mut s, "tab.close", json!({ "id": "tab2" }))));
    assert_eq!(s.model.space("sp1").unwrap().tabs.len(), tabs - 1);
    assert!(s.change_front().is_some());
    // Closing it needs no layout document: with the core's gone, the Changes tab still closes (it is not in the layout) and a real tab does not.
    s.documents.get_mut("").unwrap().available = false;
    assert!(is_ok(&run(&mut s, "tab.close", json!({ "id": CHANGES_TAB }))));
    assert!(!s.change_open());
    assert!(!is_ok(&run(&mut s, "tab.close", json!({ "id": "tab1" }))), "a real tab needs the layout");
}

#[test]
fn a_space_with_no_real_tab_but_an_open_view_has_a_strip_with_the_changes_tab_alone() {
    let mut s = scene("tab-alone", "change-review");
    s.model.space_mut("sp1").unwrap().tabs.clear();
    let mut rt = window(s);
    assert_eq!(strip(&rt), [CHANGES_TAB]);
    assert_eq!(selected(&rt), [CHANGES_TAB]);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("change")), "the view is drawn");
    // Next and previous have nowhere else to go; select by position 1 is the Changes tab.
    assert!(is_ok(&run(&mut rt.state, "tab.next", Value::Null)));
    assert!(is_ok(&run(&mut rt.state, "tab.prev", Value::Null)));
    assert_eq!(shown(&rt.state), Some(Place::Changes));
    assert!(is_ok(&run(&mut rt.state, "tab.select", json!({ "index": 1 }))));
    // The button leaves it: the tab is there, not selected, and nothing is shown behind it.
    rt.state.leave_change(&mut Tx::default());
    settle(&mut rt);
    assert_eq!(strip(&rt), [CHANGES_TAB]);
    assert!(selected(&rt).is_empty());
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("empty")), "the empty state is what the pane area shows");
    // Closing it leaves the empty strip and the same empty state.
    run(&mut rt.state, "tab.select", json!({ "id": CHANGES_TAB }));
    assert!(is_ok(&run(&mut rt.state, "tab.close", Value::Null)));
    settle(&mut rt);
    assert!(strip(&rt).is_empty());
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("empty")));
}

/// A restart reads ui.json and the core sends the layout: the tab is there, in front if it was.
#[test]
fn a_restart_brings_the_tab_back_in_front_or_behind_as_it_was_left() {
    for (front, name) in [(true, "tab-restart-front"), (false, "tab-restart-behind")] {
        let mut s = scene(name, "change-review");
        if !front {
            s.leave_change(&mut Tx::default());
        }
        s.save_ui();
        let mut again = super::tests::restart(name);
        let saved = again.ui.change.clone();
        // The layout comes from the core on a start: the scene's model stands in for it, and the view state is what ui.json said.
        let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "change-review").unwrap();
        build(&mut again);
        again.ui.change = saved;
        let rt = window(again);
        assert_eq!(strip(&rt), ["tab1", "tab2", CHANGES_TAB], "front: {front}");
        assert_eq!(selected(&rt), if front { vec![CHANGES_TAB.to_owned()] } else { vec!["tab1".to_owned()] });
        assert_eq!(rt.state.change_front().is_some(), front);
    }
}

/// What a core is sent for the layout (`doc.set`'s `value`) and what is kept for this screen (`view.json`): serialised.
fn written(s: &Rundr) -> (String, String) {
    let doc = json!({ "name": "herdr-app", "on": null, "version": 7, "value": Document::capture(&s.model, None) });
    (serde_json::to_string(&doc).unwrap(), serde_json::to_string(&View::capture(&s.model)).unwrap())
}

#[test]
fn the_layout_sent_to_the_core_is_byte_for_byte_the_same_with_and_without_the_changes_tab() {
    let mut s = scene("tab-doc", "change-review");
    let mut tx = Tx::default();
    // The same layout with the view open in front, behind a tab, and closed.
    s.run_as("tab.select", json!({ "id": "tab1" }), false, &mut tx);
    s.close_change(&mut tx);
    let closed = written(&s);
    let sensitive = {
        // The check can tell a layout change: moving a tab is one.
        let mut other = scene("tab-doc-control", "change-review");
        other.run_as("tab.move", json!({ "id": "tab1", "index": 2 }), false, &mut Tx::default());
        written(&other)
    };
    assert_ne!(closed.0, sensitive.0, "a moved tab is a different layout");
    s.open_change(None, &mut tx).unwrap();
    assert_eq!(written(&s), closed, "open, in front");
    assert!(!closed.0.contains("rundr:changes") && !closed.0.to_lowercase().contains("change"));
    for (what, name, args) in [
        ("a real tab selected, the view behind", "tab.select", json!({ "id": "tab1" })),
        ("the Changes tab selected again", "tab.select", json!({ "id": CHANGES_TAB })),
        ("walked to the next tab", "tab.next", Value::Null),
        ("walked to the next tab again", "tab.next", Value::Null),
        ("walked on to the Changes tab", "tab.next", Value::Null),
    ] {
        assert!(is_ok(&s.run_as(name, args, false, &mut tx)), "{what}");
        let now = written(&s);
        // `tab.select` and `tab.next` change which real tab is shown, and that is the view's (the per-screen choice), not the layout's.
        assert_eq!(now.0, closed.0, "{what}: the layout document");
    }
    s.close_change(&mut tx);
    assert_eq!(written(&s).0, closed.0, "closed again");
    // The same layout whatever the view's state, so what a second screen reads from the core never shows the tab.
    let fresh = scene("tab-doc-fresh", "change-review");
    assert_eq!(written(&fresh).0, closed.0, "a state that never had the tab open (its ui.json empty) writes the same");
}

#[test]
fn commands_that_need_a_real_tab_or_pane_refuse_while_the_changes_tab_is_in_front_and_none_reaches_a_hidden_terminal() {
    let mut s = scene("tab-refuse", "change-review");
    let before = written(&s);
    let focus = s.model.focused_pane();
    // The ones that would act on "the shown tab" or "the focused pane": refused, nothing changes, nothing is asked.
    for (name, args) in [
        ("tab.rename", json!({})),
        ("tab.settle", json!({})),
        ("tab.unsettle", json!({})),
        ("pane.split", json!({ "direction": "right" })),
        ("pane.close", json!({})),
        ("pane.zoom", json!({})),
        ("pane.go", json!({ "direction": "right" })),
        ("pane.swap", json!({ "direction": "left" })),
        ("terminal.show", json!({})),
        ("terminal.right_click", json!({ "to": "program" })),
        ("terminal.open", json!({ "place": "right" })),
        ("terminal.open", json!({ "place": "down" })),
        ("terminal.keep", json!({ "terminal": "t9", "place": "right" })),
    ] {
        let answer = s.run_as(name, args.clone(), true, &mut Tx::default());
        let error = answer["error"].as_str().unwrap_or_else(|| panic!("{name} {args}: {answer}"));
        assert!(error.contains("the Changes tab is shown"), "{name}: {error}");
        assert!(s.overlays.is_empty(), "{name}: no prompt was opened for a tab that is not shown");
        assert_eq!(written(&s), before, "{name}: the layout is as it was");
        assert_eq!(s.model.focused_pane(), focus, "{name}: the focus is where it was");
    }
    assert!(s.change_front().is_some(), "and the view is still in front");
    // The Changes tab is not a tab of the layout.
    for (name, args) in [("tab.rename", json!({ "name": "x" })), ("tab.move", json!({ "index": 1 })), ("tab.settle", json!({})), ("tab.unsettle", json!({}))] {
        let mut args = args;
        args["id"] = json!(CHANGES_TAB);
        let answer = s.run_as(name, args, true, &mut Tx::default());
        assert!(answer["error"].as_str().is_some_and(|e| e.contains("not a tab of the layout")), "{name}: {answer}");
        assert!(s.overlays.is_empty());
    }
    // Copy and paste have no terminal to reach: no terminal has the keyboard while the view is in front.
    assert!(s.keyboard_key().is_none());
    for name in ["terminal.copy", "terminal.paste", "terminal.paste_image"] {
        assert!(is_ok(&s.run_as(name, Value::Null, false, &mut Tx::default())), "{name} does nothing and does not fail");
    }
    assert_eq!(written(&s), before);
}

#[test]
fn a_command_that_names_its_target_acts_on_it_as_it_always_did() {
    let mut s = scene("tab-named", "change-review");
    let mut tx = Tx::default();
    assert!(is_ok(&s.run_as("tab.rename", json!({ "id": "tab2", "name": "other" }), false, &mut tx)));
    assert_eq!(s.model.tab("tab2").unwrap().name, "other");
    assert!(is_ok(&s.run_as("tab.move", json!({ "id": "tab2", "index": 1 }), false, &mut tx)));
    assert_eq!(s.model.space("sp1").unwrap().tabs[0].id, "tab2");
    assert!(is_ok(&s.run_as("tab.settle", json!({ "id": "tab2" }), false, &mut tx)));
    assert!(s.model.tab("tab2").unwrap().settled.is_some());
    // The view stays in front through all of it: none of these shows a tab.
    assert!(s.change_front().is_some());
    // While a real tab is shown the commands are the old ones.
    s.leave_change(&mut tx);
    assert!(is_ok(&s.run_as("tab.rename", json!({ "name": "again" }), false, &mut tx)));
    assert_eq!(s.model.tab("tab1").unwrap().name, "again");
    assert!(is_ok(&s.run_as("pane.zoom", json!({}), false, &mut tx)));
}
