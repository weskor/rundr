//! The scroller, the cue at a cut edge, the titlebar's selected tab and the progress rows, through the real binary headless: the numbers are OpenCode's
//! (`opencode-ui`'s `scrollbar.css` and `scroll-view.css`: an 8 pt strip beside content that overflows, a 4 pt pill 2 pt in from the edge, held 0.8 s after the last
//! scroll; `features/panels` `strip.rs`: a tab 28 high on `layer2`; `plugins/usage`: a label, the value at the right, a 4 pt bar). The pill, the fade and the tab's
//! fill are read back from the frame's pixels and the `--tree` dump's rects.

use serde_json::Value;

mod common;

struct Run {
    tree: Value,
    stderr: String,
    pixels: Option<(u32, u32, Vec<u8>)>,
}

const SCALE: usize = 2;

impl Run {
    /// The first element keyed `key` whose path passes through `within` (a key, or `/`-separated keys one inside the other).
    fn find(&self, within: &str, key: &str) -> Option<&Value> {
        self.tree["elements"].as_array()?.iter().find(|e| e["key"] == key && e["path"].as_str().is_some_and(|p| within.is_empty() || common::within(p, within)))
    }

    fn rect_in(&self, within: &str, key: &str) -> [f64; 4] {
        let e = self.find(within, key).unwrap_or_else(|| panic!("no element {key:?} in {within:?}"));
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        self.rect_in("", key)
    }

    /// The pill of the scroll area `area`: its thumb, in the thumb's slot on the track.
    fn thumb(&self, area: &str) -> [f64; 4] {
        self.rect_in(&format!("{area}/scroll-bar/thumb-slot"), "thumb")
    }

    fn has(&self, key: &str) -> bool {
        self.find("", key).is_some()
    }

    fn text_in(&self, within: &str, key: &str) -> String {
        self.find(within, key).and_then(|e| e["text"].as_str()).unwrap_or_default().to_owned()
    }

    fn pixel(&self, x: f64, y: f64) -> [i32; 3] {
        let (w, _, rgba) = self.pixels.as_ref().expect("a run with a snapshot");
        let at = ((y * SCALE as f64) as usize * *w as usize + (x * SCALE as f64) as usize) * 4;
        [rgba[at] as i32, rgba[at + 1] as i32, rgba[at + 2] as i32]
    }

    fn after(&self, label: &str) -> u32 {
        let at = self.stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{}", self.stderr)) + label.len();
        self.stderr[at..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?}"))
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap()
}

fn render(scene: &str, theme: &str, script: &str, at: f64, snap: bool) -> Run {
    render_sized(scene, theme, script, at, snap, None)
}

/// [`render`] at a window size ("1000x330"; the harness's own size without one).
fn render_sized(scene: &str, theme: &str, script: &str, at: f64, snap: bool, size: Option<&str>) -> Run {
    let dir = common::tmp::Tmp::new(&format!("scrolls-{scene}"));
    let (tree, events, png) = (dir.join("tree.json"), dir.join("events.json"), dir.join("frame.png"));
    std::fs::write(&events, script).unwrap();
    let at = at.to_string();
    let mut extra: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &tree, &"--script", &events, &"--at", &at];
    if snap {
        extra.extend([&"--snap" as &dyn AsRef<std::ffi::OsStr>, &png]);
    }
    if let Some(size) = &size {
        extra.extend([&"--size" as &dyn AsRef<std::ffi::OsStr>, size]);
    }
    let stderr = common::run_with(scene, theme, &extra, &[]);
    let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let pixels = snap.then(|| common::read_png(&png));
    Run { tree, stderr, pixels }
}

fn at(scene: &str, script: &str, secs: f64) -> Run {
    render(scene, "dark", script, secs, false)
}

fn snapped(scene: &str, theme: &str, script: &str, secs: f64) -> Run {
    render(scene, theme, script, secs, true)
}

const NOTHING: &str = "[]";

/// A wheel over the Settings page, then the pointer away from it (left of it, over the rail) so only the scroll holds the pill up.
const SCROLL_SETTINGS_AND_LEAVE: &str = r#"[{"t": 0.5, "type": "wheel", "key": "settings-scroll", "dy": -200}, {"t": 0.6, "type": "move", "x": 100, "y": 500}]"#;

// ---- the strip and the pill --------------------------------------------------------------------------------------------------------------------

/// Every scrolling surface of the window has `scrollbar.css`'s strip and pill: the track is 8 wide at the viewport's end edge, the pill in it is 4 wide and 2 in from
/// the edge, and at least 28 long (a 32 pt thumb less its 2 pt clear border at each end). The scenes are the surfaces: the sidebar's two lists, the palette, the
/// keys help (a dialog's body), the Settings page, a Read page, a diff, a file, a table and a pasted text.
#[test]
fn every_scrolling_surface_has_an_eight_point_strip_with_a_four_point_pill_two_points_in() {
    let surfaces = [
        ("sidebar", "spaces-list"),
        ("agents-long", "agents-list"),
        ("palette", "palette-list"),
        ("help", "dialog-body"),
        ("settings", "settings-scroll"),
        ("next-overview", "overview-scroll"),
        ("next-read", "read-scroll-3"),
        ("next-review", "scroll"),
        ("change-review", "scroll"),
        ("change-overview", "overview-scroll"),
        ("files-code", "files-code-1-scroll"),
        ("files-csv", "files-scroll-1"),
        ("files-markdown", "files-scroll-1"),
        ("term-paste-long", "paste-preview"),
    ];
    for (scene, key) in surfaces {
        assert_strip(&at(scene, NOTHING, 2.0), scene, key);
    }
}

/// The strip and the pill of the scroll area keyed `key` in `run`: see [`every_scrolling_surface_has_an_eight_point_strip_with_a_four_point_pill_two_points_in`].
fn assert_strip(run: &Run, scene: &str, key: &str) {
    let area = format!("{key}-scroll-area");
    let view = run.rect(&area);
    let track = run.rect_in(&area, "scroll-bar");
    let thumb = run.thumb(&area);
    assert_eq!(track[2], 8.0, "{scene}: the strip is 8 wide: {track:?}");
    assert!((track[0] + track[2] - (view[0] + view[2])).abs() < 0.01, "{scene}: the strip is at the viewport's end edge: {track:?} in {view:?}");
    assert_eq!(thumb[2], 4.0, "{scene}: the pill is 4 wide: {thumb:?}");
    assert_eq!(thumb[0] - track[0], 2.0, "{scene}: and 2 in from the edge");
    assert!(thumb[3] >= 28.0, "{scene}: at least 28 long: {thumb:?}");
    assert!(thumb[3] < track[3], "{scene}: and shorter than its track, which is what it overflows by: {thumb:?} in {track:?}");
}

/// While the content overflows, 8 pt of the width are the bar's: the rows are laid out in the viewport's width less them, and a spacer holds the room. A box whose
/// content fits keeps the whole width, and has no spacer.
#[test]
fn the_gutter_is_eight_points_while_the_content_overflows_and_nothing_while_it_fits() {
    let long = at("agents-long", NOTHING, 2.0);
    let (view, rows) = (long.rect("agents-list"), long.rect("agents-list-rows"));
    assert_eq!(view[2] - rows[2], 8.0, "overflowing: the rows are 8 narrower: {rows:?} in {view:?}");
    assert_eq!(long.rect("agents-list-gutter")[2], 8.0);
    let none = at("agents-empty", NOTHING, 2.0);
    let (view, rows) = (none.rect("agents-list"), none.rect("agents-list-rows"));
    assert_eq!(view[2], rows[2], "fitting: the rows have the whole width: {rows:?} in {view:?}");
    assert!(!none.has("agents-list-gutter"), "and no gutter is held");
    assert_eq!(none.thumb("agents-list-scroll-area")[3], 0.0, "the pill has nothing to show where it fits");
}

/// The pill shows while the box scrolls and holds a moment after the last scroll, then it is gone: read from the frame's pixels in the strip, where nothing but the
/// pill is drawn. Nothing about it draws frames afterwards: what the window drew by 3 s is all it draws by 4 s.
#[test]
fn the_pill_shows_while_the_page_scrolls_holds_then_goes_and_the_window_draws_nothing_after() {
    let scrolled = snapped("settings", "dark", SCROLL_SETTINGS_AND_LEAVE, 0.9);
    let area = "settings-scroll-scroll-area";
    let thumb = scrolled.thumb(area);
    let (x, y) = (thumb[0] + thumb[2] / 2.0, thumb[1] + thumb[3] / 2.0);
    let track = scrolled.rect_in(area, "scroll-bar");
    // The strip below the pill: the page's ground.
    let ground = scrolled.pixel(x, track[1] + track[3] - 12.0);
    assert!(distance(scrolled.pixel(x, y), ground) >= 6, "the pill is drawn while the page has just scrolled: {:?} on {ground:?}", scrolled.pixel(x, y));
    let later = snapped("settings", "dark", SCROLL_SETTINGS_AND_LEAVE, 2.5);
    assert_eq!(later.thumb(area), thumb, "the page is where it was");
    assert!(distance(later.pixel(x, y), later.pixel(x, track[1] + track[3] - 12.0)) <= 1, "the hold has run out: the strip is the page's ground again: {:?}", later.pixel(x, y));
    let (soon, late) = (at("settings", SCROLL_SETTINGS_AND_LEAVE, 3.0), at("settings", SCROLL_SETTINGS_AND_LEAVE, 4.0));
    assert_eq!(soon.after("animating frames"), late.after("animating frames"), "still drawing after the hold: {}\n{}", soon.stderr, late.stderr);
}

/// Hovering a box shows the pill with no scroll at all, under the pointer's own hold.
#[test]
fn the_pointer_over_a_box_shows_its_pill() {
    let over = snapped("settings", "dark", r#"[{"t": 0.5, "type": "move", "x": 600, "y": 300}]"#, 1.0);
    let rest = snapped("settings", "dark", NOTHING, 1.0);
    let area = "settings-scroll-scroll-area";
    let thumb = over.thumb(area);
    let (x, y) = (thumb[0] + thumb[2] / 2.0, thumb[1] + thumb[3] / 2.0);
    assert!(distance(over.pixel(x, y), rest.pixel(x, y)) >= 6, "{:?} against {:?}", over.pixel(x, y), rest.pixel(x, y));
}

// ---- the cue -----------------------------------------------------------------------------------------------------------------------------------

/// Where content is cut under an edge the edge fades into the ground (`scroll_fade`, OpenCode's lists and dialogs): the Settings page at its top has more under
/// its bottom edge, so the last row of pixels of a card there is the page's ground, not the card's fill; a row 60 pt up is the card's.
#[test]
fn a_page_cut_at_its_bottom_fades_into_the_ground_and_is_whole_a_little_above() {
    for theme in ["dark", "light"] {
        let run = snapped("settings", theme, NOTHING, 2.0);
        let (view, card) = (run.rect("settings-scroll"), run.rect("appearance-theme-card"));
        let x = card[0] + 6.0;
        let ground = run.pixel(view[0] + 4.0, view[1] + view[3] / 2.0);
        let edge = run.pixel(x, view[1] + view[3] - 0.5);
        let above = run.pixel(x, view[1] + view[3] - 60.0);
        assert!(distance(above, ground) >= 4, "{theme}: the card is a step off the ground: {above:?} {ground:?}");
        assert!(distance(edge, ground) < distance(edge, above), "{theme}: the cut edge has faded toward the ground: edge {edge:?}, ground {ground:?}, card {above:?}");
    }
}

// ---- the titlebar's tabs ---------------------------------------------------------------------------------------------------------------------------

/// A tab is 28 high on 6 pt corners and the selected one is `layer2` (opaque) where the kit filled it with a translucent overlay; the others are clear. The titlebar
/// is the band it was (44) and a pane's header the 24 it was: no tab and no scroller took height from either.
#[test]
fn the_selected_tab_is_layer_two_the_others_are_clear_and_no_bar_got_taller() {
    for (theme, layer2) in [("dark", "#2e2e2eff"), ("light", "#f2f2f2ff")] {
        let run = at_theme("change-review", theme);
        let selected = run.find("t-rundr:changes", "pill").expect("the selected tab's pill");
        assert_eq!(selected["fill"], layer2, "{theme}: the selected tab is layer2");
        assert_eq!(selected["radius"].as_f64(), Some(6.0));
        assert_eq!(selected["rect"][3].as_f64(), Some(28.0), "a tab is 28 high");
        let clear = run.find("t-tab1", "pill").expect("another tab's pill");
        assert_eq!(clear["fill"], "#00000000", "{theme}: a tab that is not selected is clear");
        assert_eq!(run.rect("titlebar")[3], 44.0, "{theme}: the titlebar's band");
    }
    let pane = at("split", NOTHING, 2.0);
    assert_eq!((pane.rect("header-p1")[3], pane.rect("header-p2")[3]), (24.0, 24.0), "a pane's header is as it was");
}

fn at_theme(scene: &str, theme: &str) -> Run {
    render(scene, theme, NOTHING, 2.0, false)
}

// ---- the progress rows -------------------------------------------------------------------------------------------------------------------------------

/// OpenCode's usage row: the label in 13/530 at the left, the value at the right in 13/440 tabular, and under them a 4 pt bar of the share, on a rounded track.
fn assert_progress_row(run: &Run, row: &str, label: &str, value: &str, share: f64) {
    let r = run.rect(row);
    let label_el = run.find(row, "label").unwrap_or_else(|| panic!("{row}: no label"));
    assert_eq!(label_el["text"], label);
    let style = &label_el["textStyle"];
    assert_eq!((style["size"].as_f64(), style["weight"].as_f64()), (Some(13.0), Some(530.0)), "{row}: the label is 13/530");
    let figure = run.tree["elements"].as_array().unwrap().iter().find(|e| e["text"] == value && e["path"].as_str().is_some_and(|p| common::within(p, row))).unwrap_or_else(|| panic!("{row}: no value {value:?}"));
    let fr = figure["rect"].as_array().unwrap();
    assert!(fr[0].as_f64().unwrap() + fr[2].as_f64().unwrap() > r[0] + r[2] / 2.0, "{row}: the value is at the right: {fr:?} in {r:?}");
    assert_eq!(figure["textStyle"]["weight"].as_f64(), Some(440.0), "{row}: the value is 13/440");
    let bar = run.rect_in(row, "bar");
    assert_eq!(bar[3], 4.0, "{row}: the bar is 4 high");
    assert_eq!(run.find(row, "bar").unwrap()["radius"].as_f64(), Some(2.0), "{row}: on a rounded track");
    let fill = run.rect_in(row, "bar-fill");
    assert!((fill[2] - bar[2] * share).abs() < 0.6, "{row}: {share} of {bar:?} is full: {fill:?}");
    assert_eq!(fill[3], 4.0);
}

#[test]
fn the_summary_dialog_s_rows_are_progress_rows() {
    let run = at("next-summary", NOTHING, 2.0);
    assert_progress_row(&run, "summary-files", "Files viewed", "0 of 2", 0.0);
    assert_progress_row(&run, "summary-lines", "Changed lines seen", "5 of 10", 0.5);
    assert_progress_row(&run, "summary-hunks", "Hunks viewed", "1 of 3", 1.0 / 3.0);
    // The classic view's summary shows the same fractions the same way, and its By kind rows too.
    let classic = at("change-summary", NOTHING, 2.0);
    assert_progress_row(&classic, "summary-files", "Files viewed", "0 of 2", 0.0);
    assert_progress_row(&classic, "summary-lines", "Changed lines seen", "5 of 10", 0.5);
    assert_progress_row(&classic, "summary-kinds-grid-source", "Source", "5 of 10", 0.5);
    assert_progress_row(&classic, "summary-kinds-grid-total", "Total", "5 of 10", 0.5);
}

#[test]
fn by_kind_in_the_overview_and_the_steps_done_are_progress_rows_too() {
    let run = at("next-overview-kinds", NOTHING, 2.0);
    let total = run.find("overview-kinds-grid-total", "seen").expect("the total's value");
    let words = total["text"].as_str().unwrap();
    assert!(words.ends_with(" seen"), "{words}");
    let bar = run.rect_in("overview-kinds-grid-total", "bar");
    assert_eq!(bar[3], 4.0);
    assert!(run.has("overview-kinds-grid-source") && run.rect("overview-kinds-grid-source")[3] > 40.0, "a kind is a label over its bar");
    let steps = at("next-read-first", NOTHING, 2.0);
    assert_progress_row(&steps, "steps-progress", "Steps done", "0 of 4", 0.0);
}

// ---- the Settings page's lit row ---------------------------------------------------------------------------------------------------------------------

/// "Settings: Walkthrough layout" in the palette opens the page at the row: its section is shown, the page is scrolled until the row is in view, an accent wash is
/// behind it, and 2 s later the wash has faded away and nothing draws any more.
#[test]
fn reveal_page_scrolls_to_the_row_and_the_wash_fades_away() {
    // The typing takes a while; Enter comes when the query is whole.
    let script = r#"[{"t": 0.3, "type": "type", "text": "walkthrough layout"}, {"t": 1.5, "type": "key", "name": "Enter"}]"#;
    let lit = at("palette", script, 1.7);
    let (view, row) = (lit.rect("settings-scroll"), lit.rect("walk-layout"));
    assert!(row[1] >= view[1] - 0.5 && row[1] + row[3] <= view[1] + view[3] + 0.5, "the row is in view: {row:?} in {view:?}");
    let wash = lit.find("walk-layout-reveal", "search-reveal").expect("the wash is behind the row");
    assert!(wash["opacity"].as_f64().unwrap() > 0.0, "lit: {wash:?}");
    assert!(lit.find("change-layout-reveal", "search-reveal").is_none(), "only that row");
    // The pill of the page that scrolled to the row holds a while too, so the window is compared once that has run out as well.
    let (soon, late) = (at("palette", script, 6.0), at("palette", script, 7.0));
    assert!(soon.find("walk-layout-reveal", "search-reveal").is_none(), "the wash and its state are gone");
    assert_eq!(soon.after("animating frames"), late.after("animating frames"), "nothing draws after it: {}\n{}", soon.stderr, late.stderr);
}

// ---- the surfaces other lines added after the scroller ------------------------------------------------------------------------------------------------

/// "Search in files" (the results of the dialog are a `popover::List` like the palette's) and the preview of "Send notes to the agent" (a dialog body) have the strip and the
/// pill where their content is taller than the box. The window is made short enough that it is: 1000 by 330 for the results, 1000 by 300 for the preview.
#[test]
fn the_search_in_files_results_and_the_notes_to_the_agent_preview_have_the_strip_and_the_pill_when_they_overflow() {
    for (scene, key, size) in [("tools-find", "find-list", "1000x330"), ("tell-notes", "dialog-body", "1000x300"), ("next-tell-notes", "dialog-body", "1000x300")] {
        let run = render_sized(scene, "dark", NOTHING, 2.0, false, Some(size));
        assert_strip(&run, scene, key);
    }
    let run = render_sized("tools-find", "dark", NOTHING, 2.0, false, Some("1000x330"));
    assert_eq!(run.text_in("find-dialog", "find-status-text"), "6 matches in 5 files \u{b7} ripgrep", "the results the strip belongs to");
    // With two matches in, the results fit the dialog's list and have nothing for the pill to show.
    let fits = render_sized("tools-find-searching", "dark", NOTHING, 2.0, false, Some("1000x800"));
    assert_eq!(fits.thumb("find-list-scroll-area")[3], 0.0, "a list that fits has no pill");
}

/// Where the box is cut under an edge the edge fades into the surface: the preview's code block (`layer2`) runs under the body's bottom edge and the last row of its pixels
/// is nearer the dialog's own fill than the block's fill is; the lit result of the search runs under the list's bottom edge and its wash fades the same way. Whole a
/// little above, each is a step off the surface.
#[test]
fn the_cut_edge_of_the_preview_and_of_the_search_results_fades_into_the_dialog_in_both_themes() {
    for theme in ["dark", "light"] {
        // The block starts 32 below the body's top and the body is 108 high: the block is cut at the bottom. Its left padding holds no text.
        let run = render_sized("tell-notes", theme, NOTHING, 2.0, true, Some("1000x300"));
        let (view, block, dialog) = (run.rect("dialog-body-scroll-area"), run.rect("tell-text-block"), run.rect("tell-notes-dialog"));
        assert!(block[1] + block[3] > view[1] + view[3], "{theme}: the block runs under the body's edge: {block:?} in {view:?}");
        let x = block[0] + 4.0;
        let ground = run.pixel(dialog[0] + 8.0, view[1] + view[3] / 2.0);
        let (edge, above) = (run.pixel(x, view[1] + view[3] - 0.5), run.pixel(x, view[1] + view[3] - 40.0));
        assert!(distance(above, ground) >= 4, "{theme}: the block is a step off the dialog: {above:?} {ground:?}");
        assert!(distance(edge, ground) < distance(edge, above), "{theme}: the cut edge has faded toward the dialog: edge {edge:?}, dialog {ground:?}, block {above:?}");
        // 235 high leaves the list 70: the first match (lit) is 32 high and 20 of it show.
        let run = render_sized("tools-find", theme, NOTHING, 2.0, true, Some("1000x235"));
        let (view, lit, dialog) = (run.rect("find-list-scroll-area"), run.rect("find-row-1"), run.rect("find-dialog"));
        assert!(lit[1] < view[1] + view[3] && lit[1] + lit[3] > view[1] + view[3], "{theme}: the lit result runs under the list's edge: {lit:?} in {view:?}");
        let x = lit[0] + lit[2] - 20.0;
        let ground = run.pixel(dialog[0] + 4.0, view[1] + view[3] - 4.0);
        let (edge, above) = (run.pixel(x, view[1] + view[3] - 0.5), run.pixel(x, lit[1] + 4.0));
        assert!(distance(above, ground) >= 4, "{theme}: the lit result is a step off the dialog: {above:?} {ground:?}");
        assert!(distance(edge, ground) < distance(edge, above), "{theme}: the cut edge has faded: edge {edge:?}, dialog {ground:?}, lit {above:?}");
    }
}
