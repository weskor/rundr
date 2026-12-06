//! The 24 pt a person can hit (`docs/design-system.md`, "Small things a person must hit"), pressed with the real pointer: the real binary headless on a scene, the pointer moved onto the control
//! (so what a hover reveals is there) and then to a point just inside or just outside the control's 24 pt box, pressed and let go, and what the press did read back from `--tree`. A point 2 pt
//! inside the box presses the control; a point 2 pt outside does not. (A control the kit draws at 20 pt, the tab's close, has its box made of the kit's button and a ring of four pieces round it:
//! the points are in the ring.)

use serde_json::{Value, json};

use crate::common;

/// The elements `--tree` wrote after `events` ran on `scene`.
fn tree(scene: &str, events: &[Value]) -> Vec<Value> {
    let dir = common::tmp::Tmp::new("hit");
    let (tree, script) = (dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&script, serde_json::to_string(events).unwrap()).unwrap();
    common::run(scene, "dark", &[&"--tree", &tree, &"--script", &script, &"--at", &"2"]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    tree["elements"].as_array().unwrap().clone()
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
    let box_ = rect(&tree("change-review", &[]), "comment-plus", "df0.c8/comment-plus");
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
    let spaces = |els: &[Value]| els.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("avatar-sp"))).count();
    let box_ = rect(&tree("agents", &[]), "space-new", "space-new");
    let before = spaces(&tree("agents", &[]));
    let (inside, outside) = edges(box_);
    for at in inside {
        assert_eq!(spaces(&pressed("agents", box_, at)), before + 1, "{at:?} is inside the box: a space is added");
    }
    for at in outside {
        assert_eq!(spaces(&pressed("agents", box_, at)), before, "{at:?} is outside the box: no space is added");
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
