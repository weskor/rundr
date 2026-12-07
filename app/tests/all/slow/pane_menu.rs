//! The "Pane menu" button of a pane's header opens the menu of that pane under the button, and the menu stays there while the pointer goes down to its rows or the keyboard goes into it. The
//! button is in a group the header builds only while it is lit (`rundr_ui::pane_lit`); the menu is placed by that button's key, and an overlay whose anchor is not in the tree is presented
//! nowhere (at a zero rect, with a scrim that eats the next press). Each case drives the real binary headless with a real pointer or keys and reads the tree it ends with.

use crate::common;
use serde_json::Value;

/// The pointer over the second pane's header, then `rest`.
fn script(rest: &str) -> String {
    format!(r#"[{{"t": 0.3, "type": "move", "key": "header-p2"}}, {rest}]"#)
}

/// The keyboard on the "Pane menu" button as a person brings it there (a press on a control of the chrome leaves the keyboard where it was): in the second pane's terminal, the region key three times (the
/// headers), then Right twice along that pane's header (zoom, split, menu).
const FOCUS_THE_BUTTON: &str = r#"{"t": 0.5, "type": "tap", "key": "rundr-term-2"}, {"t": 2.5, "type": "key", "name": "F6", "ctrl": true}, {"t": 2.7, "type": "key", "name": "F6", "ctrl": true}, {"t": 2.9, "type": "key", "name": "F6", "ctrl": true}, {"t": 3.2, "type": "key", "name": "Right"}, {"t": 3.3, "type": "key", "name": "Right"}"#;
/// Space on the button, which opens the menu with the keyboard in it.
const OPEN_BY_KEY: &str = r#"{"t": 3.5, "type": "key", "name": " "}"#;
const AWAY: &str = r#"{"t": 4.0, "type": "move", "x": 600.0, "y": 400.0}"#;

/// What a run ended with: the `--tree` of the window at `at` seconds.
struct Ended(Value);

fn run(name: &str, events: &str, at: f64) -> Ended {
    run_in("split", name, events, at)
}

/// [`run`] in the scene `scene`.
fn run_in(scene: &str, name: &str, events: &str, at: f64) -> Ended {
    let dir = common::tmp::Tmp::new(&format!("pane-menu-{name}"));
    let (events_file, tree) = (dir.join("events.json"), dir.join("tree.json"));
    std::fs::write(&events_file, events).unwrap();
    let at = at.to_string();
    common::run(scene, "dark", &[&"--size", &"1280x800", &"--script", &events_file, &"--at", &at, &"--tree", &tree]);
    Ended(serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap())
}

impl Ended {
    fn rect(&self, key: &str) -> Option<[f64; 4]> {
        let e = self.0["elements"].as_array().unwrap().iter().find(|e| e["key"] == key)?;
        Some(std::array::from_fn(|i| e["rect"][i].as_f64().unwrap()))
    }

    fn has(&self, key: &str) -> bool {
        self.rect(key).is_some()
    }

    /// The key of the element that has the keyboard.
    fn focused(&self) -> Option<String> {
        fn walk(n: &Value) -> Option<String> {
            if n["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "focused")) {
                return n["key"].as_str().map(str::to_owned);
            }
            n["children"].as_array()?.iter().find_map(walk)
        }
        walk(&self.0["accessibility"])
    }

    /// The open menu is drawn under the "Pane menu" button, ending where the button does.
    fn menu_is_under_the_button(&self) {
        let (menu, button) = (self.rect("popup-menu").expect("a menu is open"), self.rect("menu-p2").expect("the button the menu is anchored on is built"));
        assert!(menu[2] > 100.0 && menu[3] > 100.0, "the menu has a size, it is not presented at a zero rect: {menu:?}");
        assert!(menu[1] >= button[1] + button[3] && menu[1] < button[1] + button[3] + 16.0, "the menu is right under the button: {menu:?} under {button:?}");
        assert!((menu[0] + menu[2] - (button[0] + button[2])).abs() < 24.0, "and ends where the button does: {menu:?} under {button:?}");
    }
}

#[test]
fn a_menu_opened_by_the_pointer_stays_under_its_button_while_the_pointer_goes_to_its_rows_and_a_row_runs() {
    let row = r#"{"t": 1.0, "type": "move", "key": "popup-item-zoom"}"#;
    let there = run("pointer-rows", &script(&format!(r#"{{"t": 0.6, "type": "tap", "key": "menu-p2"}}, {row}"#)), 2.0);
    there.menu_is_under_the_button();
    let picked = run("pointer-pick", &script(&format!(r#"{{"t": 0.6, "type": "tap", "key": "menu-p2"}}, {row}, {{"t": 1.3, "type": "tap", "key": "popup-item-zoom"}}"#)), 2.5);
    assert!(!picked.has("popup-menu"), "the pick closed the menu");
    assert!(!picked.has("header-p1"), "Zoom pane ran for the pane of the menu: only its header is left");
}

#[test]
fn a_menu_opened_with_the_keyboard_stays_under_its_button_and_a_row_picked_with_keys_runs() {
    let open = script(&format!("{FOCUS_THE_BUTTON}, {OPEN_BY_KEY}"));
    run("keys-open", &open, 3.7).menu_is_under_the_button();
    let down = r#"{"t": 3.8, "type": "key", "name": "Down"}, {"t": 3.9, "type": "key", "name": "Down"}, {"t": 4.0, "type": "key", "name": "Enter"}"#;
    let picked = run("keys-pick", &script(&format!("{FOCUS_THE_BUTTON}, {OPEN_BY_KEY}, {down}")), 5.0);
    assert!(!picked.has("popup-menu"), "the pick closed the menu");
    assert!(!picked.has("header-p1"), "Zoom pane ran for the pane of the menu");
}

#[test]
fn escape_closes_the_menu_and_leaves_the_header_as_it_was_with_the_keyboard_in_the_terminal() {
    let escape = r#"{"t": 1.2, "type": "key", "name": "Escape"}"#;
    let by_pointer = run("pointer-escape", &script(&format!(r#"{{"t": 0.6, "type": "tap", "key": "menu-p2"}}, {escape}, {{"t": 1.5, "type": "move", "x": 600.0, "y": 400.0}}"#)), 2.5);
    assert!(!by_pointer.has("popup-menu") && !by_pointer.has("menu-p2"), "the menu is closed and the pointer left the header: the group is not built");
    assert!(by_pointer.focused().is_some_and(|k| k.starts_with("rundr-term-")), "the keyboard is in a terminal: {:?}", by_pointer.focused());
    let escape_later = r#"{"t": 3.8, "type": "key", "name": "Escape"}"#;
    let by_key = run("keys-escape", &script(&format!("{FOCUS_THE_BUTTON}, {OPEN_BY_KEY}, {escape_later}, {AWAY}")), 4.8);
    assert!(!by_key.has("popup-menu") && !by_key.has("menu-p2"), "the menu is closed and neither the pointer nor the keyboard is in the header");
    assert!(by_key.focused().is_some_and(|k| k.starts_with("rundr-term-")), "the keyboard is in a terminal: {:?}", by_key.focused());
}

#[test]
fn escape_on_a_pane_menu_gives_the_keyboard_to_the_terminal_with_the_changes_view_beside_the_panes() {
    // The Changes view in the side region has a place for the keyboard of its own (it takes no key); a menu that is not the view's must not leave the keyboard there.
    let events = r#"[{"t": 0.3, "type": "move", "key": "header-p1"}, {"t": 0.6, "type": "tap", "key": "menu-p1"}, {"t": 1.2, "type": "key", "name": "Escape"}, {"t": 1.6, "type": "move", "x": 300.0, "y": 600.0}]"#;
    let ended = run_in("side-changes-terminal", "side-escape", events, 2.5);
    assert!(!ended.has("popup-menu"), "the menu is closed");
    assert!(ended.focused().is_some_and(|k| k.starts_with("rundr-term-")), "the keyboard is in a terminal: {:?}", ended.focused());
}

/// A pane's menu is a pane's menu however it was opened: the header's ⋯ or a right-click on the header. `open` is the script's step that opens the menu of pane `p1`.
const BY_BUTTON: &str = r#"{"t": 0.6, "type": "tap", "key": "menu-p1"}"#;
const BY_RIGHT_CLICK: &str = r#"{"t": 0.6, "type": "secondary-click", "key": "header-p1"}"#;

/// The menu opened with `open`, closed by Escape (or a pick, in `then`), and what has the keyboard after.
fn after_menu(scene: &str, name: &str, open: &str, then: &str) -> Ended {
    let events = format!(r#"[{{"t": 0.3, "type": "move", "key": "header-p1"}}, {open}, {then}, {{"t": 1.8, "type": "move", "x": 300.0, "y": 600.0}}]"#);
    run_in(scene, name, &events, 2.6)
}

const ESCAPE: &str = r#"{"t": 1.2, "type": "key", "name": "Escape"}"#;

#[test]
fn a_right_click_menu_closed_by_a_key_gives_the_keyboard_to_the_terminal_as_the_buttons_does() {
    for (how, open) in [("button", BY_BUTTON), ("click", BY_RIGHT_CLICK)] {
        let ended = after_menu("side-changes-terminal", &format!("terminal-{how}"), open, ESCAPE);
        assert!(!ended.has("popup-menu"), "{how}: the menu is closed");
        assert!(ended.focused().is_some_and(|k| k.starts_with("rundr-term-")), "{how}: the keyboard is in a terminal: {:?}", ended.focused());
    }
}

/// With the keyboard in the Changes view beside the terminals, the header's ⋯ does not move it, and the menu closed by a key (or a pick) gives it back to the view's place for it (which takes no key): the next `j` or
/// Enter is the view's, never typed into an agent's terminal. A right-click on a header gave that pane the keyboard itself (`pane.focus`, the ring is on the pane), and the keys after its menu are that pane's.
#[test]
fn a_pane_menu_from_the_changes_view_gives_the_keyboard_back_to_it_and_a_right_click_gives_it_to_its_pane() {
    let pick = r#"{"t": 1.0, "type": "key", "name": "Down"}, {"t": 1.1, "type": "key", "name": "Down"}, {"t": 1.2, "type": "key", "name": "Enter"}"#;
    for (closed, then) in [("escape", ESCAPE), ("pick", pick)] {
        let ended = after_menu("side-changes", &format!("view-button-{closed}"), BY_BUTTON, then);
        assert!(!ended.has("popup-menu"), "button/{closed}: the menu is closed");
        // (The view's place for the keyboard is hidden from the accessibility tree: no element has it.)
        assert!(!ended.focused().is_some_and(|k| k.starts_with("rundr-term-")), "button/{closed}: the keyboard is not in a terminal: {:?}", ended.focused());
    }
    let ended = after_menu("side-changes", "view-click-escape", BY_RIGHT_CLICK, ESCAPE);
    assert!(ended.focused().is_some_and(|k| k.starts_with("rundr-term-")), "click: the pane that was clicked has the keyboard: {:?}", ended.focused());
}
