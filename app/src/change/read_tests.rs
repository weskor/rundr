//! The Read layout's rules and its window side, in process: pages and the footer's one button, the thresholds, the question's text and what is done
//! with it (typed into the agent's terminal by the rule asking about lines has too, `ask_tests.rs`, else copied), the cursor's moves, the layout's choice and its memory, and
//! the dwell that counts an excerpt. What the page draws is read back from `--tree` in `app/tests/change.rs`.

use super::fixture;
use super::read::*;
use super::tests::{press, scene};
use super::walk::Arrival;
use super::{Mode, Panel};
use crate::requests::tell;
use crate::settings::{Settings, WalkLayout};
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::model::Step;

fn rich_steps() -> Vec<Step> {
    fixture::walkthrough_rich().steps
}

/// `change-read` (the fourth step of four, in the Read layout) with a window of its own.
fn read(name: &str) -> Rundr {
    scene(name, "change-read")
}

/// Terminal `address` runs Claude Code, as the core's listing says (a known agent program), and `pane` shows it.
fn agent(s: &mut Rundr, pane: &str, address: &str) {
    s.live.insert(address.to_owned(), serde_json::json!({ "title": address, "program": { "name": "Claude Code", "key": "claude", "icon": "claude", "tint": false, "shell": false, "agent": true } }));
    let term = rundr_term::Terminal::new(crate::theme::terminal_config(&s.settings, s.dark()));
    s.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
}

fn typed(s: &Rundr) -> Option<String> {
    s.tell.last("sp1").map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap())
}

fn toast_titles(s: &mut Rundr) -> Vec<(String, String)> {
    s.pump_toasts(&mut Tx::default());
    s.toasts.stack().entries().iter().map(|e| (e.options.title.clone(), e.options.body.clone())).collect()
}

// ---- the rules -----------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_footers_one_button_says_where_it_goes() {
    let steps = rich_steps();
    assert_eq!(next_of(0, &steps, true, false), Next::Step("Carry it in the header"), "the next step's title");
    assert_eq!(next_of(3, &steps, true, false), Next::Rest, "the last step of a walkthrough that has a rest");
    assert_eq!(next_of(3, &steps, false, false), Next::Finish, "the last page, where there is no rest");
    assert_eq!(next_of(3, &steps, true, true), Next::Finish, "the page of the rest is the last");
}

#[test]
fn the_notes_stand_to_the_right_from_1100_points_and_the_rail_folds_under_900() {
    assert!(!notes_right(0.0), "before the first layout: not wide");
    assert!(!notes_right(1099.5) && notes_right(1100.0) && notes_right(1324.0));
    assert!(!rail_folded(0.0), "before the first layout the rail is not folded");
    assert!(rail_folded(724.0) && rail_folded(899.5), "the usual 1000 pt window is 724 pt of card");
    assert!(!rail_folded(900.0) && !rail_folded(1004.0));
}

#[test]
fn a_question_is_one_line_of_plain_text_with_the_steps_number_title_and_place() {
    let reference = reference(4, "Two small follow-ups", "src/review/parse.rs:41");
    assert_eq!(reference, "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41)");
    assert_eq!(question_text(&reference, "Does anything else print a tilde in a patch?"), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Does anything else print a tilde in a patch?");
    // No question: it ends where the person goes on.
    assert_eq!(question_text(&reference, ""), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): ");
    assert_eq!(question_text(&reference, "  \u{1b}[31m "), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): ", "nothing left of a question that was only an escape");
    // What a model wrote is cleaned like everything that is typed: escapes, control characters, line breaks, invisible marks.
    let hostile = reference_of("evil\u{1b}[2J\u{7}\ntitle\u{202e}", "p\u{0}ath\n:1");
    assert!(!hostile.chars().any(|c| c.is_control()), "{hostile:?}");
    assert!(!hostile.contains('\u{202e}') && !hostile.contains("[2J"), "{hostile:?}");
    let asked = question_text(&hostile, "ask\r\nme\u{1b}]0;x\u{7} \u{200b}now");
    assert!(!asked.chars().any(|c| c.is_control()) && asked.ends_with("ask me now"), "{asked:?}");
    // One line of at most the feature's own length, cut with an ellipsis.
    let long = question_text(&reference, &"why ".repeat(200));
    assert!(long.chars().count() <= tell::MESSAGE_MAX && long.ends_with('\u{2026}'), "{}", long.chars().count());
    assert!(!long.contains('\n'));
    assert_eq!(place_text("a.rs", Some((3, 9))), "a.rs:3-9");
    assert_eq!(place_text("a.rs", Some((3, 3))), "a.rs:3");
    assert_eq!(place_text("a.rs", None), "a.rs");
}

fn reference_of(title: &str, place: &str) -> String {
    reference(2, title, place)
}

#[test]
fn the_cursor_moves_between_blocks_with_the_bracket_keys_and_inside_a_list_with_the_arrows_and_stops_at_the_ends() {
    let lists = Lists { lines: vec![2, 3], also: 2, questions: 2 };
    assert_eq!(lists.blocks(), [Stop::Excerpt(0), Stop::Excerpt(1), Stop::Also(0), Stop::Question(0)]);
    assert_eq!(block_step(&lists, None, true), Some(Stop::Excerpt(0)), "from the top: the first block");
    assert_eq!(block_step(&lists, Some(Stop::Excerpt(0)), true), Some(Stop::Excerpt(1)));
    assert_eq!(block_step(&lists, Some(Stop::Line(1, 2)), true), Some(Stop::Also(0)), "from inside a block, the next block");
    assert_eq!(block_step(&lists, Some(Stop::Also(1)), true), Some(Stop::Question(0)));
    assert_eq!(block_step(&lists, Some(Stop::Question(1)), true), Some(Stop::Question(0)), "the last block stays");
    assert_eq!(block_step(&lists, Some(Stop::Question(1)), false), Some(Stop::Also(0)));
    assert_eq!(block_step(&lists, Some(Stop::Excerpt(0)), false), Some(Stop::Excerpt(0)), "the first stays");
    // The arrows: down from the header into the lines, up from the first line back to it, never out of the list.
    assert_eq!(list_step(&lists, Some(Stop::Excerpt(1)), true), Some(Stop::Line(1, 0)));
    assert_eq!(list_step(&lists, Some(Stop::Line(1, 0)), true), Some(Stop::Line(1, 1)));
    assert_eq!(list_step(&lists, Some(Stop::Line(1, 2)), true), Some(Stop::Line(1, 2)), "the last line stays");
    assert_eq!(list_step(&lists, Some(Stop::Line(1, 0)), false), Some(Stop::Excerpt(1)));
    assert_eq!(list_step(&lists, Some(Stop::Also(0)), false), Some(Stop::Also(0)));
    assert_eq!(list_step(&lists, Some(Stop::Also(0)), true), Some(Stop::Also(1)));
    assert_eq!(list_step(&lists, Some(Stop::Question(1)), true), Some(Stop::Question(1)));
    assert_eq!(list_step(&lists, Some(Stop::Question(1)), false), Some(Stop::Question(0)));
    assert_eq!(block_step(&Lists::default(), None, true), None, "a page with nothing to focus");
}

#[test]
fn an_excerpt_is_in_view_when_half_of_it_or_half_the_viewport_is_there() {
    let view = [0.0, 100.0, 800.0, 600.0];
    assert!(in_view([0.0, 200.0, 700.0, 120.0], view), "whole");
    assert!(in_view([0.0, 40.0, 700.0, 120.0], view), "the lower 60 of 120 points: half");
    assert!(!in_view([0.0, 39.0, 700.0, 120.0], view), "a point more of it above the viewport is not enough");
    assert!(!in_view([0.0, 690.0, 700.0, 120.0], view), "its top ten points");
    assert!(in_view([0.0, -500.0, 700.0, 1400.0], view), "taller than the viewport: half of the viewport is what counts");
    assert!(!in_view([0.0, 200.0, 700.0, 0.0], view) && !in_view([0.0, 200.0, 700.0, 50.0], [0.0; 4]), "nothing drawn, nothing read");
}

#[test]
fn notes_are_lettered_in_one_sequence_over_the_steps_excerpts_and_a_line_lights_its_letter() {
    let step = &rich_steps()[3];
    let letters: Vec<(char, usize, u32)> = step.lettered_notes().into_iter().map(|(c, at, n)| (c, at, n.line)).collect();
    assert_eq!(letters, [('A', 0, 1), ('B', 1, 1), ('C', 1, 2)], "A on the first excerpt, B and C on the second: one sequence for the step");
    assert_eq!(letter_of(step, Stop::Line(1, 2)), Some('C'));
    assert_eq!(letter_of(step, Stop::Line(0, 1)), Some('A'));
    assert_eq!(letter_of(step, Stop::Line(0, 0)), None, "a line with no note lights none");
    assert_eq!(letter_of(step, Stop::Excerpt(1)), None);
}

// ---- the layout's choice ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_layout_is_read_by_default_and_a_file_that_says_play_keeps_it_and_so_does_the_map() {
    assert_eq!(Settings::default().walk_layout, WalkLayout::Read);
    assert!(!Settings::default().walk_map, "the map is folded until it is opened");
    assert_eq!(Settings::parse("{}").unwrap().walk_layout, WalkLayout::Read, "a file from before the setting existed");
    for (layout, word) in [(WalkLayout::Read, "read"), (WalkLayout::Play, "play")] {
        assert_eq!(Settings::parse(&format!(r#"{{"walk_layout": "{word}"}}"#)).unwrap().walk_layout, layout);
        let s = Settings { walk_layout: layout, walk_map: true, ..Default::default() };
        assert!(s.text().contains(&format!(r#""walk_layout": "{word}""#)) && s.text().contains(r#""walk_map": true"#), "{}", s.text());
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
    }
    assert!(Settings::parse(r#"{"walk_layout": "scroll"}"#).is_err());
    assert_eq!(WalkLayout::ALL.map(WalkLayout::label), ["Read", "Play"]);
}

#[test]
fn space_p_switches_to_play_and_back_at_the_same_step_and_the_choice_is_written_to_settings_json() {
    let mut s = read("read-v");
    assert!(s.walk_is_read());
    let mut tx = Tx::default();
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert_eq!(s.settings.walk_layout, WalkLayout::Play);
    assert_eq!((s.changes["sp1"].mode, s.changes["sp1"].walk.step), (Mode::Walkthrough, 3), "still Walkthrough mode, on the same step");
    let saved = Settings::load(&crate::settings::file("settings.json")).unwrap();
    assert_eq!(saved.walk_layout, WalkLayout::Play, "remembered");
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert_eq!((s.settings.walk_layout, s.changes["sp1"].walk.step), (WalkLayout::Read, 3));
    assert_eq!(Settings::load(&crate::settings::file("settings.json")).unwrap().walk_layout, WalkLayout::Read);
    // `v` is split view in Review and nothing in Walkthrough mode: it is never the layout's key.
    assert!(!press(&mut s, "v", &mut tx) && s.settings.walk_layout == WalkLayout::Read);
    // `space p` is the layout's key in Walkthrough mode only: in Review it is swallowed and does nothing.
    s.change_mode(Mode::Review, &mut tx);
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx) && s.settings.walk_layout == WalkLayout::Read);
    // The palette's commands name the layouts, and `space m` is the map.
    s.change_mode(Mode::Walkthrough, &mut tx);
    s.run("change.walk", serde_json::json!({ "to": "layout-play" }), &mut tx);
    assert_eq!(s.settings.walk_layout, WalkLayout::Play);
    s.run("change.walk", serde_json::json!({ "to": "layout-read" }), &mut tx);
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "m", &mut tx) && s.settings.walk_map, "space m opens the map");
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "m", &mut tx) && !s.settings.walk_map);
    // `d` is not the map any more: it starts `d d`, which deletes a note.
    assert!(press(&mut s, "d", &mut tx) && !press(&mut s, "x", &mut tx) && !s.settings.walk_map);
}

// ---- pages by key --------------------------------------------------------------------------------------------------------------------------

#[test]
fn l_and_h_turn_the_page_n_does_not_the_last_page_is_the_rest_and_finish_review_opens_the_summary_in_review() {
    let mut s = read("read-pages");
    let mut tx = Tx::default();
    let at = |s: &Rundr| (s.changes["sp1"].walk.step, s.changes["sp1"].walk.closing);
    assert_eq!(at(&s), (3, false));
    assert!(press(&mut s, "h", &mut tx));
    assert_eq!(at(&s), (2, false));
    assert!(press(&mut s, "n", &mut tx));
    assert_eq!(at(&s), (2, false), "n is the next match in Review: the page has no search, so it is not the next page");
    assert!(press(&mut s, "l", &mut tx));
    assert_eq!(at(&s), (3, false));
    assert!(press(&mut s, "h", &mut tx));
    assert_eq!(at(&s), (2, false));
    assert!(press(&mut s, "l", &mut tx));
    assert!(press(&mut s, "l", &mut tx));
    assert_eq!(at(&s), (3, true), "after the last step: the page of the rest (this walkthrough has one)");
    assert!(press(&mut s, "l", &mut tx));
    assert_eq!(at(&s), (3, true), "there is no page after it");
    assert_eq!(s.changes["sp1"].mode, Mode::Walkthrough);
    // The footer's button on the last page.
    s.read_finish(&mut tx);
    let v = &s.changes["sp1"];
    assert_eq!(v.mode, Mode::Review);
    assert!(matches!(v.panel, Panel::Summary { .. }), "the closing summary is open over Review");
}

// ---- the dwell ---------------------------------------------------------------------------------------------------------------------------------

/// Where the last frame would have drawn the page: the viewport, and which of the step's two excerpts are in it.
fn frame(v: &super::ChangeView, first: bool, second: bool) {
    v.read.frame.view.set([548.0, 154.0, 1044.0, 810.0]);
    v.read.frame.blocks[0].set([572.0, if first { 500.0 } else { 3000.0 }, 700.0, 200.0]);
    v.read.frame.blocks[1].set([572.0, if second { 500.0 } else { 3000.0 }, 700.0, 200.0]);
}

fn seen(v: &super::ChangeView, path: &str, hunk: usize, line: usize) -> bool {
    let f = v.diff.file_index(path).unwrap();
    v.line_seen(f, hunk, line)
}

#[test]
fn an_excerpt_counts_after_it_stays_in_view_for_the_dwell_and_only_for_a_manual_arrival() {
    let mut s = read("read-dwell");
    let v = s.changes.get_mut("sp1").unwrap();
    let dwell = 1.5;
    // The step the view opened on (an initial arrival): nothing counts however long it is in view.
    frame(v, true, true);
    assert!(!v.read_watch(true, 10.0, dwell) && !v.read_watch(true, 30.0, dwell));
    assert!(!seen(v, fixture::PARSE, 1, 4));
    // Reached by hand: the first excerpt only, once it has stayed for the dwell.
    v.walk.goto(3, Arrival::Manual, 40.0);
    frame(v, true, false);
    assert!(!v.read_watch(true, 40.0, dwell) && !v.read_watch(true, 41.4, dwell), "not before the dwell");
    assert_eq!(v.read_next_due(dwell), Some(41.5), "the poll is woken when it is due");
    assert!(v.read_watch(true, 41.5, dwell), "the first excerpt is read");
    assert!(seen(v, fixture::PARSE, 1, 3) && seen(v, fixture::PARSE, 1, 4), "its changed lines");
    assert!(!seen(v, fixture::FOLD, 0, 3), "and not the second excerpt's");
    assert_ne!(v.check_of(3), super::steps::Check::Done, "the rail's check waits for every excerpt of the step");
    // Scrolling past the second one faster than the dwell marks nothing...
    frame(v, true, true);
    assert!(!v.read_watch(true, 42.0, dwell));
    frame(v, true, false);
    assert!(!v.read_watch(true, 43.0, dwell));
    frame(v, true, true);
    assert!(!v.read_watch(true, 43.2, dwell) && !v.read_watch(true, 44.6, dwell), "it came back: the time starts again");
    assert!(!seen(v, fixture::FOLD, 0, 3));
    // ... a window that is not active stops the clock, and a stay of the dwell does count.
    assert!(!v.read_watch(false, 45.0, dwell));
    assert!(!v.read_watch(true, 45.5, dwell));
    assert!(v.read_watch(true, 47.0, dwell));
    assert!(seen(v, fixture::FOLD, 0, 3) && seen(v, fixture::FOLD, 0, 5));
    assert_eq!(v.check_of(3), super::steps::Check::Done, "every excerpt is covered: the step is checked");
}

#[test]
fn a_page_the_player_moved_to_by_itself_counts_nothing_and_neither_does_the_page_of_the_rest() {
    let mut s = read("read-dwell-auto");
    let v = s.changes.get_mut("sp1").unwrap();
    v.walk.goto(3, Arrival::Auto, 0.0);
    frame(v, true, true);
    assert!(!v.read_watch(true, 5.0, 1.5) && !v.read_watch(true, 50.0, 1.5));
    assert!(!seen(v, fixture::PARSE, 1, 4));
    v.walk.goto(3, Arrival::Manual, 60.0);
    v.walk.close();
    assert!(!v.read_watch(true, 61.0, 1.5) && !v.read_watch(true, 80.0, 1.5), "the rest is not a step");
}

#[test]
fn the_poll_marks_a_manual_pages_excerpt_in_read_and_the_whole_step_only_in_play() {
    let mut s = read("read-poll");
    let mut tx = Tx::default();
    assert!(press(&mut s, "h", &mut tx));
    assert!(press(&mut s, "l", &mut tx), "back to the fourth step by hand");
    let v = s.changes.get_mut("sp1").unwrap();
    frame(v, true, false);
    // Read: the step's own dwell does not run; the excerpt's does.
    let dwell = super::walk::dwell_secs();
    v.walk_tick(true, true, 100.0, &mut tx);
    v.walk_tick(true, true, 100.0 + dwell + 0.1, &mut tx);
    assert!(seen(v, fixture::PARSE, 1, 4) && !seen(v, fixture::FOLD, 0, 3), "only what was in view");
    // Play: the step's whole page counts once it has been shown for the dwell.
    let mut s = read("read-poll-play");
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert!(press(&mut s, "h", &mut tx) && press(&mut s, "l", &mut tx));
    let v = s.changes.get_mut("sp1").unwrap();
    v.walk_tick(false, true, 100.0, &mut tx);
    v.walk_tick(false, true, 100.0 + dwell + 0.1, &mut tx);
    assert!(seen(v, fixture::PARSE, 1, 4) && seen(v, fixture::FOLD, 0, 3), "both excerpts, from one dwell on the step");
}

// ---- asking about a step -------------------------------------------------------------------------------------------------------------------

const QUESTION: &str = "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Does anything else print a tilde in a patch?";

#[test]
fn a_question_is_copied_with_a_toast_where_the_space_has_no_agent_and_typed_where_it_has_one_with_tell_the_agent_off() {
    let mut s = read("read-ask-copy");
    let mut tx = Tx::default();
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(toast_titles(&mut s).first().map(|t| t.0.as_str()), Some("No agent in this space \u{b7} question copied"));
    assert_eq!(typed(&s), None, "nothing was typed anywhere");
    // A terminal that is not an agent is none either.
    s.live.insert("t1".to_owned(), serde_json::json!({ "title": "t1", "program": { "name": "zsh", "key": "zsh", "shell": true, "agent": false } }));
    s.read_ask("sp1", Some(1), &mut tx);
    assert_eq!(typed(&s), None);
    // An agent, and the space does not tell it (the switch is off, as it is by default): the person's own press types the question all the same.
    agent(&mut s, "p1", "t1");
    assert!(!s.tell_setting("sp1").on);
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&s).as_deref(), Some(QUESTION), "Tell the agent is for the watcher's lines, not for this");
    assert!(!s.tell_setting("sp1").on, "and it was not turned on");
}

#[test]
fn a_question_is_typed_into_the_agents_terminal_with_no_enter_a_toast_that_shows_the_terminal_and_no_minute_between_two() {
    let mut s = read("read-ask-type");
    let mut tx = Tx::default();
    agent(&mut s, "p1", "t1");
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&s).as_deref(), Some(QUESTION), "plain text, the step's reference first, no Enter");
    assert!(!typed(&s).unwrap().bytes().any(|b| b < 0x20), "no control byte at all");
    s.pump_toasts(&mut Tx::default());
    let shown = s.toasts.stack().entries().iter().map(|e| e.options.clone()).collect::<Vec<_>>();
    assert_eq!((shown[0].title.as_str(), shown[0].show.as_deref()), ("Typed into Claude Code", Some("t1")), "the old \"Asked the agent\" is gone");
    // A second one at once is typed too: the watcher's one a minute is for the watcher's own lines.
    s.read_ask("sp1", Some(1), &mut tx);
    assert_eq!(typed(&s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Why are the two pushes not one?"), "the second question replaced the first, with no minute between");
    // The Enter rule: only with "Press Enter after it", and never after no question.
    let mut s = read("read-ask-enter");
    agent(&mut s, "p1", "t1");
    s.set_tell("sp1", None, Some(true));
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&s), Some(format!("{QUESTION}\r")));
    let mut s = read("read-ask-empty");
    agent(&mut s, "p1", "t1");
    s.set_tell("sp1", Some(true), Some(true));
    s.read_ask("sp1", None, &mut tx);
    assert_eq!(typed(&s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): "), "the button asks nothing: no Enter, whatever the setting says");
    // What the person typed in that terminal a moment ago is left alone: the question is copied and the toast says why.
    let mut s = read("read-ask-typing");
    agent(&mut s, "p1", "t1");
    s.tell.typed("p1", std::time::Instant::now());
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&s), None);
    assert_eq!(toast_titles(&mut s)[0].0, "You typed in the agent\u{2019}s terminal a moment ago. \u{b7} question copied");
}

#[test]
fn asking_never_starts_a_generation_and_a_press_on_a_question_is_the_same_path() {
    let mut s = read("read-ask-press");
    let mut tx = Tx::default();
    assert!(!s.changes["sp1"].generation.running());
    s.read_ask("sp1", Some(0), &mut tx);
    s.read_ask("sp1", None, &mut tx);
    assert!(!s.changes["sp1"].generation.running(), "no walkthrough is made by asking");
    // `Enter` on a question that has the cursor asks it.
    s.read_cursor_to(Stop::Question(1));
    s.read_activate("sp1", false, &mut tx);
    let toasts = toast_titles(&mut s);
    assert!(toasts.iter().any(|t| t.0 == "No agent in this space \u{b7} question copied"), "{toasts:?}");
    agent(&mut s, "p1", "t1");
    s.read_cursor_to(Stop::Question(1));
    s.read_activate("sp1", false, &mut tx);
    assert_eq!(typed(&s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Why are the two pushes not one?"), "a press on a question types it");
}

// ---- speaking ----------------------------------------------------------------------------------------------------------------------------------

struct Recorder(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

impl crate::speech::Engine for Recorder {
    fn speak(&mut self, _serial: u64, text: &str, _rate: f32, _voice: &str, _language: &str) {
        self.0.borrow_mut().push(format!("speak {}", text.split(' ').next().unwrap_or_default()));
    }
    fn pause(&mut self) {
        self.0.borrow_mut().push("pause".into());
    }
    fn resume(&mut self) {
        self.0.borrow_mut().push("resume".into());
    }
    fn stop(&mut self) {
        self.0.borrow_mut().push("stop".into());
    }
}

#[test]
fn p_speaks_the_page_where_a_voice_is_and_does_nothing_where_there_is_none_and_the_page_never_moves_on_by_itself() {
    let mut s = read("read-speak");
    let mut tx = Tx::default();
    // No voice (a scene, a test): `p` does nothing, and the footer has no hint for it.
    assert!(!s.speech.available());
    assert!(press(&mut s, "p", &mut tx));
    assert!(!s.changes["sp1"].walk.playing, "nothing plays where nothing can speak");
    // A voice: p speaks this page, again pauses it.
    let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    s.speech.install(Box::new(Recorder(said.clone())));
    s.changes.get_mut("sp1").unwrap().walk.goto(0, Arrival::Manual, 0.0);
    assert!(press(&mut s, "p", &mut tx));
    assert!(s.changes["sp1"].walk.playing);
    let first = rich_steps()[0].narration.split(' ').next().unwrap_or_default().to_owned();
    assert_eq!(said.borrow().last().cloned(), Some(format!("speak {first}")), "the step's narration, from its first word");
    assert!(press(&mut s, "p", &mut tx));
    assert!(!s.changes["sp1"].walk.playing);
    assert_eq!(said.borrow().last().map(String::as_str), Some("stop"), "before its first word is said, a pause is a stop (the feature's own plan)");
    // Spoken to its end, the page stays: Read has no auto-advance.
    assert!(press(&mut s, "p", &mut tx));
    let serial = 2;
    s.speech_event(serial, crate::speech::Event::Finished, &mut tx);
    let mut now = 10.0;
    for _ in 0..120 {
        now += 1.0 / 60.0;
        s.poll_change_at(now, &mut tx);
    }
    let walk = &s.changes["sp1"].walk;
    assert_eq!((walk.step, walk.playing), (0, false), "it stopped on the page it was reading");
}
