//! The pane chrome, the seams and the micro-detail of the shell (`docs/design-system.md`, "Pane chrome and seams" and "Density and one type voice"), through the real binary, headless, the
//! app's clock stepped virtually: the 24 pt header on the card's fill with its rule, what it reveals on hover and how that settles, the seam's pill, the pane's menu, the terminal's inset and
//! how often its grid is told, and the shell's density and type voice over `--tree`.

use common::shot::{Shot, shot};
use serde_json::{Value, json};

mod common;

const SIZE: &str = "1280x800";

fn opacity(s: &Shot, key: &str) -> f64 {
    s.key(key)["opacity"].as_f64().unwrap()
}

/// The pointer comes onto the element keyed `key` at 0.3 s; the frame is taken at `at`.
fn over(scene: &str, key: &str, at: f64) -> Shot {
    shot(scene, "dark", SIZE, &json!([{ "t": 0.3, "type": "move", "key": key }]), at)
}

// ---- the header -------------------------------------------------------------------------------------------------------------------------------

#[test]
fn every_pane_has_a_24_pt_header_on_the_cards_own_fill_with_a_rule_and_the_focus_is_in_the_title() {
    for theme in ["dark", "light"] {
        for scene in ["split", "pane"] {
            let s = shot(scene, theme, SIZE, &json!([]), 2.0);
            let (card, header) = (s.rect("pane-p1"), s.rect("header-p1"));
            assert_eq!(header[3], 24.0, "{scene} {theme}: the header is 24 pt");
            assert_eq!((header[0], header[1], header[2]), (card[0], card[1], card[2]), "{scene} {theme}: it spans the top of the card");
            assert_eq!(s.key("header-p1")["fill"], "#00000000", "{scene} {theme}: no band: the card's own fill shows");
            assert!(!s.key("header-p1")["borderColor"].is_null(), "{scene} {theme}: a rule under it");
            assert_ne!(s.key("pane-p1")["fill"], "#00000000");
        }
    }
    let s = shot("split", "dark", SIZE, &json!([]), 2.0);
    let weight = |key: &str| s.key(key)["textStyle"]["weight"].as_f64().unwrap();
    assert_eq!((weight("title-p1"), weight("title-p2")), (530.0, 440.0), "the focused pane's title is 13/530, the other's 13/440");
    assert_eq!(s.key("title-p1")["textStyle"]["size"], 13.0);
    assert_ne!(s.key("title-p1")["color"], s.key("title-p2")["color"], "and the focused one is in the text ink, the other in the faint one");
    assert!(s.key("title-p2")["rect"][2].as_f64().unwrap() > 300.0, "a title has the room between the mark and the actions");
}

#[test]
fn at_rest_only_the_close_button_shows_and_the_rest_fade_in_with_the_pointer_and_settle() {
    let rest = shot("split", "dark", SIZE, &json!([]), 2.0);
    assert_eq!(opacity(&rest, "close-p2"), 1.0, "close is always there");
    for key in ["zoom-p2", "split-p2", "menu-p2"] {
        assert_eq!(opacity(&rest, key), 0.0, "{key} is hidden until the pointer or the keyboard is in the header");
    }
    // The header at rest: its one title and its one control.
    assert_eq!(rest.visible_runs("header-p2"), 1, "a title and nothing else is said at rest");

    let start = over("split", "header-p2", 0.33);
    let mid = opacity(&start, "zoom-p2");
    assert!(mid > 0.0 && mid < 1.0, "0.03 s into the fade the zoom button is part way ({mid}): a fade, not a cut");
    let shown = over("split", "header-p2", 1.0);
    for key in ["zoom-p2", "split-p2", "menu-p2", "close-p2"] {
        assert_eq!(opacity(&shown, key), 1.0, "{key} is in after the 0.15 s fade");
    }
    assert_eq!(opacity(&shown, "zoom-p1"), 0.0, "the other pane's header is not lit by the pointer");
    let (soon, later) = (over("split", "header-p2", 3.0), over("split", "header-p2", 4.0));
    assert!(soon.after("animating frames") > 5, "the fade moved: {}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "the fade has settled: an idle window draws nothing more");
}

// ---- the seam ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_seam_is_8_pt_of_ground_and_its_pill_fades_in_after_a_rest_of_a_fifth_of_a_second_and_settles() {
    let rest = shot("split", "dark", SIZE, &json!([]), 2.0);
    let (a, seam, b) = (rest.rect("pane-p1"), rest.rect("divider-tab1-0"), rest.rect("pane-p2"));
    assert_eq!(seam[2], 8.0, "the seam is 8 wide");
    assert_eq!((a[0] + a[2], b[0]), (seam[0], seam[0] + 8.0), "between two cards, with nothing of its own at rest");
    assert_eq!(opacity(&rest, "seam-pill"), 0.0, "no pill at rest");
    let pill = rest.rect("seam-pill");
    assert_eq!((pill[2], pill[3]), (4.0, 40.0), "OpenCode's pill: 4 by 40");
    assert_eq!(opacity(&over("split", "divider-tab1-0", 0.45), "seam-pill"), 0.0, "0.15 s on the seam is under the 0.2 s delay");
    assert_eq!(opacity(&over("split", "divider-tab1-0", 1.2), "seam-pill"), 1.0, "after the delay and the 0.15 s fade it is in");
    let left = shot("split", "dark", SIZE, &json!([{ "t": 0.3, "type": "move", "key": "divider-tab1-0" }, { "t": 1.0, "type": "move", "key": "pane-p1" }]), 1.5);
    assert_eq!(opacity(&left, "seam-pill"), 0.0, "the pointer left: it fades out in 0.11 s");
    let (soon, later) = (over("split", "divider-tab1-0", 3.0), over("split", "divider-tab1-0", 4.0));
    assert!(soon.after("animating frames") > 5, "the pill moved: {}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "the pill has settled: an idle window draws nothing more");
}

#[test]
fn dragging_a_seam_resizes_the_two_cards_and_the_seam_stays_8_pt() {
    let dragged = shot("split", "dark", SIZE, &json!([{ "t": 0.3, "type": "drag", "key": "divider-tab1-0", "dx": -120, "dy": 0, "dur": 1.0 }]), 2.0);
    let (a, seam, b) = (dragged.rect("pane-p1"), dragged.rect("divider-tab1-0"), dragged.rect("pane-p2"));
    assert!(a[2] < 400.0 && b[2] > 600.0, "the left card narrowed by about 120 and the right one widened: {a:?} {b:?}");
    assert_eq!(seam[2], 8.0, "the seam is still 8 wide");
    assert_eq!(a[0] + a[2], seam[0]);
}

// ---- the pane's menu --------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_pane_has_a_menu_from_its_header_and_the_context_menu_runs_on_that_pane() {
    let items = ["popup-item-right", "popup-item-down", "popup-item-zoom", "popup-item-close"];
    for (script, how) in [
        (json!([{ "t": 0.3, "type": "tap", "key": "menu-p2" }]), "the header's menu button"),
        (json!([{ "t": 0.3, "type": "secondary-click", "key": "header-p2" }]), "a right-click on the header"),
    ] {
        let menu = shot("split", "dark", SIZE, &script, 1.0);
        for item in items {
            assert!(menu.has(item), "{how}: {item}");
        }
    }
    // Split down from the menu of the right pane (not the focused one) divides that pane: a third card is drawn inside the right half.
    let split = shot("split", "dark", SIZE, &json!([{ "t": 0.3, "type": "tap", "key": "menu-p2" }, { "t": 0.9, "type": "tap", "key": "popup-item-down" }]), 3.0);
    let headers: Vec<&Value> = split.elements.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("header-"))).collect();
    assert_eq!(headers.len(), 3, "the pane was split: three headers");
    let left = split.rect("pane-p1");
    assert_eq!((left[2], left[3]), (508.0, 748.0), "the left pane was not touched");
}

#[test]
fn the_keyboard_in_a_split_rings_the_focused_card_in_the_focus_colour_and_a_click_or_rest_does_not() {
    // Alt+L (`pane.go:right`) takes the keyboard to the right pane: a 2 pt `focus` ring inside its card's corners, over the terminal. At rest, and for a pane pressed with the pointer, there is none.
    let ink = |s: &Shot, key: &str| {
        let r = s.rect(key);
        s.at(((r[0] + 1.0) * s.scale) as usize, ((r[1] + r[3] / 2.0) * s.scale) as usize)
    };
    let ringed = shot("split", "dark", SIZE, &json!([{ "t": 0.3, "type": "key", "name": "l", "alt": true }]), 1.0);
    assert_eq!(ink(&ringed, "pane-p2"), [0xa2, 0xbc, 0xff], "the focused card's left edge is the dark theme's focus ring");
    assert_ne!(ink(&ringed, "pane-p1"), [0xa2, 0xbc, 0xff], "the other card has none");
    let rest = shot("split", "dark", SIZE, &json!([]), 1.0);
    assert_ne!(ink(&rest, "pane-p1"), [0xa2, 0xbc, 0xff], "no ring at rest");
    let pressed = shot("split", "dark", SIZE, &json!([{ "t": 0.3, "type": "tap", "key": "header-p2" }]), 1.0);
    assert_ne!(ink(&pressed, "pane-p2"), [0xa2, 0xbc, 0xff], "a press on a header is not the keyboard: no ring");
    let light = shot("split", "light", SIZE, &json!([{ "t": 0.3, "type": "key", "name": "l", "alt": true }]), 1.0);
    assert_eq!(ink(&light, "pane-p2"), [0x76, 0x98, 0xfd], "and the light theme's");
}

// ---- the terminal inside the card -------------------------------------------------------------------------------------------------------------

#[test]
fn the_terminal_is_inset_12_by_8_and_its_grid_is_told_once() {
    let s = shot("pane", "dark", SIZE, &json!([]), 2.0);
    let (card, term) = (s.rect("pane-p1"), s.rect("rundr-term-1"));
    assert_eq!((term[0], term[1], term[2]), (card[0], card[1] + 24.0, card[2]), "the terminal fills the card under its 24 pt header");
    // The cursor of the scene sits at column 2 of row 12: its cell says where the grid starts.
    let cell = s.cursor.expect("the terminal has a cursor");
    assert_eq!(cell[0], term[0] + 12.0 + 2.0 * cell[2], "the grid starts 12 pt in from the card's left edge");
    assert_eq!(cell[1], term[1] + 8.0 + 12.0 * cell[3], "and 8 pt down from the header's rule");
    assert_eq!(cell[3], 19.5, "a row is as tall as it has always been: Comfortable is the default line height");
    assert!(s.stderr.contains("1 grid size changes"), "the program is told its size once, when it first fills the card: {}", s.stderr);
    let split = shot("split", "dark", SIZE, &json!([]), 2.0);
    assert!(split.stderr.contains("2 grid size changes"), "one each for the two panes: {}", split.stderr);
}

#[test]
fn the_settings_terminal_page_has_the_line_height_row_with_comfortable_the_default() {
    let s = shot("settings-terminal", "dark", SIZE, &json!([]), 2.0);
    assert!(s.has("line-height-words") || s.has("line-height"), "Settings › Terminal › Line height");
    let words = s.words("line-height");
    for choice in ["Comfortable", "Compact", "Tight"] {
        assert!(words.contains(choice), "{choice} in {words:?}");
    }
}

// ---- density and one type voice ----------------------------------------------------------------------------------------------------------------

/// The four styles chrome text is set in: `UI` 13/440/16, `UI_MED` 13/530/16, `SECTION` 12/530/16 and `COUNT` 11/530/16 (size, weight, line height).
const CHROME: [(f64, f64, f64); 4] = [(13.0, 440.0, 16.0), (13.0, 530.0, 16.0), (12.0, 530.0, 16.0), (11.0, 530.0, 16.0)];

/// The text runs of the shell's chrome in `shot`: whatever is under the sidebar, the titlebar or a pane's header.
fn chrome_runs(s: &Shot) -> Vec<&Value> {
    let in_chrome = |p: &str| p.split('/').any(|seg| seg == "sidebar" || seg == "titlebar" || seg.starts_with("header-"));
    s.elements.iter().filter(|e| e["text"].as_str().is_some_and(|t| !t.is_empty()) && e["path"].as_str().is_some_and(in_chrome)).collect()
}

#[test]
fn the_shells_chrome_text_is_set_in_the_four_chrome_styles_and_in_no_other() {
    let scenes = ["sidebar", "sidebar-local", "agents", "agents-open", "needs-you", "empty", "split", "split-three", "pane", "names", "avatars", "rail"];
    for theme in ["dark", "light"] {
        for scene in scenes {
            let s = shot(scene, theme, SIZE, &json!([]), 2.0);
            let runs = chrome_runs(&s);
            assert!(!runs.is_empty(), "{scene} {theme}: the chrome has words");
            for run in runs {
                let style = &run["textStyle"];
                let found = (style["size"].as_f64().unwrap(), style["weight"].as_f64().unwrap(), style["lineHeight"].as_f64().unwrap());
                assert!(CHROME.contains(&found), "{scene} {theme}: {:?} is set in {found:?}, which is not a chrome style (13/440/16, 13/530/16, 12/530/16, 11/530/16)", run["text"]);
            }
        }
    }
}

#[test]
fn an_agent_row_is_a_name_and_its_program_and_the_peeks_state_is_a_dot_and_a_faint_word() {
    let s = shot("agents-open", "dark", SIZE, &json!([]), 2.0);
    let rows: Vec<&str> = s.elements.iter().filter_map(|e| e["key"].as_str()).filter(|k| k.starts_with("ag-") && !k.starts_with("ag-toggle")).collect();
    assert!(!rows.is_empty(), "the agents list has rows");
    for row in rows {
        assert!(!s.words(row).contains('>'), "{row}: {:?} has the old `program > tab` separator", s.words(row));
    }
    let peek = shot("peek", "dark", SIZE, &json!([]), 2.0);
    let state = peek.within("peek-state");
    assert!(state.iter().any(|e| e["rect"][2] == 7.0 && e["rect"][3] == 7.0), "a 7 by 7 dot");
    assert!(state.iter().any(|e| e["text"].as_str().is_some_and(|t| !t.is_empty()) && e["color"] == "#808080ff"), "and its word in the faint ink, not in a status colour");
}

#[test]
fn a_pane_header_at_rest_is_a_title_and_a_close_button_and_nothing_else() {
    // OpenCode's panel header carries 0.99 controls and 2.64 text runs per 100 x 100 pt (a 48 pt band); a terminal's 24 pt header carries one of each in a card hundreds of points wide.
    for scene in ["split", "split-three", "pane"] {
        let s = shot(scene, "dark", SIZE, &json!([]), 2.0);
        for header in s.elements.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("header-p"))) {
            let key = header["key"].as_str().unwrap();
            let controls = s.within(key).iter().filter(|e| e["role"] == "button" && e["opacity"].as_f64().unwrap_or(1.0) >= 0.05 && e["layerOpacity"].as_f64().unwrap_or(1.0) >= 0.05).count();
            assert_eq!(controls, 1, "{scene} {key}: only close shows at rest");
            assert_eq!(s.visible_runs(key), 1, "{scene} {key}: only the title is said at rest");
        }
    }
}
