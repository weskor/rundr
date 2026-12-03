//! Walkthrough in the `next` view: the rules it keeps from the classic view (what counts as read, the keys, the layouts' memory, the generation states'
//! actions), tested on the `next-read-*` and `next-walk-*` scenes, and what it draws (STUDY 4.5, 4.6, 4.10), read back from the elements of a frame at
//! the sizes the proof uses. A different drawing is where a rule of reading could silently stop holding, so the rules are asked again here.

use super::super::playback::WalkAct;
use super::super::read::Stop;
use super::super::steps::Check;
use super::super::tests::{press, runtime, scene};
use super::super::walk::{self, Arrival};
use super::super::{ChangeView, Mode, fixture};
use super::tests::{has, next, rect, settle, view};
use crate::settings::WalkLayout;
use crate::state::Rundr;
use rune::{Runtime, Tx};

fn seen(s: &Rundr) -> u32 {
    s.changes["sp1"].total().lines_seen
}

fn run_polls(s: &mut Rundr, from: f64, until: f64) {
    let mut now = from;
    while now < until {
        now += 1.0 / 60.0;
        s.poll_change_at(now, &mut Tx::default());
    }
}

/// Where the last frame would have drawn the page: the viewport, and which of the step's two excerpts are in it.
fn frame(v: &ChangeView, first: bool, second: bool) {
    v.read.frame.view.set([548.0, 154.0, 1044.0, 810.0]);
    v.read.frame.blocks[0].set([572.0, if first { 500.0 } else { 3000.0 }, 700.0, 200.0]);
    v.read.frame.blocks[1].set([572.0, if second { 500.0 } else { 3000.0 }, 700.0, 200.0]);
}

fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    let els = rt.elements();
    els.iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text.clone()).unwrap_or_default()
}

/// A window of `size` over the scene, laid out until the sizes the layout reports (the card's width) have come back to the view, as a few frames of the real
/// window do.
fn shown(name: &str, scene_name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = runtime(next(name, scene_name), size);
    for _ in 0..3 {
        frames(&mut rt, 6);
        settle(&mut rt.state);
        rt.invalidate();
    }
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

// ---- the rules the next view keeps ----------------------------------------------------------------------------------------------------------

#[test]
fn a_step_reached_by_hand_is_done_after_the_dwell_in_the_play_layout_and_the_list_checks_it_as_it_happens() {
    let mut s = next("nw-manual", "next-walk");
    let mut tx = Tx::default();
    let dwell = walk::dwell_secs();
    assert_eq!(view(&s).check_of(1), Check::Open);
    s.walk_act("sp1", WalkAct::Next, 10.0, &mut tx);
    assert_eq!((view(&s).walk.step, view(&s).walk.arrival), (1, Arrival::Manual));
    s.poll_change_at(10.0, &mut tx);
    s.poll_change_at(10.0 + dwell - 0.001, &mut tx);
    assert_eq!(seen(&s), 0, "just short of the dwell");
    assert!(s.poll_change_at(10.0 + dwell, &mut tx));
    assert_eq!(seen(&s), 2);
    assert_eq!(view(&s).check_of(1), Check::Done);
    let hunk = view(&s).steps()[1].hunk_id.clone();
    let entry = view(&s).cover.file().hunks[&hunk].clone();
    assert!(entry.via.walkthrough && !entry.via.review, "seen by the walkthrough, not by scrolling past: {entry:?}");
}

#[test]
fn the_first_step_the_mode_opened_on_and_a_step_the_player_moved_on_to_by_itself_count_nothing() {
    let mut s = next("nw-auto", "next-walk");
    let mut tx = Tx::default();
    for t in [0.0, 1.0, 5.0, 60.0] {
        s.poll_change_at(t, &mut tx);
    }
    assert_eq!((seen(&s), view(&s).walk.arrival), (0, Arrival::Initial));
    let steps = view(&s).steps().to_vec();
    s.changes.get_mut("sp1").unwrap().walk = walk::Walk::new(&steps, 6000.0);
    s.walk_act("sp1", WalkAct::Toggle, 100.0, &mut tx);
    run_polls(&mut s, 100.0, 101.4);
    assert_eq!((view(&s).walk.step, view(&s).walk.arrival), (1, Arrival::Auto), "moved on by itself");
    run_polls(&mut s, 101.4, 130.0);
    assert_eq!(seen(&s), 0, "an auto arrival counts for nothing");
}

#[test]
fn in_read_an_excerpt_counts_after_it_stays_in_view_for_the_dwell_and_only_for_a_manual_arrival() {
    let mut s = next("nw-read-dwell", "next-read");
    let mut tx = Tx::default();
    assert!(press(&mut s, "h", &mut tx) && press(&mut s, "l", &mut tx), "back to the fourth step by hand");
    let v = s.changes.get_mut("sp1").unwrap();
    frame(v, true, false);
    let dwell = walk::dwell_secs();
    v.walk_tick(true, true, 100.0, &mut tx);
    v.walk_tick(true, true, 100.0 + dwell + 0.1, &mut tx);
    let seen_at = |v: &ChangeView, path: &str, hunk: usize, line: usize| v.line_seen(v.diff.file_index(path).unwrap(), hunk, line);
    assert!(seen_at(v, fixture::PARSE, 1, 4) && !seen_at(v, fixture::FOLD, 0, 3), "only the excerpt that was in view");
    let mut s = next("nw-read-auto", "next-read");
    let v = s.changes.get_mut("sp1").unwrap();
    v.walk.goto(3, Arrival::Auto, 0.0);
    frame(v, true, true);
    assert!(!v.read_watch(true, 5.0, 1.5) && !v.read_watch(true, 50.0, 1.5), "an arrival the player made itself counts nothing");
}

#[test]
fn h_l_and_p_mean_the_same_in_both_layouts_of_next() {
    for scene_name in ["next-read-first", "next-walk"] {
        let mut s = next("nw-keys", scene_name);
        let mut tx = Tx::default();
        let start = view(&s).walk.step;
        assert!(press(&mut s, "l", &mut tx), "{scene_name}: l");
        assert_eq!(view(&s).walk.step, start + 1, "{scene_name}: l is the next step");
        assert!(press(&mut s, "h", &mut tx));
        assert_eq!(view(&s).walk.step, start, "{scene_name}: h is the previous");
        assert_eq!(view(&s).walk.arrival, Arrival::Manual);
    }
    let mut s = next("nw-p", "next-walk");
    let mut tx = Tx::default();
    assert!(press(&mut s, "p", &mut tx));
    assert!(view(&s).walk.playing, "p plays in Play");
    assert!(press(&mut s, "p", &mut tx));
    assert!(!view(&s).walk.playing, "and pauses");
}

#[test]
fn space_p_switches_read_and_play_space_m_opens_the_map_and_space_s_opens_the_steps_where_there_is_no_list() {
    let mut s = next("nw-space", "next-read-first");
    let mut tx = Tx::default();
    assert_eq!(s.settings.walk_layout, WalkLayout::Read);
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert_eq!(s.settings.walk_layout, WalkLayout::Play, "space p is the layout");
    assert!(!view(&s).rail.focus);
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "s", &mut tx));
    assert!(view(&s).rail.focus, "space s opens the steps' popover in Play, where the steps are always a menu");
    s.change_close_steps();
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert_eq!(s.settings.walk_layout, WalkLayout::Read);
    let before = s.settings.walk_map;
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "m", &mut tx));
    assert_ne!(s.settings.walk_map, before, "space m opens or folds the map");
}

#[test]
fn the_step_list_is_there_in_read_at_900_and_over_and_a_button_under_it_and_picking_a_step_arrives_by_hand() {
    let rt = shown("nw-list", "next-read-first", (1280.0, 800.0));
    assert!(has(&rt, "step-list") && !has(&rt, "step-rail-button"));
    let narrow = shown("nw-fold", "next-read-first", (900.0, 600.0));
    assert!(!has(&narrow, "step-list"), "under 900 the list folds");
    assert!(has(&narrow, "step-rail-button"), "into the Step n of m button");
    assert_eq!(text_of(&narrow, "step-count"), "Step 1 of 4");
    let mut s = next("nw-pick", "next-read-narrow");
    assert!(view(&s).rail.focus, "the scene has the popover open");
    s.change_steps_pick(2, &mut Tx::default());
    assert_eq!((view(&s).walk.step, view(&s).walk.arrival), (2, Arrival::Manual));
    assert!(!view(&s).rail.focus, "a pick closes it");
}

#[test]
fn the_rest_is_a_page_with_its_groups_and_previous_leaves_it() {
    let mut s = next("nw-rest", "next-read-first");
    s.walk_rest_page(&mut Tx::default());
    assert!(view(&s).walk.closing, "the rest is a page");
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, "rest-card-group-0") && has(&rt, "read-finish"), "its groups and Finish walkthrough");
    let mut s = rt.state;
    s.run("change.walk", serde_json::json!({ "to": "previous" }), &mut Tx::default());
    assert!(!view(&s).walk.closing, "previous leaves it for the last step");
}

#[test]
fn ask_about_a_step_copies_the_reference_where_there_is_no_agent_and_a_question_is_a_row() {
    let mut s = next("nw-ask", "next-read");
    s.read_ask("sp1", Some(0), &mut Tx::default());
    s.pump_toasts(&mut Tx::default());
    let titles = s.toast_titles();
    assert_eq!(titles.first().map(String::as_str), Some("No agent in this space \u{b7} question copied"));
    let rt = shown("nw-ask-rows", "next-read", (1280.0, 800.0));
    assert!(has(&rt, "read-question-0") && has(&rt, "read-ask"));
}

#[test]
fn the_cursor_moves_through_the_blocks_of_the_page_and_a_line_of_an_excerpt_is_a_row_the_page_scrolls_to() {
    let mut s = next("nw-cursor", "next-read");
    let mut tx = Tx::default();
    assert!(press(&mut s, "]", &mut tx) && press(&mut s, "c", &mut tx));
    assert_eq!(view(&s).read_cursor(), Some(Stop::Excerpt(0)), "]c goes to the first excerpt");
    s.read_cursor_to(Stop::Line(1, 0));
    settle(&mut s);
    let key = view(&s).next_stop_key(Stop::Line(1, 0));
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, &key), "{key} is a row of the page");
    assert!(view(&rt.state).next.ex.list[1].doc.mark().is_some(), "and the cursor's mark is on it");
}

#[test]
fn the_speed_menu_sets_the_speed_and_the_divider_share_is_kept_in_ui_json() {
    let mut s = next("nw-speed", "next-walk");
    s.next_set_speed(2, &mut Tx::default());
    assert_eq!(view(&s).walk.factor(), 1.5);
    s.ui.walk_split = Some(0.5);
    let text = serde_json::to_string(&s.ui).unwrap();
    assert!(text.contains("\"walk_split\":0.5"), "{text}");
    let back: crate::state::Ui = serde_json::from_str(&text).unwrap();
    assert_eq!(back.walk_split, Some(0.5), "read back by the next start");
    s.ui.walk_split = None;
    assert!(!serde_json::to_string(&s.ui).unwrap().contains("walk_split"), "the default is written as nothing");
}

#[test]
fn equals_minus_and_backslash_move_the_divider_and_give_it_back() {
    let mut s = next("nw-divider-keys", "next-walk");
    let mut tx = Tx::default();
    assert_eq!(s.ui.walk_split, None);
    assert!(press(&mut s, "=", &mut tx));
    assert!(s.ui.walk_split.unwrap() > super::play::SHARE, "= gives the code more");
    assert!(press(&mut s, "-", &mut tx) && press(&mut s, "-", &mut tx));
    assert!(s.ui.walk_split.unwrap() < super::play::SHARE);
    assert!(press(&mut s, "\\", &mut tx));
    assert_eq!(s.ui.walk_split, None, "\\ is auto");
}

// ---- Read: what the page draws ---------------------------------------------------------------------------------------------------------------

#[test]
fn read_at_1280_has_the_step_list_of_the_trees_chrome_and_a_page_no_wider_than_696() {
    let rt = shown("nw-read-1280", "next-read-first", (1280.0, 800.0));
    assert_eq!(rect(&rt, "step-list")[2], 240.0, "the list is the tree's width");
    assert_eq!(rect(&rt, "steps-head")[3], 48.0, "its header row is the bar's 48");
    let (first, second) = (rect(&rt, "step-0"), rect(&rt, "step-1"));
    assert_eq!(first[3], 28.0, "its rows are 28");
    assert_eq!(second[1] - first[1], 28.0, "with no gap between them");
    let page = rect(&rt, "read-page");
    assert!(page[2] <= 696.5, "the page is at most 696: {page:?}");
    let body = rect(&rt, "read-center");
    let (left, right) = (page[0] - body[0], body[0] + body[2] - (page[0] + page[2]));
    assert!((left - right).abs() <= 1.0, "centred in the room it has: {left} and {right}");
    assert!(!has(&rt, "note-letter"), "no gutter letters");
    assert!(!has(&rt, "read-notes-0"), "and no column of notes beside the excerpt");
}

#[test]
fn an_excerpt_is_an_inline_card_a_32_pt_header_over_24_pt_rows_with_its_caption_above_and_its_notes_under_their_lines() {
    let rt = shown("nw-card", "next-read", (1280.0, 800.0));
    let head = rect(&rt, "read-head-0");
    assert_eq!(head[3], 32.0, "the header is OpenCode's 32");
    let (card, caption) = (rect(&rt, "read-excerpt-0"), rect(&rt, "caption-0"));
    assert!(caption[1] + caption[3] <= card[1] + 0.5, "the caption is above the card, not inside it: {caption:?} {card:?}");
    let removed = rect(&rt, "df0.o41");
    assert_eq!(removed[3], 24.0, "a line is a 24 pt row");
    assert!(removed[1] >= head[1] + head[3], "under the header");
    let (note, line) = (rect(&rt, "remark-0-0"), rect(&rt, "df0.n41"));
    assert!(note[1] >= line[1] + 24.0 - 0.5, "the note is under its line (the row holds the line, then what hangs from it): {note:?} {line:?}");
    assert!(note[1] + note[3] <= line[1] + line[3] + 0.5, "and is part of that row");
    assert!(note[0] >= line[0] && note[0] + note[2] <= card[0] + card[2], "inside the card's width");
    assert!(has(&rt, "read-next"), "the one filled button after the last block");
}

#[test]
fn the_look_closely_callout_is_a_fill_and_the_map_is_a_collapsible_row() {
    let rt = shown("nw-look", "next-read-look", (1280.0, 800.0));
    assert!(rect(&rt, "read-look")[2] <= 696.5);
    assert_eq!(rect(&rt, "read-map-head")[3], 28.0, "the Map row is a 28 pt row like OpenCode's Edited 4 files");
    assert!(text_of(&rt, "read-map-words").starts_with("Map \u{b7} 6 nodes"));
    assert!(!has(&rt, "read-map-stage"), "folded");
    let open = shown("nw-map", "next-read-map", (1280.0, 800.0));
    assert!(has(&open, "read-map-stage"), "open: the diagram at the step's state");
}

#[test]
fn the_step_list_gives_its_progress_and_a_row_a_check_or_an_eye_and_the_rest_in_the_same_rows() {
    let rt = shown("nw-rows", "next-read-first", (1280.0, 800.0));
    let figure = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("figure") && e.path.contains("steps-progress")).and_then(|e| e.text);
    assert_eq!(figure.as_deref(), Some("0 of 4"), "the steps done are a progress row under the header");
    assert!(has(&rt, "look") && !has(&rt, "done"), "the eye of a step that asks for a close look; none is done");
    assert_eq!(rect(&rt, "rest-0")[3], 28.0, "a group of the rest is a 28 pt row");
    let (r, p) = (rect(&rt, "layout-read"), rect(&rt, "layout-play"));
    assert_eq!((r[2], r[3], p[2]), (40.0, 28.0, 40.0), "the Read | Play pair is 80x28");
}

// ---- Play: the two panes ---------------------------------------------------------------------------------------------------------------------

#[test]
fn play_is_two_panes_a_left_of_at_least_400_with_the_transport_capsule_and_a_right_with_its_own_header() {
    let rt = shown("nw-play-1280", "next-walk", (1280.0, 800.0));
    let (left, code) = (rect(&rt, "walk-left"), rect(&rt, "walk-code"));
    assert!(left[2] >= 400.0, "{left:?}");
    assert!(code[0] >= left[0] + left[2] - 0.5, "side by side");
    assert_eq!(text_of(&rt, "walk-code-title"), "Step 1 \u{b7} parse.rs");
    assert!(has(&rt, "walk-code-open"), "with Open in Review");
    let capsule = rect(&rt, "walk-transport");
    assert_eq!(capsule[3], 44.0);
    assert_eq!((capsule[0] - left[0], left[0] + left[2] - capsule[0] - capsule[2]), (12.0, 12.0), "12 from the pane's edges");
    let play = rect(&rt, "walk-play");
    assert_eq!((play[2], play[3]), (28.0, 28.0), "the play button is the one filled 28");
    assert_eq!(text_of(&rt, "speed-words"), "1x");
    assert!(text_of(&rt, "walk-time").starts_with("0:00 / "));
    let (menu, head) = (rect(&rt, "step-rail-button"), rect(&rt, "steps-head"));
    assert_eq!(head[3], 48.0, "the left pane's header is 48, the step list a menu in it");
    assert!(menu[1] >= head[1] && menu[1] + menu[3] <= head[1] + head[3]);
    assert_eq!(text_of(&rt, "step-count"), "Step 1 of 3");
    for i in 0..3 {
        assert!(has(&rt, &format!("scrub-{i}")), "a stretch of the scrub line for step {i}");
    }
}

#[test]
fn under_1000_the_panes_stack_and_both_stay_on_screen_at_1000_by_700() {
    let rt = shown("nw-play-1000", "next-walk", (1000.0, 700.0));
    let (left, code) = (rect(&rt, "walk-left"), rect(&rt, "walk-code"));
    assert!(code[1] >= left[1] + left[3] - 0.5, "the code is under the stage, the narration and the transport: {left:?} {code:?}");
    assert!(rect(&rt, "walk-stage")[3] >= 150.0, "the stage keeps at least 150");
    assert!(code[3] >= 140.0, "and the code at least 140: {code:?}");
    let card = rect(&rt, "change-card");
    assert!(code[1] + code[3] <= card[1] + card[3] + 0.5, "inside the card");
    assert!(rect(&rt, "walk-narration")[3] <= 3.0 * 22.4 + 24.5, "the narration is cut to three lines");
}

#[test]
fn the_narration_lights_a_word_and_the_code_pane_lights_the_lines_the_narration_has_reached() {
    let mut s = next("nw-mid", "next-walk-rich");
    let mut tx = Tx::default();
    assert!(view(&s).next.ex.lit.is_none(), "nothing is lit at rest");
    assert!(press(&mut s, "p", &mut tx));
    run_polls(&mut s, 0.0, 12.0);
    let v = view(&s);
    assert!(v.walk.word() > 0, "a word is lit");
    let run = v.next.ex.lit.expect("a run of lines is lit");
    assert!(v.next.ex.runs.contains(&run));
    let ex = &v.next.ex.list[run.ex];
    let sel = ex.doc.selection().expect("it is the doc's selection, washed as one");
    assert_eq!(sel.start.line, ex.at[run.from as usize].1);
    s.walk_act("sp1", WalkAct::Next, 40.0, &mut tx);
    s.walk_act("sp1", WalkAct::Previous, 40.0, &mut tx);
    settle(&mut s);
    assert!(view(&s).next.ex.lit.is_none(), "an arrival starts the step afresh");
}

#[test]
fn the_divider_between_the_panes_is_a_grab_strip_that_a_drag_moves_and_the_share_stays() {
    let mut rt = shown("nw-drag", "next-walk", (1280.0, 800.0));
    let (strip, before) = (rect(&rt, "walk-split"), rect(&rt, "walk-code"));
    assert_eq!(strip[2], 9.0);
    let (x, y) = (strip[0] + strip[2] / 2.0, strip[1] + 200.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x - 100.0, y);
    frames(&mut rt, 4);
    rt.pointer_up(x - 100.0, y);
    frames(&mut rt, 6);
    let after = rect(&rt, "walk-code");
    assert!(after[2] > before[2] + 90.0, "dragging left widens the code pane: {before:?} {after:?}");
    assert!(rt.state.ui.walk_split.is_some(), "the share is remembered");
}

// ---- the states ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn no_walkthrough_yet_offers_generate_as_its_one_filled_button_and_reading_the_diff() {
    let rt = shown("nw-none", "next-walk-none", (1280.0, 800.0));
    assert!(has(&rt, "change-generate") && has(&rt, "walk-read-diff"));
    assert_eq!(text_of(&rt, "state-title"), "No walkthrough yet");
    let mut s = rt.state;
    s.run("change.mode", serde_json::json!({ "mode": "review" }), &mut Tx::default());
    assert_eq!(view(&s).mode, Mode::Review, "the next action is Review");
}

#[test]
fn a_run_shows_its_phases_a_ring_a_writing_tab_and_a_faint_cancel_that_ends_it() {
    let rt = shown("nw-gen", "next-walk-generating", (1280.0, 800.0));
    assert!(has(&rt, "generate-phase-0") && has(&rt, "generate-phase-2"), "the phases appear as rows");
    assert!(has(&rt, "change-generate-cancel"), "Cancel");
    assert!(has(&rt, "change-busy"), "the ring in the header");
    assert!(!has(&rt, "change-generate"), "no button that starts another run");
    assert_eq!(super::states::tab(Some(view(&rt.state))), ("Writing\u{2026}", Some("3/5".to_owned())));
    let regen = shown("nw-regen", "next-walk-regenerating", (1280.0, 800.0));
    assert!(has(&regen, "step-0") && has(&regen, "change-generate-cancel"), "a walkthrough that is written again keeps its steps and the list's Cancel");
}

#[test]
fn a_failed_run_says_why_and_offers_try_again_and_choosing_a_model() {
    let rt = shown("nw-failed", "next-walk-failed", (1280.0, 800.0));
    assert!(has(&rt, "change-try-again") && has(&rt, "change-choose-model") && has(&rt, "walk-read-diff"));
    assert!(has(&rt, "generate-failure-reason"), "the reason, whole");
    assert!(!has(&rt, "change-generate"));
}

#[test]
fn a_summary_with_no_steps_says_why_and_offers_to_try_again() {
    let rt = shown("nw-summary", "next-walk-summary", (1280.0, 800.0));
    assert!(has(&rt, "reasons-title") && has(&rt, "change-generate"), "the reasons and Try again");
    assert!(has(&rt, "state-title"));
}

#[test]
fn a_stale_walkthrough_is_one_32_pt_row_at_the_top_of_the_step_list_and_no_chip_in_the_header() {
    let rt = shown("nw-stale", "next-walk-stale", (1280.0, 800.0));
    let (row, list) = (rect(&rt, "walk-stale"), rect(&rt, "step-scroll"));
    assert_eq!(row[3], 32.0);
    assert!(row[1] <= list[1] + 1.0, "the first row of the list: {row:?} {list:?}");
    assert!(has(&rt, "stale-regenerate"), "with Regenerate");
    assert!(!has(&rt, "change-stale"), "the header has no chip for it in Walkthrough");
}

#[test]
fn a_walkthrough_written_with_instructions_says_so_in_the_list_with_the_way_to_change_them() {
    let rt = shown("nw-instr", "next-walk-instructions", (1280.0, 800.0));
    assert!(has(&rt, "walk-written-with") && has(&rt, "walk-instructions"));
    assert_eq!(rect(&rt, "walk-written-with")[3], 28.0);
}

#[test]
fn a_regeneration_that_failed_leaves_one_row_that_says_the_walkthrough_was_kept() {
    use super::super::generate::Gen;
    use super::super::generate::machine::State;
    let mut s = next("nw-kept", "next-read");
    s.changes.get_mut("sp1").unwrap().generation = Gen { state: State::Kept { reasons: vec!["step s2: its excerpt is not lines 7 to 8 of hunk H2".to_owned()] } };
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, "walk-kept") && has(&rt, "walk-kept-dismiss"));
    assert_eq!(rect(&rt, "walk-kept")[3], 32.0);
}

// ---- nothing is generated by a key; the classic view is what it was --------------------------------------------------------------------------------

#[test]
fn no_key_starts_a_generation_in_either_layout() {
    for scene_name in ["next-read-first", "next-walk"] {
        let mut s = next("nw-nogen", scene_name);
        let mut tx = Tx::default();
        for key in ["g", "r", "R", "x", "G"] {
            press(&mut s, key, &mut tx);
        }
        assert!(!view(&s).generation.running(), "{scene_name}: no run started");
    }
}

#[test]
fn the_classic_view_still_draws_the_classic_player() {
    let mut rt = runtime(scene("nw-classic", "change-walk"), (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, "walk-transport-bar") && !has(&rt, "walk-left"), "classic keeps its single column with the transport bar");
}

// ---- jumping to Review and back; the menu's dialogs ----------------------------------------------------------------------------------------------

#[test]
fn an_excerpt_header_opens_it_in_review_where_back_to_the_step_and_w_come_back_to_the_same_step() {
    let mut rt = shown("nw-open", "next-read", (1280.0, 800.0));
    let head = rect(&rt, "read-head-1");
    let (x, y) = (head[0] + head[2] / 2.0, head[1] + head[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt, 6);
    settle(&mut rt.state);
    rt.invalidate();
    frames(&mut rt, 6);
    assert_eq!(view(&rt.state).mode, Mode::Review, "the press opened the excerpt in Review");
    assert_eq!(view(&rt.state).back, Some(super::super::Back::Step(3)));
    assert!(has(&rt, "step-back"), "the header says how to get back");
    let mut s = rt.state;
    assert!(press(&mut s, "w", &mut Tx::default()), "w goes back");
    assert_eq!((view(&s).mode, view(&s).walk.step), (Mode::Walkthrough, 3));
}

#[test]
fn the_more_menu_opens_the_models_and_the_instructions_dialogs_for_the_walkthrough() {
    let s = next("nw-menu", "next-walk-instructions");
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    super::tests::click(&mut rt, "change-menu");
    let els = rt.elements();
    let items: Vec<String> = els.iter().filter(|e| e.path.contains("popup-menu") && e.role.starts_with("menuitem")).filter_map(|e| e.label.clone()).collect();
    for want in ["Regenerate walkthrough\u{2026}", "Walkthrough model\u{2026}"] {
        assert!(items.iter().any(|i| i == want), "{want} is in the menu: {items:?}");
    }
    let mut s = rt.state;
    s.run("change.instructions", serde_json::json!({ "space": "sp1" }), &mut Tx::default());
    assert!(s.overlays.iter().any(|o| matches!(o, crate::state::Overlay::Instructions { .. })), "the instructions dialog opens");
}

#[test]
fn while_a_commit_is_the_source_walkthrough_says_it_covers_all_changes_and_offers_the_way_back() {
    let mut s = scene("nw-commit", "change-commits");
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
    let mut tx = Tx::default();
    assert_eq!(s.run_as("change.commit", serde_json::json!({ "to": "b2b2" }), false, &mut tx)["ok"], true);
    s.change_mode(Mode::Walkthrough, &mut tx);
    settle(&mut s);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert_eq!(text_of(&rt, "state-title"), "The walkthrough covers all changes");
    assert!(has(&rt, "commit-card-all"), "the one filled button goes back to All changes");
    assert!(has(&rt, "commit-step-0") || has(&rt, "commit-step-1"), "the steps that are about this commit's files are rows that go to them");
}
