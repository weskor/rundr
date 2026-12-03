//! The narrow window in process, at the sizes a tiled half screen has (960x1080, 760x1000, 640x800, 480x800) and at 1280x800: what is beside what, the drawer's
//! way in and every way out, where the keyboard stays while it is open, the Settings selector, the sheets, and the one-pane-at-a-time split with what it does and
//! does not do to the terminals' sizes.

use super::BREAKPOINT;
use crate::drag::pointer_tests::{centre, escape, has, rect, settle, window};
use crate::state::Rundr;
use rune::{Key, KeyEvent, Mods, Runtime, Tx};
use serde_json::json;

const NARROW: [(f32, f32); 3] = [(760.0, 1000.0), (640.0, 800.0), (480.0, 800.0)];
const WIDE: [(f32, f32); 2] = [(960.0, 1080.0), (1280.0, 800.0)];

fn press(rt: &mut Runtime<Rundr>, key: &str) {
    let (x, y) = centre(rect(rt, key));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn key(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

fn focused_path(rt: &Runtime<Rundr>) -> Option<String> {
    rt.elements().iter().find(|e| e.focused && !e.exiting).map(|e| e.path.clone())
}

#[test]
fn the_breakpoint_is_opencodes_and_the_other_two_narrow_modes_use_it() {
    assert_eq!(BREAKPOINT, 768.0);
    assert_eq!(crate::change::next::review::NARROW, BREAKPOINT, "the Changes view's tree sheet");
}

#[test]
fn a_wide_window_has_its_sidebar_beside_the_panes_and_no_drawer() {
    for size in WIDE {
        let rt = window("drag", size);
        assert!(!rt.state.narrow.is_narrow(), "{size:?}");
        assert!(has(&rt, "sidebar") && !has(&rt, "titlebar-sidebar-toggle") && !has(&rt, "drawer"), "{size:?}");
        assert_eq!(rect(&rt, "sidebar")[0], 0.0);
        assert!(rect(&rt, "work")[0] > 200.0, "the work column starts after the sidebar");
    }
}

#[test]
fn a_narrow_window_gives_its_whole_width_to_the_work_column_and_has_a_drawer_toggle() {
    for size in NARROW {
        let rt = window("drag", size);
        assert!(rt.state.narrow.is_narrow(), "{size:?}");
        assert!(!has(&rt, "sidebar") && !has(&rt, "sidebar-resize"), "{size:?}: no sidebar beside the panes");
        assert_eq!(rect(&rt, "work")[..3], [0.0, 0.0, size.0], "{size:?}: the work column is the window");
        assert!(has(&rt, "titlebar-sidebar-toggle"), "{size:?}: the toggle is in the titlebar");
        assert!(!has(&rt, "drawer") && !has(&rt, "drawer-scrim"), "{size:?}: closed, it draws nothing");
        // The strip still has the tabs, a new-tab button and the views' buttons, inside the window.
        let bar = rect(&rt, "titlebar");
        assert!(bar[0] + bar[2] <= size.0 + 0.5, "{size:?}: the titlebar fits");
    }
}

#[test]
fn the_toggle_opens_the_drawer_over_the_content_with_the_spaces_and_the_agents() {
    for size in NARROW {
        let mut rt = window("drag", size);
        press(&mut rt, "titlebar-sidebar-toggle");
        assert!(rt.state.narrow.drawer_open(), "{size:?}");
        let drawer = rect(&rt, "drawer");
        assert_eq!((drawer[0], drawer[1], drawer[2], drawer[3]), (0.0, 0.0, super::DRAWER_W, size.1), "{size:?}: a column over the left edge");
        assert_eq!(rect(&rt, "drawer-scrim")[2..], [size.0, size.1], "{size:?}: the scrim covers the window");
        assert!(has(&rt, "spaces") && has(&rt, "agents") && has(&rt, "space-sp2"), "{size:?}: the spaces and the agents list are in it");
        assert_eq!(rect(&rt, "work")[0], 0.0, "{size:?}: the content did not move");
    }
}

#[test]
fn every_way_out_closes_the_drawer_and_a_choice_in_it_is_one() {
    let size = (640.0, 800.0);
    // The scrim, Escape, the toggle again, a space.
    let mut rt = window("drag", size);
    press(&mut rt, "titlebar-sidebar-toggle");
    rt.pointer_move(500.0, 400.0);
    rt.pointer_down(500.0, 400.0);
    rt.pointer_up(500.0, 400.0);
    settle(&mut rt);
    assert!(!rt.state.narrow.drawer_open() && !has(&rt, "drawer") && !has(&rt, "drawer-scrim"), "a press on the scrim");
    press(&mut rt, "titlebar-sidebar-toggle");
    escape(&mut rt);
    assert!(!rt.state.narrow.drawer_open() && !has(&rt, "drawer"), "Escape");
    press(&mut rt, "titlebar-sidebar-toggle");
    assert!(rt.state.narrow.drawer_open());
    rt.state.run("sidebar.toggle", json!(null), &mut Tx::default());
    rt.invalidate();
    settle(&mut rt);
    assert!(!rt.state.narrow.drawer_open(), "the toggle's own command");
    press(&mut rt, "titlebar-sidebar-toggle");
    press(&mut rt, "space-sp2");
    assert_eq!(rt.state.model.active.as_deref(), Some("sp2"), "the space was chosen");
    assert!(!rt.state.narrow.drawer_open() && !has(&rt, "drawer"), "and the drawer has done its work");
}

#[test]
fn a_command_that_is_refused_leaves_the_drawer_open_and_one_that_runs_closes_it() {
    // The drawer closed before the command was checked: a refused command had closed the drawer and done nothing.
    let mut rt = window("drag", (640.0, 800.0));
    press(&mut rt, "titlebar-sidebar-toggle");
    let said = rt.state.run_as("space.select", json!({ "no-such-argument": 1 }), false, &mut Tx::default());
    assert!(said.get("error").is_some(), "{said}");
    assert!(rt.state.narrow.drawer_open(), "refused: the drawer stays");
    let said = rt.state.run_as("space.select", json!({ "id": "sp2" }), false, &mut Tx::default());
    assert!(said.get("error").is_none(), "{said}");
    assert!(!rt.state.narrow.drawer_open(), "run: the drawer has done its work");
}

#[test]
fn the_keyboard_stays_in_the_drawer_while_it_is_open() {
    let mut rt = window("drag", (640.0, 800.0));
    press(&mut rt, "titlebar-sidebar-toggle");
    let mut seen = 0;
    for _ in 0..14 {
        key(&mut rt, Key::Tab);
        let path = focused_path(&rt).expect("something has the focus while the drawer is open");
        assert!(path.contains("/drawer/") || path.contains("/drawer#"), "focus left the drawer: {path}");
        seen += 1;
    }
    assert_eq!(seen, 14);
    // Behind it nothing takes a key or a press: the strip is inert.
    let tab = centre(rect(&rt, "t-tab2"));
    rt.pointer_move(tab.0, tab.1);
    assert!(rt.state.narrow.drawer_open());
}

#[test]
fn widening_the_window_past_the_breakpoint_puts_the_sidebar_back_and_drops_the_drawer() {
    let mut rt = window("drag", (640.0, 800.0));
    press(&mut rt, "titlebar-sidebar-toggle");
    assert!(rt.state.narrow.drawer_open());
    rt.set_viewport((1280.0, 800.0), 1.0);
    settle(&mut rt);
    assert!(!rt.state.narrow.is_narrow() && !rt.state.narrow.drawer_open());
    assert!(has(&rt, "sidebar") && !has(&rt, "drawer") && !has(&rt, "titlebar-sidebar-toggle"));
    rt.set_viewport((700.0, 800.0), 1.0);
    settle(&mut rt);
    assert!(rt.state.narrow.is_narrow() && !has(&rt, "sidebar") && !rt.state.narrow.drawer_open(), "narrow again: closed, not opened by itself");
}

#[test]
fn settings_has_a_selector_at_the_top_instead_of_its_rail_and_the_rail_is_back_when_wide() {
    for size in NARROW {
        let mut rt = window("settings", size);
        assert!(!has(&rt, "settings-rail") && has(&rt, "settings-mobile-menu"), "{size:?}");
        let page = rect(&rt, "settings-page");
        assert!(page[2] >= size.0 - 16.5, "{size:?}: the page has the window, less the card's margins");
        press(&mut rt, "settings-mobile-menu");
        assert!(rt.state.oc.popup.is_open(), "{size:?}: the sections are a menu");
        press(&mut rt, "popup-item-terminal");
        assert_eq!(rt.state.page.section, crate::settings_page::Section::Terminal, "{size:?}");
        assert!(!rt.state.oc.popup.is_open());
    }
    let rt = window("settings", (1280.0, 800.0));
    assert!(has(&rt, "settings-rail") && !has(&rt, "settings-mobile-menu"));
}

#[test]
fn the_palette_and_the_dialogs_are_sheets_from_the_bottom_when_narrow_and_not_when_wide() {
    for size in NARROW {
        let rt = window("palette", size);
        let sheet = rect(&rt, "palette-sheet");
        assert!((sheet[1] + sheet[3] - size.1).abs() < 1.5, "{size:?}: the palette sheet sits on the window's bottom edge: {sheet:?}");
        assert!(sheet[3] <= size.1 * 0.75 + 1.0, "{size:?}: and takes at most three quarters of it");
        let rt = window("help", size);
        assert!(rt.elements().iter().any(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.ends_with("-sheet"))), "{size:?}: the keys dialog is a sheet");
    }
    for size in WIDE {
        let rt = window("palette", size);
        assert!(!has(&rt, "palette-sheet"), "{size:?}");
        let rt = window("help", size);
        assert!(!rt.elements().iter().any(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.ends_with("-sheet"))), "{size:?}");
    }
}

#[test]
fn files_and_changes_fold_at_the_same_breakpoint_as_the_window() {
    // Files: the tree and the file side by side only from 768; under it, the file alone.
    // (The tree stays away from a Changes card under 900 pt, which the 8 pt margins either side and the sidebar's rail make a window of 968.)
    for (size, narrow) in [((1280.0, 800.0), false), ((968.0, 1080.0), false), ((760.0, 1000.0), true), ((640.0, 800.0), true), ((480.0, 800.0), true)] {
        let rt = window("files-code", size);
        assert_eq!(rt.state.narrow.is_narrow(), narrow, "{size:?}");
        assert_eq!(has(&rt, "files-tree-wrap"), !narrow, "{size:?}: Files has its tree beside the file only when the window is wide");
        assert!(has(&rt, "files-viewer"), "{size:?}");
        // Changes: its tree is a column beside the diff only when wide, and a sheet the toggle opens when narrow.
        let rt = window("next-review", size);
        assert_eq!(has(&rt, "chg-tree"), !narrow, "{size:?}: Changes has its tree beside the diff only when the window is wide");
    }
}

// ---- the panes ---------------------------------------------------------------------------------------------------------------------

fn panes_shown(rt: &Runtime<Rundr>) -> Vec<String> {
    let mut shown: Vec<String> = rt.elements().iter().filter(|e| !e.exiting).filter_map(|e| e.key.clone()).filter(|k| matches!(k.as_str(), "pane-p1" | "pane-p2" | "pane-p3")).collect();
    shown.sort();
    shown.dedup();
    shown
}

#[test]
fn panes_that_would_each_get_under_the_minimum_show_one_at_a_time_under_a_switcher() {
    // Two panes: side by side while each gets 360 (a 744 point area, less the 8 point seam, gives 368), one at a time under that.
    let rt = window("split", (760.0, 1000.0));
    assert_eq!(panes_shown(&rt).len(), 2, "368 points each: both show");
    assert!(!has(&rt, "pane-switcher"));
    for size in [(640.0, 800.0), (480.0, 800.0)] {
        let rt = window("split", size);
        assert_eq!(panes_shown(&rt), ["pane-p1"], "{size:?}: the focused pane alone");
        assert!(has(&rt, "pane-switcher") && has(&rt, "pane-chip-p1") && has(&rt, "pane-chip-p2"), "{size:?}: a chip for each pane");
        let frame = rect(&rt, "pane-p1");
        assert!((frame[2] - (size.0 - 16.0)).abs() < 1.5, "{size:?}: it has the whole width, less the margins either side: {frame:?}");
    }
    // Three panes at 760 are under it too.
    let rt = window("split-three", (760.0, 1000.0));
    assert_eq!(panes_shown(&rt), ["pane-p2"], "the focused one of three");
    // Wide: all three, no switcher.
    let rt = window("split-three", (1280.0, 800.0));
    assert_eq!(panes_shown(&rt).len(), 3);
    assert!(!has(&rt, "pane-switcher"));
}

#[test]
fn the_switcher_shows_another_pane_and_the_focus_follows_it_without_closing_or_resizing_any_in_the_core() {
    let mut rt = window("split-three", (1280.0, 800.0));
    let size = |rt: &Runtime<Rundr>, pane: &str| rt.state.terms[pane].term.size();
    let wide: Vec<(u16, u16)> = ["p1", "p2", "p3"].iter().map(|p| size(&rt, p)).collect();
    let terminals = rt.state.model.all_addresses().len();
    rt.set_viewport((640.0, 800.0), 1.0);
    settle(&mut rt);
    assert_eq!(panes_shown(&rt), ["pane-p2"]);
    // The pane shown fills the window (one resize); the two that are out of sight were never laid out: their grids, and so their programs' sizes, are what they were.
    assert_ne!(size(&rt, "p2"), wide[1], "the shown pane has its new width");
    assert_eq!((size(&rt, "p1"), size(&rt, "p3")), (wide[0], wide[2]), "hidden panes are not resized");
    press(&mut rt, "pane-chip-p3");
    assert_eq!(panes_shown(&rt), ["pane-p3"], "the pane pressed is the one shown");
    assert_eq!(rt.state.model.focused_pane().as_deref(), Some("p3"), "and the one with the keyboard");
    assert_eq!(size(&rt, "p3"), size(&rt, "p2"), "it is laid out at the same width, so it is resized once, to the grid the other had");
    assert_eq!(size(&rt, "p1"), wide[0], "the third is still untouched");
    assert_eq!(rt.state.model.all_addresses().len(), terminals, "no pane was closed");
    assert_eq!(rt.state.model.active_tab().unwrap().root.panes().len(), 3, "and the split is as it was");
    // Back to wide: the panes are side by side again, each laid out at its own width (what the window's resize does).
    rt.set_viewport((1280.0, 800.0), 1.0);
    settle(&mut rt);
    assert_eq!(panes_shown(&rt).len(), 3);
    assert!(!has(&rt, "pane-switcher"));
}

#[test]
fn the_focus_commands_move_the_shown_pane_too() {
    let mut rt = window("split-three", (640.0, 800.0));
    rt.state.run("pane.go", json!({ "direction": "right" }), &mut Tx::default());
    rt.invalidate();
    settle(&mut rt);
    assert_eq!(panes_shown(&rt), ["pane-p3"]);
}
