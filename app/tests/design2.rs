//! The titlebar, the tabs and the sidebar in OpenCode's language, through the real binary (headless, the app's clock stepped virtually): a tab's hover card and its timing, the strip
//! that scrolls with a menu of every tab, names that fade at their cut, the selected row's wash that glides and settles, the one row anatomy and what it says, the lists' drag, and the
//! composed empty cards.

use serde_json::{Value, json};

mod common;

/// A headless render: its pixels, the element tree of the same frame and what the run said on stderr.
struct Shot {
    width: usize,
    pixels: Vec<u8>,
    elements: Vec<Value>,
    scale: f64,
    stderr: String,
}

impl Shot {
    fn find(&self, key: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["key"] == key)
    }

    fn key(&self, key: &str) -> &Value {
        self.find(key).unwrap_or_else(|| panic!("no element keyed {key}"))
    }

    fn has(&self, key: &str) -> bool {
        self.find(key).is_some()
    }

    fn rect_of(e: &Value) -> [f64; 4] {
        let r = &e["rect"];
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        Self::rect_of(self.key(key))
    }

    /// The elements whose path runs through the element keyed `key`.
    fn within(&self, key: &str) -> Vec<&Value> {
        self.elements.iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, key))).collect()
    }

    /// The text of the first text run inside the element keyed `key`.
    fn words(&self, key: &str) -> String {
        self.within(key).iter().filter_map(|e| e["text"].as_str()).collect::<Vec<_>>().join(" ")
    }

    /// How many non-empty text runs inside the element keyed `key` are drawn at rest: none of them, nor any element above it in the tree, is at an opacity under 0.05.
    fn visible_runs(&self, key: &str) -> usize {
        let opacity: std::collections::HashMap<&str, f64> = self.elements.iter().filter_map(|e| Some((e["path"].as_str()?, e["opacity"].as_f64().unwrap_or(1.0)))).collect();
        let shown = |path: &str| path.match_indices('/').map(|(i, _)| &path[..i]).chain([path]).all(|p| opacity.get(p).is_none_or(|o| *o >= 0.05));
        self.within(key).iter().filter(|e| e["text"].as_str().is_some_and(|t| !t.is_empty()) && shown(e["path"].as_str().unwrap_or_default())).count()
    }

    /// The text of the card's `key` (`project`, `title`, `pane-0`…): every run of the element keyed so, or inside it.
    fn in_card(&self, key: &str) -> String {
        let is = |p: &str, k: &str| p.split('/').any(|s| s == k);
        let runs = self.elements.iter().filter(|e| e["path"].as_str().is_some_and(|p| is(p, "tab-preview") && is(p, key)));
        runs.filter_map(|e| e["text"].as_str()).collect::<Vec<_>>().join(" ")
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The number after `label` in the run's output (`animating frames 12`).
    fn after(&self, label: &str) -> u32 {
        let at = self.stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{}", self.stderr)) + label.len();
        self.stderr[at..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?}"))
    }
}

/// `scene` at `size` under `theme`, with `script` run on it and the frame taken at `at` seconds.
fn shot(scene: &str, theme: &str, size: &str, script: &Value, at: f64) -> Shot {
    let dir = common::tmp::Tmp::new("design2-shot");
    let (png, tree, events) = (dir.join("shot.png"), dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&events, script.to_string()).unwrap();
    let at = at.to_string();
    let stderr = common::run(scene, theme, &[&"--snap", &png, &"--tree", &tree, &"--size", &size, &"--script", &events, &"--at", &at]);
    let (width, _, pixels) = common::read_png(&png);
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    Shot { width: width as usize, pixels, elements: t["elements"].as_array().cloned().unwrap_or_default(), scale: t["scale"].as_f64().unwrap_or(2.0), stderr }
}

fn plain(scene: &str, theme: &str, size: &str) -> Shot {
    shot(scene, theme, size, &json!([]), 2.0)
}

// ---- the tab's hover card ------------------------------------------------------------------------------------------------------------------

const SIZE: &str = "1280x800";

/// Rests on tab 2 of the `drag` scene from 0.2 s.
fn rest_on_tab(extra: Value, at: f64) -> Shot {
    let mut script = vec![json!({ "t": 0.2, "type": "move", "key": "t-tab2" })];
    script.extend(extra.as_array().cloned().unwrap_or_default());
    shot("drag", "dark", SIZE, &Value::Array(script), at)
}

#[test]
fn a_card_shows_after_a_rest_of_three_quarters_of_a_second_and_not_before() {
    assert!(!rest_on_tab(json!([]), 0.2 + 0.5).has("tab-preview"), "0.5 s on the tab is under the delay");
    let card = rest_on_tab(json!([]), 0.2 + 1.0);
    assert!(card.has("tab-preview"), "1 s on the tab shows its card");
    assert!(!plain("drag", "dark", SIZE).has("tab-preview"), "no pointer on a tab: no card");
}

#[test]
fn the_card_hangs_8_pt_under_its_tab_floating_on_layer1_with_the_space_the_title_and_a_line_per_pane() {
    for theme in ["dark", "light"] {
        let dir = shot("drag", theme, SIZE, &json!([{ "t": 0.2, "type": "move", "key": "t-tab1" }]), 1.3);
        let (tab, card) = (dir.rect("t-tab1"), dir.rect("tab-preview"));
        assert!((card[1] - (tab[1] + tab[3] + 8.0)).abs() <= 1.0, "{theme}: 8 pt under the tab: tab {tab:?} card {card:?}");
        assert!((card[0] - tab[0]).abs() <= 1.0, "{theme}: its start is the tab's start");
        assert!(card[2] <= 320.0 + 0.5, "{theme}: at most 320 wide: {card:?}");
        let e = dir.key("tab-preview");
        assert_eq!(e["radius"].as_f64(), Some(8.0), "{theme}: r8");
        assert_eq!(e["shadows"].as_array().map(Vec::len), Some(4), "{theme}: floating is a stack of four shadows");
        assert_eq!(dir.in_card("project"), "rundr");
        assert_eq!(dir.in_card("title"), "main");
        // The first tab holds two panes: a shell and Claude Code working.
        let (first, second) = (dir.in_card("pane-0"), dir.in_card("pane-1"));
        assert!(first.contains("rundr"), "{theme}: the shell's line: {first}");
        assert!(second.contains("Fix the failing palette test") && second.contains("working"), "{theme}: the agent's line names what it does and its state: {second}");
        assert!(dir.elements.iter().any(|e| e["key"] == "ring" && e["path"].as_str().is_some_and(|p| p.contains("/tab-preview/pane-1/"))), "{theme}: and the working agent has the ring spinner");
    }
}

#[test]
fn the_pointer_leaving_or_any_key_puts_the_card_away_and_a_key_keeps_it_away_for_that_hover() {
    let left = rest_on_tab(json!([{ "t": 1.3, "type": "move", "key": "sidebar-resize" }]), 1.5);
    assert!(!left.has("tab-preview"), "off the tab: gone");
    let typed = rest_on_tab(json!([{ "t": 1.3, "type": "key", "name": "a" }]), 1.5);
    assert!(!typed.has("tab-preview"), "a key: gone");
    let later = rest_on_tab(json!([{ "t": 1.3, "type": "key", "name": "a" }]), 4.0);
    assert!(!later.has("tab-preview"), "and it does not come back while the pointer stays on the same tab");
    let again = rest_on_tab(json!([{ "t": 1.3, "type": "key", "name": "a" }, { "t": 2.0, "type": "move", "key": "sidebar-resize" }, { "t": 2.1, "type": "move", "key": "t-tab2" }]), 3.6);
    assert!(again.has("tab-preview"), "back on the tab after leaving it, it asks again");
}

#[test]
fn hopping_to_the_next_tab_within_half_a_second_shows_its_card_at_once() {
    let hop = rest_on_tab(json!([{ "t": 1.2, "type": "move", "key": "t-tab3" }]), 1.3);
    assert!(hop.has("tab-preview") && hop.in_card("title") == "docs", "the card of tab 3 is up 0.1 s after the pointer came: {}", hop.in_card("title"));
    let pause = rest_on_tab(json!([{ "t": 1.2, "type": "move", "key": "sidebar-resize" }, { "t": 2.5, "type": "move", "key": "t-tab3" }]), 2.7);
    assert!(!pause.has("tab-preview"), "after a pause the next tab waits the whole delay again");
}

#[test]
fn a_drag_keeps_the_card_away() {
    // The press goes down on tab 2 at 0.2 s and the tab is carried until 2.2 s: the pointer rests (is held) on a tab for longer than the delay.
    let dragging = shot("drag", "dark", SIZE, &json!([{ "t": 0.2, "type": "drag", "key": "t-tab2", "dx": 90, "dy": 0, "dur": 2.0 }]), 1.6);
    assert!(dragging.has("drag-lifted-tab"), "the tab is being carried");
    assert!(!dragging.has("tab-preview"), "and no card is up while it is");
}

#[test]
fn an_idle_window_with_a_card_up_draws_nothing_more_and_the_card_has_no_transition() {
    let (soon, later) = (rest_on_tab(json!([]), 3.0), rest_on_tab(json!([]), 4.0));
    assert!(soon.has("tab-preview"));
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "the window stopped drawing:\n{}\n{}", soon.stderr, later.stderr);
}

// ---- the strip that scrolls ---------------------------------------------------------------------------------------------------------------

const SMALL: &str = "800x600";

#[test]
fn twelve_tabs_that_do_not_fit_scroll_with_a_menu_of_every_tab_with_its_state() {
    let strip = plain("tabs-many", "dark", SMALL);
    let (scroll, list) = (strip.rect("tabs-scroll"), strip.rect("tabs-list"));
    assert!(list[2] > scroll[2] + 20.0, "the tabs are wider than the room they scroll in: {list:?} in {scroll:?}");
    let tabs: Vec<[f64; 4]> = (1..=12).map(|n| strip.rect(&format!("t-tab{n}"))).collect();
    assert!(tabs.iter().all(|t| (t[2] - 28.0).abs() < 0.6 && t[3] == 28.0), "28 pt each at the narrowest: {tabs:?}");
    let button = strip.rect("tabs-all");
    assert_eq!((button[2], button[3]), (28.0, 28.0), "the menu button is a 28 pt icon button");
    let fits = plain("tabs-many", "dark", "1280x800");
    assert!(!fits.has("tabs-all"), "with the room there is no menu button: they all fit");
    // The menu lists every tab, the shown one checked, and choosing one shows it.
    let open = shot("tabs-many", "dark", SMALL, &json!([{ "t": 0.3, "type": "tap", "key": "tabs-all" }]), 1.0);
    let items: Vec<&Value> = open.elements.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("popup-item-tab"))).collect();
    assert_eq!(items.len(), 12, "every tab is a row of the menu: {}", items.len());
    assert!(open.words("popup-item-tab3").contains("Fix the failing palette test"));
    let chosen = shot("tabs-many", "dark", SMALL, &json!([{ "t": 0.3, "type": "tap", "key": "tabs-all" }, { "t": 1.0, "type": "tap", "key": "popup-item-tab9" }]), 2.0);
    assert!(!chosen.has("popup-item-tab9"), "the menu closed on the pick");
    assert_eq!(chosen.key("t-tab9")["itemSelected"], true, "tab 9 is the shown one");
}

/// The strip scrolls with a 24 pt fade at the edge it is cut at: the pixels of a cut tab thin out towards the edge (they are not simply clipped).
#[test]
fn the_cut_edge_of_a_scrolling_strip_fades_in_the_pixels() {
    let strip = plain("tabs-many", "dark", SMALL);
    let scroll = strip.rect("tabs-scroll");
    let (y0, y1) = (((scroll[1] + 4.0) * strip.scale) as usize, ((scroll[1] + scroll[3] - 4.0) * strip.scale) as usize);
    let ground = strip.at(((scroll[0] + scroll[2] + 40.0) * strip.scale) as usize, y0);
    let ink = |x: usize| (y0..y1).map(|y| strip.at(x, y).iter().zip(ground).map(|(a, b)| a.abs_diff(b)).max().unwrap()).max().unwrap();
    let right = ((scroll[0] + scroll[2]) * strip.scale) as usize;
    let near: Vec<u8> = (right - 6..right).map(ink).collect();
    let before: Vec<u8> = (right - 70..right - 50).map(ink).collect();
    assert!(near.iter().max() < before.iter().max(), "the last pixels of the strip are fainter than the ones 25 pt in: {near:?} against {before:?}");
}

// ---- names that fade ---------------------------------------------------------------------------------------------------------------------

/// The darkest-to-brightest step of the text of a name between its columns, over the ground: a name cut with an ellipsis ends in a dot at full strength; one that fades ends
/// in nothing.
fn ink_columns(shot: &Shot, name: [f64; 4], ground: [u8; 3]) -> Vec<u32> {
    let (x0, x1) = ((name[0] * shot.scale) as usize, ((name[0] + name[2]) * shot.scale) as usize);
    let (y0, y1) = (((name[1] - 2.0) * shot.scale) as usize, ((name[1] + name[3] + 2.0) * shot.scale) as usize);
    (x0..x1).map(|x| (y0..y1).map(|y| shot.at(x, y).iter().zip(ground).map(|(a, b)| u32::from(a.abs_diff(b))).sum::<u32>()).max().unwrap()).collect()
}

#[test]
fn a_name_that_does_not_fit_fades_out_at_its_cut_in_the_pixels_in_a_row_a_head_and_an_agent() {
    for theme in ["dark", "light"] {
        let s = plain("sidebar", theme, SIZE);
        let ground = s.at(4, 3 * s.scale as usize);
        // refunds-as-a-joined-table (a worktree row), and the agent whose space is Payments API with its program after it.
        for (what, row) in [("a space's row", "space-sp3"), ("an agent's row", "ag-t3")] {
            let name = Shot::rect_of(s.within(row).into_iter().find(|e| e["key"] == "name").unwrap_or_else(|| panic!("{what} has a name")));
            let ink = ink_columns(&s, name, ground);
            let per = s.scale as usize;
            let peak = ink.iter().copied().max().unwrap();
            let tail = &ink[ink.len() - 2 * per..];
            let end = tail.iter().copied().max().unwrap();
            let seen_late = ink[ink.len() - 14 * per..ink.len() - 6 * per].iter().copied().max().unwrap();
            assert!(end * 3 < peak, "{theme} {what}: the name has faded out by its end: {end} against {peak}");
            assert!(seen_late > end, "{theme} {what}: and it does so gradually, not by a cut: {seen_late} before {end}");
        }
    }
}

// ---- the selected row's wash ---------------------------------------------------------------------------------------------------------------

fn wash_of(s: &Shot, row: &str) -> [f64; 4] {
    Shot::rect_of(s.within(row).into_iter().find(|e| e["key"] == "wash").unwrap_or_else(|| panic!("{row} has the wash")))
}

#[test]
fn the_selected_rows_wash_glides_from_row_to_row_on_a_spring_and_lands_on_it() {
    // `sidebar` has rundr (sp6) shown; pressing the first space selects it.
    let press = json!([{ "t": 0.3, "type": "tap", "key": "space-sp1" }]);
    let (from, to) = (plain("sidebar", "dark", SIZE).rect("space-sp6"), plain("sidebar", "dark", SIZE).rect("space-sp1"));
    assert!(from[1] > to[1] + 100.0);
    let mid = shot("sidebar", "dark", SIZE, &press, 0.45);
    let moving = wash_of(&mid, "space-sp1");
    assert!(moving[1] > to[1] + 8.0 && moving[1] < from[1] - 8.0, "a moment after the press the wash is between the two rows: {moving:?} between {to:?} and {from:?}");
    assert_eq!(moving[3], 28.0, "and it is one 28 pt wash");
    let landed = shot("sidebar", "dark", SIZE, &press, 2.0);
    assert_eq!(wash_of(&landed, "space-sp1"), landed.rect("space-sp1"), "it lands on its row");
    assert!(!landed.within("space-sp6").iter().any(|e| e["key"] == "wash"), "and the row it left has none");
    let (soon, later) = (shot("sidebar", "dark", SIZE, &press, 3.0), shot("sidebar", "dark", SIZE, &press, 4.0));
    assert!(soon.after("animating frames") > 5, "it moved: {}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "and the window stopped drawing:\n{}\n{}", soon.stderr, later.stderr);
}

#[test]
fn a_list_that_changes_moves_the_wash_with_its_row_and_does_not_glide_it_past_the_others() {
    // Folding the agent's activity above the shown agent takes its card away: the row rises with the list, its wash always inside it.
    let fold = json!([{ "t": 0.3, "type": "tap", "key": "ag-toggle-t2" }]);
    let before = plain("agents-open", "dark", SIZE).rect("ag-t1");
    for t in [0.34, 0.4, 0.5, 0.7] {
        let s = shot("agents-open", "dark", SIZE, &fold, t);
        let (row, wash) = (s.rect("ag-t1"), wash_of(&s, "ag-t1"));
        assert!(row[1] <= before[1] + 0.5, "{t}s: the row is on its way up");
        assert!((wash[1] - row[1]).abs() < 0.6 && (wash[3] - row[3]).abs() < 0.6, "{t}s: the wash is the row's own: {wash:?} in {row:?}");
    }
}

// ---- the one row ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_sidebar_is_240_wide_and_every_row_of_every_list_is_the_one_28_pt_anatomy_with_one_mark() {
    let s = plain("sidebar", "dark", SIZE);
    assert_eq!(s.rect("sidebar")[2], 240.0);
    let rows: Vec<&Value> = s.elements.iter().filter(|e| e["key"].as_str().is_some_and(|k| (k.starts_with("space-sp") || k.starts_with("ag-t") || k.starts_with("ag-vps")) && !k.starts_with("ag-toggle-")) && e["role"] == "button").collect();
    assert!(rows.len() >= 12, "the rows of the spaces and of the agents: {}", rows.len());
    for row in &rows {
        let key = row["key"].as_str().unwrap();
        assert_eq!(Shot::rect_of(row)[3], 28.0, "{key} is 28 high");
        assert_eq!(row["radius"].as_f64(), Some(6.0), "{key} is r6");
        let inside: Vec<&Value> = s.elements.iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, key))).collect();
        let marks = inside.iter().filter(|e| e["key"] == "mark").count();
        assert_eq!(marks, 1, "{key} has one trailing slot");
        let lead = inside.iter().find(|e| e["key"] == "lead").map(|e| Shot::rect_of(e));
        assert!(lead.is_none_or(|l| l[2] == 16.0 && l[3] == 16.0), "{key}: the lead is 16 pt");
        let runs = inside.iter().filter(|e| e["text"].as_str().is_some_and(|t| !t.is_empty())).count();
        assert!(runs <= 3, "{key}: a name (one run) and at most a count: {runs}");
    }
    // The selected row is the shown space, its name in `text` at weight 530; the others are in `muted` at 440.
    let name_of = |key: &str| s.within(key).into_iter().find(|e| e["key"] == "name").unwrap().clone();
    assert_eq!(name_of("space-sp6")["textStyle"]["weight"].as_f64(), Some(530.0));
    assert_eq!(name_of("space-sp1")["textStyle"]["weight"].as_f64(), Some(440.0));
}

/// The text runs per 100 x 100 pt of the sidebar's column at rest, counted from the tree, the ones a person can see (an element hidden until hover, or inside one, is not a run
/// at rest). OpenCode's sidebar has about 1.0 to 1.25 and rundr's had 2.91 in the `sidebar` scene. Every row of the busiest scene is 28 pt high, so a column full of rows that
/// each carry a name and the tile's letter cannot go under about 1.5: the figures pin what the design reaches (the first scene is the densest there is: ten spaces and nine agents).
#[test]
fn the_sidebar_at_rest_carries_under_two_thirds_of_the_text_runs_it_had_per_hundred_by_hundred_points() {
    for (scene, most) in [("sidebar", 1.75), ("agents-open", 1.65), ("sidebar-local", 1.4)] {
        let s = plain(scene, "dark", SIZE);
        let side = s.rect("sidebar");
        let runs = s.visible_runs("sidebar") as f64;
        let per = runs / (side[2] * side[3] / 10_000.0);
        assert!(per <= most, "{scene}: {runs} text runs in {side:?} is {per:.2} per 100x100");
    }
}

#[test]
fn what_a_row_used_to_say_is_in_its_tooltip_its_hover_or_its_menu_and_still_works() {
    let s = plain("sidebar", "dark", SIZE);
    // The words that used to follow a name, and the counts: the tooltip.
    let help = |key: &str| s.key(key)["help"].as_str().unwrap_or_default().to_owned();
    assert!(help("space-sp4").contains("3 ahead of its upstream") && help("space-sp4").contains("!565 in review"), "ahead and the request: {}", help("space-sp4"));
    assert!(help("space-sp5").contains("2 behind its upstream") && help("space-sp5").contains("storefront-app"), "behind and where it is: {}", help("space-sp5"));
    // A machine that is not connected: a dot and its state in the tooltip, no words.
    assert!(s.key("machine-nas")["help"].as_str().is_some_and(|h| h.contains("asleep")));
    assert!(!s.elements.iter().any(|e| e["text"] == "asleep" || e["text"] == "Not connected" || e["text"] == "No agents" || e["text"] == "New space there"));
    // The row's menu keeps Open request and Open change.
    let menu = shot("sidebar", "dark", SIZE, &json!([{ "t": 0.3, "type": "secondary-click", "key": "space-sp4" }]), 1.0);
    for item in ["popup-item-change", "popup-item-files", "popup-item-automations", "popup-item-rename", "popup-item-close"] {
        assert!(menu.has(item), "the space menu has {item}");
    }
    // An agent's age is in its row, in the mark's place on hover; its tooltip has it too.
    assert!(help("ag-t2").contains("in this state"), "{}", help("ag-t2"));
    assert!(s.has("space-new") && s.has("agents-sort") && s.has("machine-vps-add"), "the section actions are there, revealed on hover");
    assert_eq!(s.key("space-new")["role"], "button");
    // The room's `+` and the sort show on hover, hidden at rest.
    assert!(s.within("spaces-head").iter().any(|e| e["key"] == "space-new" && e["opacity"].as_f64().unwrap_or(1.0) < 0.05) || s.key("space-new")["opacity"].as_f64().unwrap_or(1.0) < 0.05 || s.within("spaces-head").iter().any(|e| e["opacity"].as_f64().is_some_and(|o| o < 0.05)));
    let hovered = shot("sidebar", "dark", SIZE, &json!([{ "t": 0.3, "type": "move", "key": "spaces-head" }]), 1.0);
    assert!(hovered.within("spaces-head").iter().all(|e| e["opacity"].as_f64().unwrap_or(1.0) > 0.95), "hovering the head shows its action");
}

#[test]
fn the_chip_of_a_change_is_the_rows_action_on_hover_and_still_opens_the_change() {
    let at_rest = plain("change-chips", "dark", SIZE);
    let chip = at_rest.key("change-chip-sp2");
    assert!(at_rest.rect("change-chip-sp2")[2] <= 20.0 && chip["label"].as_str().is_some_and(|l| l.starts_with("Open changes")));
    let pressed = shot("change-chips", "dark", SIZE, &json!([{ "t": 0.3, "type": "tap", "key": "change-chip-sp2" }]), 2.0);
    assert!(pressed.has("t-rundr:changes"), "the chip opens the space's Changes view: its tab is in the strip");
}

#[test]
fn a_space_row_is_dragged_to_a_new_place_in_its_list_and_the_list_is_the_models_order() {
    let before = plain("avatars", "dark", SIZE);
    assert!(before.rect("space-sp2")[1] < before.rect("space-sp3")[1]);
    // The second row dragged under the fourth (about 56 pt): a line shows where it lands, and it lands there.
    let dragging = shot("avatars", "dark", SIZE, &json!([{ "t": 0.2, "type": "drag", "key": "space-sp2", "dx": 0, "dy": 70, "dur": 1.0 }]), 1.0);
    assert!(dragging.has("drag-row-line") && dragging.has("drag-lifted-space"), "a line between two rows, and the row lifted");
    let dropped = shot("avatars", "dark", SIZE, &json!([{ "t": 0.2, "type": "drag", "key": "space-sp2", "dx": 0, "dy": 70, "dur": 1.0 }]), 3.0);
    let y = |k: &str| dropped.rect(k)[1];
    assert!(y("space-sp3") < y("space-sp2") && y("space-sp2") < y("space-sp5"), "the second space now sits after the third and the fourth: {} {} {}", y("space-sp3"), y("space-sp2"), y("space-sp5"));
    assert!(!dropped.has("drag-row-line"), "and the drag draws nothing once it is over");
}

// ---- the titlebar ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_titlebar_ends_in_two_28_pt_icon_buttons_named_by_their_tooltips_and_the_controls_sit_on_the_28_grid() {
    let s = plain("sidebar", SIZE_THEME, SIZE);
    for key in ["titlebar-changes", "titlebar-files", "new-tab", "sidebar-toggle"] {
        let r = s.rect(key);
        assert_eq!((r[2], r[3]), (28.0, 28.0), "{key} is 28 x 28: {r:?}");
        assert_eq!(r[1], 8.0, "{key} sits 8 pt from the top of the 44 pt titlebar");
    }
    assert!(!s.within("titlebar-changes").iter().any(|e| e["text"].as_str().is_some_and(|t| !t.is_empty())), "no words in the Changes button");
    assert!(s.key("titlebar-changes")["help"].as_str().unwrap().starts_with("Open changes"), "its tooltip names it and says its key");
    assert!(s.key("titlebar-files")["help"].as_str().unwrap().starts_with("Open files"));
    let end = s.rect("titlebar-files");
    assert_eq!(end[0] + end[2], 1280.0 - 8.0, "8 pt to the window's edge");
}

const SIZE_THEME: &str = "dark";

// ---- the empty cards ------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_empty_window_and_a_new_tab_are_composed_cards_that_sit_high_with_a_launcher_per_command_that_exists() {
    for (scene, launchers) in [("empty", vec!["launch-space", "launch-machine", "launch-automations"]), ("empty-tab", vec!["launch-terminal", "launch-changes", "launch-files", "launch-space", "launch-automations"])] {
        for theme in ["dark", "light"] {
            let s = plain(scene, theme, SIZE);
            let card = s.rect("empty-card");
            assert_eq!(s.key("empty-card")["radius"].as_f64(), Some(10.0), "{scene} {theme}: the raised card of every surface");
            let column = s.rect("empty");
            assert!(column[1] - card[1] >= 96.0 && column[1] - card[1] < card[3] / 2.0, "{scene} {theme}: the column starts high, 96 pt under the card's top and above its middle: {column:?} in {card:?}");
            assert!(s.has("empty-mark"), "{scene} {theme}: a faint mark");
            for key in &launchers {
                let l = s.rect(key);
                assert_eq!(l[3], 41.0, "{scene} {theme}: {key} is 41 high");
                assert!(l[2] <= 560.0 + 0.5, "{scene} {theme}: in a column of at most 560");
                assert_eq!(s.key(key)["radius"].as_f64(), Some(8.0));
            }
            let wrong = s.elements.iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("launch-"))).count();
            assert_eq!(wrong, launchers.len(), "{scene} {theme}: the launchers are these and no more");
            assert!(!s.elements.iter().any(|e| e["key"] == "empty-new-space"), "the filled button is gone: the launchers are the actions");
            // Nothing says it twice: the sidebar has no placeholder sentence.
            assert!(!s.elements.iter().any(|e| e["text"].as_str().is_some_and(|t| t.starts_with("No spaces yet") && s.words("sidebar").contains(t))), "{scene} {theme}: the empty sentence is not repeated in the sidebar");
        }
    }
}

#[test]
fn a_launcher_runs_its_command() {
    let files = shot("empty-tab", "dark", SIZE, &json!([{ "t": 0.3, "type": "tap", "key": "launch-files" }]), 2.0);
    assert!(files.has("t-rundr:files"), "Open files opens the Files pane: its tab is in the strip");
    let changes = shot("empty-tab", "dark", SIZE, &json!([{ "t": 0.3, "type": "tap", "key": "launch-changes" }]), 2.0);
    assert!(changes.has("t-rundr:changes"), "Open changes opens the Changes view: its tab is in the strip");
}
