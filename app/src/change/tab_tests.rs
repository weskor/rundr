//! The Change view as a tab of the space's tab strip: what the strip shows while the view is open, how its tab is selected, what the
//! tab commands do with it, what the commands that need a real tab or pane do while it is in front, and that none of it is in the
//! layout the core is sent. In process, over the `change-*` scenes' state; the scripted presses, the middle press and the drags
//! are `app/tests/change.rs`.

use super::tests::scene;
use super::{CHANGES_TAB, Place};
use crate::state::Rundr;
use rundr_core::mirror::{Document, View};
use rune::Tx;
use serde_json::{Value, json};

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

