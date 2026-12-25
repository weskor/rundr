//! The Read layout's rules and its window side, in process: pages and the footer's one button, the thresholds, the question's text and what is done
//! with it (typed into the agent's terminal by the rule asking about lines has too, `ask_tests.rs`, else copied), the cursor's moves, the layout's choice and its memory, and
//! the dwell that counts an excerpt. What the page draws is read back from `--tree` in `app/tests/change.rs`.

use rundr_feature_walkthrough::traits::*;
use rundr_change::fixture;
use rundr_feature_walkthrough::read::*;
use crate::change::tests::scene;
use rundr_change::walk::Arrival;
use rundr_settings::{Settings, WalkLayout};
use crate::state::Rundr;
use rune::Tx;

/// `change-read` (the fourth step of four, in the Read layout) with a window of its own.
fn read(name: &str) -> Rundr {
    scene(name, "change-read")
}

/// Terminal `address` runs Claude Code, reported `idle` and shows an empty input line, as the core's listing says (a known agent program), and `pane` shows it.
fn agent(s: &mut Rundr, pane: &str, address: &str) {
    crate::requests::send_support::reporting(s, address, "Claude Code");
    crate::requests::send_support::show(s, pane, address, rundr_automations::scene_agent::SceneAgent::idle());
}

/// What was last typed for the space, as text, once the sends have settled.
fn typed(s: &mut Rundr) -> Option<String> {
    crate::requests::send_support::typed_text(s, "sp1")
}

fn toast_titles(s: &mut Rundr) -> Vec<(String, String)> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts().into_iter().map(|t| (t.title, t.body)).collect()
}

// ---- the rules -----------------------------------------------------------------------------------------------------------------------------

// ---- the layout's choice ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_layout_is_read_by_default_and_a_file_that_says_play_keeps_it_and_so_does_the_map() {
    assert_eq!(Settings::default().walk_layout, WalkLayout::Read);
    assert!(Settings::default().walk_map, "the map is open where the page has room");
    assert_eq!(Settings::parse("{}").unwrap().walk_layout, WalkLayout::Read, "a file from before the setting existed");
    for (layout, word) in [(WalkLayout::Read, "read"), (WalkLayout::Play, "play")] {
        assert_eq!(Settings::parse(&format!(r#"{{"walk_layout": "{word}"}}"#)).unwrap().walk_layout, layout);
        let s = Settings { walk_layout: layout, walk_map: false, ..Default::default() };
        assert!(s.text().contains(&format!(r#""walk_layout": "{word}""#)) && s.text().contains(r#""walk_map": false"#), "{}", s.text());
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
    }
    assert!(Settings::parse(r#"{"walk_layout": "scroll"}"#).is_err());
    assert_eq!(WalkLayout::ALL.map(WalkLayout::label), ["Read", "Play"]);
}

// ---- pages by key --------------------------------------------------------------------------------------------------------------------------

// ---- the dwell ---------------------------------------------------------------------------------------------------------------------------------

/// Where the last frame would have drawn the page: the viewport, and which of the step's two excerpts are in it.
fn frame(v: &crate::change::ChangeView, first: bool, second: bool) {
    v.views.walk.read.frame.view.set([548.0, 154.0, 1044.0, 810.0]);
    v.views.walk.read.frame.blocks[0].set([572.0, if first { 500.0 } else { 3000.0 }, 700.0, 200.0]);
    v.views.walk.read.frame.blocks[1].set([572.0, if second { 500.0 } else { 3000.0 }, 700.0, 200.0]);
}

fn seen(v: &crate::change::ChangeView, path: &str, hunk: usize, line: usize) -> bool {
    let f = v.body.diff.file_index(path).unwrap();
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
    v.lesson.walk.goto(3, Arrival::Manual, 40.0);
    frame(v, true, false);
    assert!(!v.read_watch(true, 40.0, dwell) && !v.read_watch(true, 41.4, dwell), "not before the dwell");
    assert_eq!(v.read_next_due(dwell), Some(41.5), "the poll is woken when it is due");
    assert!(v.read_watch(true, 41.5, dwell), "the first excerpt is read");
    assert!(seen(v, fixture::PARSE, 1, 3) && seen(v, fixture::PARSE, 1, 4), "its changed lines");
    assert!(!seen(v, fixture::FOLD, 0, 3), "and not the second excerpt's");
    assert_ne!(v.check_of(3), rundr_change::steps::Check::Done, "the rail's check waits for every excerpt of the step");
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
    assert_eq!(v.check_of(3), rundr_change::steps::Check::Done, "every excerpt is covered: the step is checked");
}

// ---- asking about a step -------------------------------------------------------------------------------------------------------------------

const QUESTION: &str = "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Does anything else print a tilde in a patch?";

#[test]
fn a_question_is_copied_with_a_toast_where_the_space_has_no_agent_and_typed_where_it_has_one() {
    let mut s = read("read-ask-copy");
    let mut tx = Tx::default();
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(toast_titles(&mut s).first().map(|t| t.0.as_str()), Some("No agent in this space \u{b7} question copied"));
    assert_eq!(typed(&mut s), None, "nothing was sent anywhere");
    // A terminal that is not an agent is none either.
    s.known.live.insert("t1".to_owned(), rundr_core::terminal::TerminalRecord { title: "t1".into(), program: rundr_core::programs::Program { name: "zsh".into(), key: "zsh".into(), shell: true, ..Default::default() }, ..Default::default() });
    s.read_ask("sp1", Some(1), &mut tx);
    assert_eq!(typed(&mut s), None);
    // An agent, and the space does not tell it (the switch is off, as it is by default): the person's own press types the question all the same.
    agent(&mut s, "p1", "t1");
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some(QUESTION), "Tell the agent is for the watcher's lines, not for this");
}

#[test]
fn a_question_is_sent_to_the_agents_terminal_as_one_plain_line_with_a_toast_that_shows_the_terminal_and_no_minute_between_two() {
    let mut s = read("read-ask-type");
    let mut tx = Tx::default();
    agent(&mut s, "p1", "t1");
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some(QUESTION), "plain text, the step's reference first");
    assert!(!typed(&mut s).unwrap().bytes().any(|b| b < 0x20), "no control byte at all");
    s.pump_toasts(&mut Tx::default());
    let shown = s.shown_toasts();
    assert_eq!((shown[0].title.as_str(), shown[0].show.as_deref()), ("Sent to Claude Code", Some("t1")), "the old \"Asked the agent\" is gone");
    // The person's own press is not held to the automations' minute: a second one at once goes too.
    s.read_ask("sp1", Some(1), &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Why are the two pushes not one?"), "no minute between two");
    // The button that asks nothing is only the start of a question.
    let mut s = read("read-ask-empty");
    agent(&mut s, "p1", "t1");
    s.read_ask("sp1", None, &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): "), "the button asks nothing yet");
    // An agent that is blocked on a question of its own: nothing is sent, the person is asked, and Copy instead keeps the text.
    let mut s = read("read-ask-blocked");
    agent(&mut s, "p1", "t1");
    s.known.live.get_mut("t1").expect("a record").status = Some("blocked".into());
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&mut s), None);
    assert!(matches!(s.sends.asked.as_ref().map(|a| a.why.cause), Some(rundr_automations::gate::Cause::Asks(_))));
    s.send_answer(rundr_automations::explicit::Answer::Cancel, &mut tx);
}

#[test]
fn asking_never_starts_a_generation_and_a_press_on_a_question_is_the_same_path() {
    let mut s = read("read-ask-press");
    let mut tx = Tx::default();
    assert!(!s.changes["sp1"].lesson.generation.running());
    s.read_ask("sp1", Some(0), &mut tx);
    s.read_ask("sp1", None, &mut tx);
    assert!(!s.changes["sp1"].lesson.generation.running(), "no walkthrough is made by asking");
    // `Enter` on a question that has the cursor asks it.
    s.read_cursor_to(Stop::Question(1));
    s.read_activate("sp1", false, &mut tx);
    let toasts = toast_titles(&mut s);
    assert!(toasts.iter().any(|t| t.0 == "No agent in this space \u{b7} question copied"), "{toasts:?}");
    agent(&mut s, "p1", "t1");
    s.read_cursor_to(Stop::Question(1));
    s.read_activate("sp1", false, &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Why are the two pushes not one?"), "a press on a question types it");
}

