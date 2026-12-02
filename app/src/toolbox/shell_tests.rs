//! The tools (Search in files, the notes-to-the-agent preview, tips, the dictation mic) meeting the window's shell: the narrow layout (a sheet, not a centred dialog),
//! back and forward, the drag machine and the scroller's strip. Each is read back from the elements of a window drawn in process with the app's own poll, at the sizes a
//! tiled half screen has.

use crate::settings;
use crate::settings_page::Section;
use crate::state::{Host, Overlay, Rundr};
use crate::toolbox::tips::{self, Tip};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::json;

const NARROW: [(f32, f32); 3] = [(760.0, 1000.0), (640.0, 800.0), (480.0, 800.0)];
const WIDE: [(f32, f32); 2] = [(960.0, 1080.0), (1280.0, 800.0)];

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// `scene` drawn at `size` with the app's own poll, over a folder of its own for what the window writes.
fn window(scene: &str, size: (f32, f32)) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("shell-tools-{scene}"));
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    rt.poll = Some(crate::poll);
    frames(&mut rt, 12);
    (rt, home)
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    rt.invalidate();
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some(key))
}

fn centre(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn press_at(rt: &mut Runtime<Rundr>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 40);
}

fn press(rt: &mut Runtime<Rundr>, key: &str) {
    press_at(rt, centre(rect(rt, key)));
}

fn inside_window(r: [f32; 4], size: (f32, f32)) -> bool {
    r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= size.0 + 0.5 && r[1] + r[3] <= size.1 + 0.5
}

fn find_open(rt: &Runtime<Rundr>) -> bool {
    rt.state.overlays.iter().any(|o| matches!(o, Overlay::FindFiles))
}

// ---- narrow: the new dialogs are sheets ---------------------------------------------------------------------------------------------------------------

/// "Search in files" is a list dialog like the palette, and in a window under 768 pt it is a sheet from the bottom edge like the palette: at most three quarters of the
/// window, its field, its status line and its list inside the window, its rows narrower than it. Wide, it is the centred dialog and has no sheet.
#[test]
fn search_in_files_is_a_sheet_in_a_narrow_window_and_the_centred_dialog_in_a_wide_one() {
    for size in NARROW {
        let (rt, _home) = window("tools-find", size);
        assert!(rt.state.narrow.is_narrow(), "{size:?}");
        let sheet = rect(&rt, "find-sheet");
        assert!((sheet[1] + sheet[3] - size.1).abs() < 1.5, "{size:?}: the sheet sits on the window's bottom edge: {sheet:?}");
        assert!(sheet[3] <= size.1 * 0.75 + 1.0, "{size:?}: and takes at most three quarters of it: {sheet:?}");
        assert!(!has(&rt, "find-dialog"), "{size:?}: no centred dialog as well");
        for key in ["find-input", "find-status", "find-list", "find-row-1"] {
            let r = rect(&rt, key);
            assert!(inside_window(r, size), "{size:?}: {key} is inside the window: {r:?}");
            assert!(r[1] >= sheet[1] - 0.5 && r[1] + r[3] <= sheet[1] + sheet[3] + 0.5, "{size:?}: and inside the sheet: {key} {r:?} in {sheet:?}");
        }
    }
    for size in WIDE {
        let (rt, _home) = window("tools-find", size);
        assert!(has(&rt, "find-dialog") && !has(&rt, "find-sheet"), "{size:?}");
    }
}

/// A sheet has no modal of its own to take Escape: the search field does (it is the one that holds the keys), and a press on the scrim closes it as it closes the palette.
#[test]
fn the_narrow_sheet_of_search_in_files_closes_by_escape_and_by_its_scrim() {
    let size = (640.0, 800.0);
    let (mut rt, _home) = window("tools-find", size);
    assert!(find_open(&rt));
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    frames(&mut rt, 20);
    assert!(!find_open(&rt) && !has(&rt, "find-sheet"), "Escape closed it");
    let (mut rt, _home) = window("tools-find", size);
    press_at(&mut rt, (size.0 / 2.0, 20.0));
    assert!(!find_open(&rt) && !has(&rt, "find-sheet"), "a press on the scrim closed it");
}

/// The preview of "Send notes to the agent" goes through the dialog preset, so in a narrow window it is its sheet with Cancel and the one filled button inside the window.
#[test]
fn the_notes_to_the_agent_preview_is_a_sheet_when_narrow_with_its_buttons_inside_the_window() {
    for scene in ["tell-notes", "next-tell-notes"] {
        for size in NARROW {
            let (rt, _home) = window(scene, size);
            let sheet = rect(&rt, "tell-notes-sheet");
            assert!((sheet[1] + sheet[3] - size.1).abs() < 1.5 && sheet[3] <= size.1 * 0.75 + 1.0, "{scene} {size:?}: {sheet:?}");
            assert!(!has(&rt, "tell-notes-dialog"), "{scene} {size:?}");
            for key in ["tell-cancel", "tell-confirm"] {
                assert!(inside_window(rect(&rt, key), size), "{scene} {size:?}: {key} is inside the window: {:?}", rect(&rt, key));
            }
        }
        let (rt, _home) = window(scene, (1280.0, 800.0));
        assert!(has(&rt, "tell-notes-dialog") && !has(&rt, "tell-notes-sheet"), "{scene}: wide it is the dialog");
    }
}

/// Developer is the last section of the Settings rail and, in a narrow window, the last entry of the selector at the top: it is chosen like any other and its one row
/// is inside the window.
#[test]
fn developer_is_in_the_narrow_settings_selector_and_its_row_fits() {
    for size in NARROW {
        let (mut rt, _home) = window("settings", size);
        press(&mut rt, "settings-mobile-menu");
        for section in Section::ALL {
            assert!(has(&rt, &format!("popup-item-{}", section.id())), "{size:?}: the selector lists {}", section.title());
        }
        press(&mut rt, "popup-item-developer");
        assert_eq!(rt.state.page.section, Section::Developer, "{size:?}");
        assert!(!rt.state.oc.popup.is_open(), "{size:?}: a choice closes the menu");
        let (row, trigger) = (rect(&rt, "dev-rewind"), rect(&rt, "settings-mobile-menu"));
        assert!(inside_window(row, size) && row[2] > 150.0, "{size:?}: the Frame rewind row is inside the window: {row:?}");
        assert!(inside_window(trigger, size), "{size:?}: and so is the selector naming the section: {trigger:?}");
        let label = rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some("settings-mobile-menu")).map(|e| e.label.clone().unwrap_or_default());
        assert_eq!(label.as_deref(), Some("Section: Developer"), "{size:?}");
    }
}

// ---- back and forward ----------------------------------------------------------------------------------------------------------------------------------

/// Pressing a match of "Search in files" opens its file in the Files pane, and that is a place of its own: with a file already open, Back shows that file again (the first
/// Back takes the jump to the match as made), and Forward comes back to the match's file.
#[test]
fn opening_a_match_from_search_in_files_is_a_place_back_and_forward_walk() {
    use crate::toolbox::find_files::Row;
    let (mut rt, _home) = window("tools-find", (1280.0, 800.0));
    let space = rt.state.model.active.clone().unwrap();
    let shown = |rt: &Runtime<Rundr>| rt.state.files.panes[&space].tabs.shown().map(|t| t.path.clone());
    // The person is reading src/main.rs in the Files pane, then searches.
    rt.state.run_as("files.open", json!({ "path": "src/main.rs", "space": space }), false, &mut rune::Tx::default());
    frames(&mut rt, 20);
    assert_eq!(shown(&rt).as_deref(), Some("src/main.rs"));
    rt.state.nav_observe(0.0);
    let (row, path) = {
        let find = &rt.state.toolbox.find;
        find.rows().iter().enumerate().find_map(|(n, r)| match r {
            Row::Hit(h) if find.hits[*h].path != "src/main.rs" => Some((n, find.hits[*h].path.clone())),
            _ => None,
        })
    }
    .expect("a match in another file");
    press(&mut rt, &format!("find-row-{row}"));
    assert!(!find_open(&rt), "the dialog closed");
    assert!(rt.state.files_front().is_some(), "in the Files pane");
    assert_eq!(shown(&rt).as_deref(), Some(path.as_str()), "the match's file is the one shown");
    let answer = rt.state.run_as("nav.back", json!(null), false, &mut rune::Tx::default());
    frames(&mut rt, 20);
    assert_eq!(answer["moved"], json!(true), "Back has somewhere to go: {answer}");
    assert_eq!(shown(&rt).as_deref(), Some("src/main.rs"), "Back shows the file that was open before the match");
    assert!(rt.state.nav.places().iter().any(|p| p.detail == crate::nav::Detail::File(path.clone())), "the match's file is a place of the history: {:?}", rt.state.nav.places());
    let answer = rt.state.run_as("nav.forward", json!(null), false, &mut rune::Tx::default());
    frames(&mut rt, 20);
    assert_eq!(answer["moved"], json!(true), "{answer}");
    assert_eq!(shown(&rt).as_deref(), Some(path.as_str()), "Forward shows the match's file again");
}

// ---- the drag machine ----------------------------------------------------------------------------------------------------------------------------------

fn dragging(rt: &Runtime<Rundr>) -> bool {
    matches!(rt.state.drag.state, crate::drag::machine::State::Dragging { .. })
}

/// Down on `from`, a move well past the slop, a frame; the button stays down.
fn pull(rt: &mut Runtime<Rundr>, from: (f32, f32), by: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    frames(rt, 2);
    for step in 1..=4 {
        let f = step as f32 / 4.0;
        rt.pointer_move(from.0 + by.0 * f, from.1 + by.1 * f);
        frames(rt, 2);
    }
}

/// The pane header is what drags a pane, and the machine must not see a press on what sits on it: the dictation mic and a tip card are pressed, not carried.
#[test]
fn the_dictation_mic_and_a_tip_card_do_not_start_a_drag_though_the_pane_header_they_sit_on_does() {
    // The control: the same pull on the header's title does lift the pane.
    let (mut rt, _home) = window("tools-dictation-idle", (1280.0, 800.0));
    let header = rect(&rt, "header-p1");
    pull(&mut rt, (header[0] + 60.0, header[1] + header[3] / 2.0), (0.0, 120.0));
    assert!(dragging(&rt), "pulling the header lifts the pane: {:?}", rt.state.drag.state);
    rt.pointer_up(header[0] + 60.0, header[1] + 120.0);
    frames(&mut rt, 30);
    // The mic is in that header; pulling it away lifts nothing.
    let (mut rt, _home) = window("tools-dictation-idle", (1280.0, 800.0));
    let mic = centre(rect(&rt, "dictate-mic"));
    assert!(mic.0 > header[0] + header[2] / 2.0, "the mic is in the header's trailing end");
    pull(&mut rt, mic, (-120.0, 120.0));
    assert!(!dragging(&rt), "the mic is not a handle: {:?}", rt.state.drag.state);
    assert!(!has(&rt, "drag-lifted-pane") && !has(&rt, "drop-preview"), "nothing is lifted");
    rt.pointer_up(mic.0 - 120.0, mic.1 + 120.0);
    frames(&mut rt, 30);
    // A tip card floats over the window; pulling it moves nothing under it.
    let (mut rt, _home) = window("tools-tip", (1280.0, 800.0));
    let card = centre(rect(&rt, "toast-title"));
    pull(&mut rt, card, (-160.0, -160.0));
    assert!(!dragging(&rt), "the card is not a handle: {:?}", rt.state.drag.state);
    assert!(!has(&rt, "drag-lifted-pane") && !has(&rt, "drag-lifted-tab"), "nothing is lifted");
    rt.pointer_up(card.0 - 160.0, card.1 - 160.0);
    frames(&mut rt, 30);
}

// ---- the scroller's strip ------------------------------------------------------------------------------------------------------------------------------

/// The scroller keeps the last 8 pt of a viewport at the window's edge for its pill. The stack of tip cards is inset from that edge (32 pt, or 16 where the window is
/// narrow), so a card is never over the pill, whichever page it floats over.
#[test]
fn a_tip_card_is_never_over_the_scrollers_strip_at_the_windows_edge() {
    for size in [(1280.0, 800.0), (480.0, 800.0)] {
        let (mut rt, _home) = window("settings", size);
        rt.update(|s, _| {
            tips::force(s, Tip::SearchFiles);
        });
        frames(&mut rt, 40);
        let (stack, page) = (rect(&rt, "toast-stack"), rect(&rt, "settings-scroll"));
        let strip = page[0] + page[2] - crate::scrolls::GUTTER;
        assert!(has(&rt, "settings-scroll-gutter"), "{size:?}: the page overflows, so it holds the strip");
        assert!(stack[0] + stack[2] <= strip, "{size:?}: the card ends before the strip: {stack:?}, the strip starts at {strip}");
        assert!(stack[0] >= 0.0 && stack[1] >= 0.0, "{size:?}: and it is inside the window");
    }
}
