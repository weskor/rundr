//! The 24 pt a person can hit (`docs/design-system.md`, "Small things a person must hit"), pressed with the real pointer: the real binary headless on a scene, the pointer moved onto the control
//! (so what a hover reveals is there) and then to a point just inside or just outside the control's 24 pt box, pressed and let go, and what the press did read back from `--tree`. A point 2 pt
//! inside the box presses the control; a point 2 pt outside does not. (A control the kit draws at 20 pt, the tab's close, has its box made of the kit's button and a ring of four pieces round it:
//! the points are in the ring.)

use serde_json::{Value, json};

use crate::common;

/// The elements `--tree` wrote after `events` ran on `scene`.
fn tree(scene: &str, events: &[Value]) -> Vec<Value> {
    full(scene, events)["elements"].as_array().unwrap().clone()
}

/// The whole `--tree` (the elements and the accessibility tree) after `events` ran on `scene`.
fn full(scene: &str, events: &[Value]) -> Value {
    let dir = common::tmp::Tmp::new("hit");
    let (tree, script) = (dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&script, serde_json::to_string(events).unwrap()).unwrap();
    common::run(scene, "dark", &[&"--tree", &tree, &"--script", &script, &"--at", &"2"]);
    serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap()
}

/// The rect of the element keyed `key` (whose path ends in `end`).
fn rect(els: &[Value], key: &str, end: &str) -> [f32; 4] {
    let e = els.iter().find(|e| e["key"] == key && e["path"].as_str().unwrap().ends_with(end)).unwrap_or_else(|| panic!("no {key}"));
    serde_json::from_value(e["rect"].clone()).unwrap()
}

/// What is left of `scene` after the pointer went to the middle of `over`, then to `at`, and pressed there.
fn pressed(scene: &str, over: [f32; 4], at: (f32, f32)) -> Vec<Value> {
    let (cx, cy) = (over[0] + over[2] / 2.0, over[1] + over[3] / 2.0);
    tree(scene, &[json!({"t": 0.4, "type": "move", "x": cx, "y": cy}), json!({"t": 0.8, "type": "move", "x": at.0, "y": at.1}), json!({"t": 1.0, "type": "down", "x": at.0, "y": at.1}), json!({"t": 1.1, "type": "up", "x": at.0, "y": at.1})])
}

/// The key of the tab the window shows. A space that is added is the one in front at once; its row in the sidebar's list waits for git (up to `rundr_core::spaces::HOLD`, on the wall clock, which a headless run does not keep).
fn space_in_front(els: &[Value]) -> String {
    els.iter().find(|e| e["path"].as_str().is_some_and(|p| p.rsplit_once("/main/tree/").is_some_and(|(_, rest)| rest.starts_with("node-") && !rest.contains('/')))).map_or_else(String::new, |e| e["key"].as_str().unwrap_or_default().to_owned())
}

fn has(els: &[Value], key: &str) -> bool {
    els.iter().any(|e| e["key"] == key)
}

/// The points 2 pt inside each side of the box `b`, and 2 pt outside each side (`(x, y)`), at the middle of the side.
/// Four points of a box's sides, `(x, y)`.
type Sides = [(f32, f32); 4];

fn edges(b: [f32; 4]) -> (Sides, Sides) {
    let (cx, cy, r, d) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0, b[0] + b[2], b[1] + b[3]);
    ([(b[0] + 2.0, cy), (r - 2.0, cy), (cx, b[1] + 2.0), (cx, d - 2.0)], [(b[0] - 2.0, cy), (r + 2.0, cy), (cx, b[1] - 2.0), (cx, d + 2.0)])
}

#[test]
fn the_gutter_plus_opens_the_note_from_2_pt_inside_its_box_and_not_from_2_pt_outside_it() {
    let els: Vec<Value> = tree("change-review", &[]);
    // The plus of line 8: `comment-plus` on the vendored viewer; on the kit's it is a memo named by its line.
    let key = if els.iter().any(|e| e["key"] == "comment-plus.0.n8") { "comment-plus.0.n8" } else { "comment-plus" };
    let box_ = rect(&els, key, &format!("df0.c8/{key}"));
    // Left and right of the box: the line's number and its code, which are not the plus. (Above and below are the next lines' own pluses.)
    let (inside, outside) = edges(box_);
    for at in [inside[0], inside[1]] {
        assert!(has(&pressed("change-review", box_, at), "change-note-input"), "{at:?} is inside the box: the note opens");
    }
    for at in [outside[0], outside[1]] {
        assert!(!has(&pressed("change-review", box_, at), "change-note-input"), "{at:?} is outside the box: no note opens");
    }
}

#[test]
fn the_sidebar_head_s_new_space_adds_a_space_from_2_pt_inside_its_box_on_every_side_and_not_from_2_pt_outside_it() {
    let box_ = rect(&tree("agents", &[]), "space-new", "space-new");
    let before = space_in_front(&tree("agents", &[]));
    let (inside, outside) = edges(box_);
    for at in inside {
        assert_ne!(space_in_front(&pressed("agents", box_, at)), before, "{at:?} is inside the box: a space is added");
    }
    for at in outside {
        assert_eq!(space_in_front(&pressed("agents", box_, at)), before, "{at:?} is outside the box: no space is added");
    }
}

#[test]
fn a_tab_closes_from_2_pt_inside_its_close_box_and_the_press_2_pt_outside_it_is_the_tab_s_own() {
    let tabs = |els: &[Value]| els.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("t-tab"))).count();
    let tab = rect(&tree("change-review", &[]), "t-tab2", "t-tab2");
    // The kit's close is 20 pt, 4 in from the tab's end and from its top: its box is 24, 2 in from each. The points are in the ring the app puts round it (the kit's own button is 20 pt: 2 pt inside
    // the box is its edge), 1 pt inside the box.
    let (right, top) = (tab[0] + tab[2], tab[1]);
    let (cx, cy) = (right - 14.0, top + 14.0);
    let before = tabs(&tree("change-review", &[]));
    for at in [(cx, top + 3.0), (cx, top + 25.0), (right - 3.0, cy), (right - 25.0, cy)] {
        assert_eq!(tabs(&pressed("change-review", tab, at)), before - 1, "{at:?} is inside the box: the tab closes");
    }
    for at in [(cx, top + 0.5), (cx, top + 27.5), (right - 0.5, cy), (right - 28.0, cy)] {
        assert_eq!(tabs(&pressed("change-review", tab, at)), before, "{at:?} is outside the box: the tab stays");
    }
}

/// The ring of four pieces round the kit's close button (`rundr_ui::widgets::hit_ring`, its numbers `TAB_H`, `TAB_SLOT` and `TAB_SLOT_END` in `views/titlebar.rs`) must sit on the kit's own button, 2 pt wide on
/// each side: the test that fails when the kit's slot moves (a rune bump), instead of a ring that closes tabs from a place with no button.
#[test]
fn the_tab_s_hit_ring_is_round_the_kit_s_close_button_touching_it_on_every_side() {
    let els = tree("change-review", &[]);
    let button = els.iter().find(|e| e["role"] == "button" && e["path"].as_str().is_some_and(|p| p.ends_with("/t-tab2/pill/status/close/#0"))).expect("the kit's close button");
    let [x, y, w, h]: [f32; 4] = serde_json::from_value(button["rect"].clone()).unwrap();
    assert_eq!((w, h), (20.0, 20.0), "the kit's close is 20 pt");
    let ring = |piece: &str| rect(&els, piece, &format!("t-tab2/{piece}"));
    assert_eq!(ring("hit-ring-left"), [x - 2.0, y - 2.0, 2.0, h + 4.0]);
    assert_eq!(ring("hit-ring-right"), [x + w, y - 2.0, 2.0, h + 4.0]);
    assert_eq!(ring("hit-ring-top"), [x, y - 2.0, w, 2.0]);
    assert_eq!(ring("hit-ring-bottom"), [x, y + h, w, 2.0]);
}

/// The sidebar's resize handle starts where the box of "New space" ends (4 pt from the edge, 24 wide): a press in the box adds a space, a press 2 pt into the handle adds none and the drag from it resizes.
#[test]
fn the_sidebar_edge_resizes_from_the_handle_and_adds_a_space_only_from_inside_the_new_space_box() {
    let box_ = rect(&tree("agents", &[]), "space-new", "space-new");
    let handle = rect(&tree("agents", &[]), "sidebar-resize", "sidebar-resize");
    assert_eq!(box_[0] + box_[2], handle[0], "the handle starts where the box ends");
    let before = space_in_front(&tree("agents", &[]));
    let cy = box_[1] + box_[3] / 2.0;
    let drag = |x: f32| tree("agents", &[json!({"t": 0.4, "type": "move", "x": x, "y": cy}), json!({"t": 0.6, "type": "down", "x": x, "y": cy}), json!({"t": 0.8, "type": "move", "x": x + 40.0, "y": cy}), json!({"t": 1.0, "type": "up", "x": x + 40.0, "y": cy})]);
    let at = (handle[0] - 2.0, cy);
    let inside = pressed("agents", box_, at);
    assert_ne!(space_in_front(&inside), before, "2 pt inside the box: a space is added");
    assert_eq!(rect(&inside, "sidebar-resize", "sidebar-resize")[0], handle[0], "and the sidebar is not resized");
    assert_eq!(rect(&drag(handle[0] - 2.0), "sidebar-resize", "sidebar-resize")[0], handle[0], "a drag from inside the box does not resize either");
    let edge = drag(handle[0] + 2.0);
    assert_eq!(space_in_front(&edge), before, "2 pt into the handle: no space is added");
    assert_eq!(rect(&edge, "sidebar-resize", "sidebar-resize")[0], handle[0] + 40.0, "the drag resized the sidebar");
}

/// The activity chevron's box (24 pt, in a 28 pt row) opens the agent's activity; a press 2 pt outside it, still on the row, is the row's own (it takes the agent's terminal): the activity does not open.
#[test]
fn the_activity_chevron_opens_the_activity_from_inside_its_box_and_a_press_outside_it_is_the_rows_own() {
    let els = tree("agents", &[]);
    let (toggle, row) = (rect(&els, "ag-toggle-t2", "ag-toggle-t2"), rect(&els, "ag-t2", "ag-t2"));
    let cy = toggle[1] + toggle[3] / 2.0;
    let on = |x: f32| pressed("agents", row, (x, cy));
    for x in [toggle[0] + 2.0, toggle[0] + toggle[2] - 2.0] {
        let after = on(x);
        assert!(has(&after, "act-card-t2") && has(&after, "body-p1"), "{x}: inside the box the activity opens and the panes stay as they were");
    }
    for x in [toggle[0] - 2.0, toggle[0] + toggle[2] + 2.0] {
        let after = on(x);
        assert!(!has(&after, "act-card-t2") && !has(&after, "body-p1"), "{x}: outside the box the row took the press (its terminal's tab is in front) and the activity stays closed");
    }
}

/// The toast's dismiss (24 pt box) and its "Copy details" take the press from inside their boxes and a press just outside them does nothing to the toast.
#[test]
fn a_toast_s_dismiss_and_its_action_press_from_inside_their_boxes_and_not_from_outside() {
    let els = tree("toasts", &[]);
    let (dismiss, copy) = (rect(&els, "toast-dismiss", "status-toast-3/toast-head/toast-dismiss-cell/toast-dismiss"), rect(&els, "toast-copy-details", "toast-copy-details"));
    let gone = |after: &[Value]| !has(after, "status-toast-3");
    assert!(!gone(&els));
    let front = rect(&els, "status-toast-3", "status-toast-3");
    for (name, b) in [("dismiss", dismiss), ("action", copy)] {
        let (inside, outside) = edges(b);
        for at in [inside[1], inside[3]] {
            assert!(gone(&pressed("toasts", front, at)), "{name} {at:?} is inside the box: the toast goes");
        }
        for at in [outside[1], outside[2]] {
            let after = pressed("toasts", front, at);
            assert!(!gone(&after) && has(&after, "status-toast-1") && has(&after, "status-toast-2"), "{name} {at:?} is outside the box: every toast stays");
        }
    }
}

/// A switch in a settings row: a press anywhere in its 24 pt box flips it once, not twice (the row and the track are one press target).
#[test]
fn a_switch_in_a_row_flips_once_from_its_middle_and_from_2_pt_inside_its_box() {
    let checked = |after: &Value| {
        fn walk(n: &Value) -> Option<bool> {
            if n["role"] == "switch" && n["name"] == "Wrap long lines" {
                return Some(n["states"].as_array().unwrap().iter().any(|s| s == "checked"));
            }
            n["children"].as_array()?.iter().find_map(walk)
        }
        walk(&after["accessibility"]).expect("the switch is in the tree")
    };
    let was = checked(&full("settings-changes", &[]));
    let els = tree("settings-changes", &[]);
    let switch = els.iter().find(|e| e["role"] == "switch" && e["label"] == "Wrap long lines").expect("the switch");
    let b: [f32; 4] = serde_json::from_value(switch["rect"].clone()).unwrap();
    let cy = b[1] + b[3] / 2.0;
    for x in [b[0] + b[2] / 2.0, b[0] + 2.0, b[0] + b[2] - 2.0] {
        let after = full("settings-changes", &[json!({"t": 0.4, "type": "move", "x": x, "y": cy}), json!({"t": 1.0, "type": "down", "x": x, "y": cy}), json!({"t": 1.1, "type": "up", "x": x, "y": cy})]);
        assert_eq!(checked(&after), !was, "{x}: one press, one flip");
    }
}
