//! A pointer press on a control of the window's chrome leaves the keyboard where it was (design system, "Keyboard: regions, Tab and roving groups"): what is typed after the press reaches the
//! terminal (or the field) it was meant for, never a button that has no ring to show it. One control of each shared builder: the kit's icon button (a pane header's action, a menu's trigger, the sidebar's),
//! a sidebar row, a strip's action, a toast's buttons, a switch. Where the press opens a dialog or a menu, Escape closes it and the keyboard is read after that.

use crate::common;
use serde_json::Value;

/// (scene, the element the keyboard is put on first by a press (a terminal; on a page, a row of its list), the control pressed, the element the pointer goes to before: a pane header's actions fade in under it and
/// a toast stack spreads, each moving what is under the pointer).
const CASES: &[(&str, &str, &str, &str)] = &[
    ("split", "rundr-term-1", "zoom-p1", "header-p1"),
    ("split", "rundr-term-1", "menu-p1", "header-p1"),
    ("automations-mark", "rundr-term-2", "sidebar-toggle", "sidebar-toggle"),
    ("automations-mark", "rundr-term-2", "footer-add-machine", "footer-add-machine"),
    ("automations-mark", "rundr-term-2", "held-send-p2", "held-send-p2"),
    ("automations-mark", "rundr-term-2", "held-edit-p2", "held-edit-p2"),
    ("automations-mark", "rundr-term-2", "held-discard-p2", "held-discard-p2"),
    ("toasts", "rundr-term-1", "toast-copy-details", "toast-copy-details"),
    ("toasts", "rundr-term-1", "toast-dismiss", "toast-dismiss"),
    ("settings-notifications", "settings-nav-notifications", "alert-finished-notify", "alert-finished-notify"),
];

/// The controls whose press opens a menu or a dialog: Escape closes it, and the keyboard is read after that.
const OPENS: &[&str] = &["menu-p1", "footer-add-machine", "held-edit-p2", "held-discard-p2"];

/// The key of the element that has the keyboard at `at` seconds of `scene` under `events`.
fn focused(name: &str, scene: &str, events: &str, at: f64) -> Option<String> {
    fn walk(n: &Value) -> Option<String> {
        if n["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "focused")) {
            return n["key"].as_str().map(str::to_owned);
        }
        n["children"].as_array()?.iter().find_map(walk)
    }
    let dir = common::tmp::Tmp::new(&format!("press-keeps-{name}"));
    let (events_file, tree) = (dir.join("events.json"), dir.join("tree.json"));
    std::fs::write(&events_file, events).unwrap();
    let at = at.to_string();
    common::run(scene, "dark", &[&"--size", &"1280x800", &"--script", &events_file, &"--at", &at, &"--tree", &tree]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    walk(&tree["accessibility"])
}

/// (scene, the element a press puts the keyboard on first (a row of the sidebar sends it on to a terminal), the trigger pressed, the element the pointer goes to before (a pane header's ⋯ fades in under it) (a right-click when `right`), a row that is harmless to pick: none where every row moves the keyboard or the window by design).
type Menu = (&'static str, &'static str, &'static str, &'static str, bool, Option<&'static str>);
const MENUS: &[Menu] = &[
    ("split", "rundr-term-1", "menu-p1", "header-p1", false, None),
    ("split", "rundr-term-1", "space-sp1", "space-sp1", true, None),
    ("agents-open", "rundr-term-1", "ag-t1", "ag-t1", true, None),
    ("tabs-many", "space-sp1", "tabs-all", "tabs-all", false, None),
    ("files-tabs", "space-sp1", "files-more", "files-more", false, Some("popup-item-wrap")),
    // Beside the terminals: the bar has no room for "Expand all" there, so the menu has it.
    ("change-side", "space-sp1", "change-menu", "change-menu", false, Some("popup-item-expand")),
    ("change-review", "space-sp1", "change-tree-funnel", "change-tree-funnel", false, Some("popup-item-kind-source")),
    ("settings-terminal", "settings-nav-terminal", "colours-menu", "colours-menu", false, None),
];

/// A menu opened by a press on its trigger and closed by Escape, by a row picked with the pointer or by a press outside it: the keyboard is where it was before the press.
#[test]
fn a_menu_opened_by_a_press_gives_the_keyboard_back_to_where_it_was_however_it_closes() {
    let mut wrong = Vec::new();
    for (n, &(scene, start, trigger, near, right, row)) in MENUS.iter().enumerate() {
        let put = format!(r#"{{"t": 0.2, "type": "tap", "key": "{start}"}},"#);
        let before = focused(&format!("m{n}-before"), scene, &format!("[{}]", put.trim_end_matches(',')), 1.0);
        assert!(before.is_some(), "{scene}: the keyboard is somewhere after a press on {start:?}");
        let press = if right { format!(r#"{{"t": 1.2, "type": "secondary-click", "key": "{trigger}"}}"#) } else { format!(r#"{{"t": 1.2, "type": "tap", "key": "{trigger}"}}"#) };
        let mut closings = vec![
            ("Escape", r#"{"t": 1.9, "type": "key", "name": "Escape"}"#.to_owned()),
            ("a press outside", r#"{"t": 1.9, "type": "down", "x": 1100.0, "y": 700.0}, {"t": 2.0, "type": "up", "x": 1100.0, "y": 700.0}"#.to_owned()),
        ];
        if let Some(row) = row {
            closings.push(("a row", format!(r#"{{"t": 1.8, "type": "move", "key": "{row}"}}, {{"t": 1.9, "type": "tap", "key": "{row}"}}"#)));
        }
        for (how, close) in closings {
            let events = format!(r#"[{put} {{"t": 0.4, "type": "move", "key": "{near}"}}, {press}, {close}]"#);
            let after = focused(&format!("m{n}-{how}"), scene, &events, 3.0);
            if after != before {
                wrong.push(format!("{scene}: the menu of {trigger} closed by {how}: the keyboard is on {after:?}, not on {before:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A held message's Discard asked with a key (the region key to the pane's header, the arrows to the button, Enter) and confirmed with a press: the message goes and the keyboard is in the terminal.
#[test]
fn a_discard_asked_by_a_key_and_confirmed_by_a_press_gives_the_keyboard_to_the_terminal() {
    let f6 = |t: f64| format!(r#"{{"t": {t}, "type": "key", "name": "F6", "ctrl": true}}"#);
    let right = |t: f64| format!(r#"{{"t": {t}, "type": "key", "name": "Right"}}"#);
    let events = format!(
        r#"[{{"t": 0.5, "type": "tap", "key": "rundr-term-2"}}, {}, {}, {}, {}, {}, {}, {}, {}, {{"t": 3.9, "type": "key", "name": "Enter"}}, {{"t": 4.4, "type": "move", "key": "confirm-ok"}}, {{"t": 4.8, "type": "tap", "key": "confirm-ok"}}]"#,
        f6(2.5), f6(2.7), f6(2.9), right(3.2), right(3.3), right(3.4), right(3.5), right(3.6)
    );
    assert_eq!(focused("discard", "automations-mark", &events, 5.6).as_deref(), Some("rundr-term-2"));
}

/// The keyboard on a held message's Send (the region key and the arrows reached it) and Send pressed with the pointer: the strip's buttons go, and the keyboard is in the terminal, not on the neighbour (Close pane).
#[test]
fn a_press_on_send_with_the_keyboard_on_the_strip_gives_the_keyboard_to_the_terminal() {
    let f6 = |t: f64| format!(r#"{{"t": {t}, "type": "key", "name": "F6", "ctrl": true}}"#);
    let right = |t: f64| format!(r#"{{"t": {t}, "type": "key", "name": "Right"}}"#);
    let walk = format!(r#"{{"t": 0.5, "type": "tap", "key": "rundr-term-2"}}, {}, {}, {}, {}, {}, {}"#, f6(2.5), f6(2.7), f6(2.9), right(3.2), right(3.3), right(3.4));
    let on = focused("send-on", "automations-mark", &format!("[{walk}]"), 3.8).expect("the keyboard is on the strip");
    assert!(on.starts_with("held-send-"), "the keys reach Send: {on}");
    let events = format!(r#"[{walk}, {{"t": 4.0, "type": "move", "key": "{on}"}}, {{"t": 4.4, "type": "tap", "key": "{on}"}}]"#);
    assert_eq!(focused("send-press", "automations-mark", &events, 5.2).as_deref(), Some("rundr-term-2"));
}

#[test]
fn a_pointer_press_on_a_chrome_control_leaves_the_keyboard_where_it_was() {
    let mut wrong = Vec::new();
    for (n, &(scene, start, control, near)) in CASES.iter().enumerate() {
        let put = format!(r#"{{"t": 0.2, "type": "tap", "key": "{start}"}}"#);
        let before = focused(&format!("{n}-before"), scene, &format!("[{put}]"), 1.0);
        assert_eq!(before.as_deref(), Some(start), "{scene}: the keyboard starts on {start}");
        // The pointer goes to the control, then presses it; a dialog or a menu it opened is closed with Escape.
        let escape = if OPENS.contains(&control) { r#", {"t": 1.9, "type": "key", "name": "Escape"}"# } else { "" };
        let events = format!(r#"[{put}, {{"t": 0.4, "type": "move", "key": "{near}"}}, {{"t": 1.2, "type": "tap", "key": "{control}"}}{escape}]"#);
        let after = focused(&format!("{n}-after"), scene, &events, 2.7);
        if after != before {
            wrong.push(format!("{scene}: after a press on {control} the keyboard is on {after:?}, not on {before:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
