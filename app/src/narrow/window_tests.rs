//! The narrow window in process, at the sizes a tiled half screen has (960x1080, 760x1000, 640x800, 480x800) and at 1280x800: what is beside what, the drawer's
//! way in and every way out, where the keyboard stays while it is open, the Settings selector, the sheets, and the one-pane-at-a-time split with what it does and
//! does not do to the terminals' sizes.

use crate::drag::pointer_tests::{centre, has, rect, settle, window};
use crate::state::Rundr;
use rune::Runtime;

fn press(rt: &mut Runtime<Rundr>, key: &str) {
    let (x, y) = centre(rect(rt, key));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

// ---- the panes ---------------------------------------------------------------------------------------------------------------------

fn panes_shown(rt: &Runtime<Rundr>) -> Vec<String> {
    let mut shown: Vec<String> = rt.elements().iter().filter(|e| !e.exiting).filter_map(|e| e.key.clone()).filter(|k| matches!(k.as_str(), "pane-p1" | "pane-p2" | "pane-p3")).collect();
    shown.sort();
    shown.dedup();
    shown
}

#[test]
fn the_switcher_shows_another_pane_and_the_focus_follows_it_without_closing_or_resizing_any_in_the_core() {
    // 1280 wide: 320 pt each fit in a split whose second half is halved again (the sidebar takes 240), so all three are shown.
    let mut rt = window("split-three", (1280.0, 800.0));
    let size = |rt: &Runtime<Rundr>, pane: &str| rt.state.panes.terms[pane].term.size();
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

/// At 150 % a window 1280 wide has 853 points, over the breakpoint: the sidebar stays beside the panes. (The width was divided by the zoom twice, 569, and the layout went narrow.)
#[test]
fn a_zoomed_window_is_as_wide_as_the_zoom_leaves_it_and_no_narrower() {
    let mut rt = window("split-three", (1280.0, 800.0));
    rt.update(|s, _| s.settings.zoom = 1.5);
    settle(&mut rt);
    assert!((rt.state.narrow.width() - 1280.0 / 1.5).abs() < 1.0 && !rt.state.narrow.is_narrow(), "measured {}", rt.state.narrow.width());
}

