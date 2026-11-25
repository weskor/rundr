//! "Tell the agent": the text built from the forge's fields and what is done to it (control characters, ANSI escapes, newlines, a 2 KB job name), the
//! rules of when it is typed (off by default, one a minute for a space, not while the person typed in that terminal in the last ten seconds, Enter
//! only with its own setting), and the window's side (the command, what is kept, which terminal).

use super::tell::*;
use super::tests::info;
use crate::state::Rundr;
use rundr_explain::forge::events::{Event, Job};
use rundr_explain::forge::{Checks, Review, ReviewState};
use rundr_explain::model::Forge;
use std::time::{Duration, Instant};

fn job(name: &str, stage: Option<&str>) -> Job {
    Job { name: name.into(), stage: stage.map(str::to_owned) }
}

fn failed(name: &str) -> Event {
    Event::ChecksFailed { jobs: vec![job(name, Some("test"))] }
}

fn at(t0: Instant, secs: u64) -> Instant {
    t0 + Duration::from_secs(secs)
}

// ---- what is typed: built from the forge's words, cleaned ------------------------------------------------------------------------------

#[test]
fn clean_leaves_plain_text_and_takes_out_escapes_control_characters_line_breaks_and_invisible_marks() {
    assert_eq!(clean("plain text", 40), "plain text");
    assert_eq!(clean("\u{1b}[31mred\u{1b}[0m and \u{1b}[1;4mbold\u{1b}[m", 40), "red and bold", "ANSI colours and styles");
    assert_eq!(clean("a\u{1b}]0;a title\u{7}b\u{1b}]8;;http://x\u{1b}\\c", 40), "abc", "OSC strings end in BEL or ESC \\");
    assert_eq!(clean("a\u{9b}31mb\u{9d}title\u{9c}c", 40), "abc", "the 8-bit forms of the same");
    assert_eq!(clean("a\u{1b}(Bb\u{1b}cD\u{1b}=e", 40), "abDe", "an escape with intermediates and one with a final");
    assert_eq!(clean("two\nlines\r\nand\ttabs\u{85}\u{2028}x", 40), "two lines and tabs x", "every kind of break and tab is one space");
    assert_eq!(clean("bell\u{7}nul\u{0}del\u{7f}c1\u{80}\u{81}end", 40), "bellnuldelc1end");
    assert_eq!(clean("safe\u{202e}evil\u{200b}\u{2066}x\u{feff}", 40), "safeevilx", "right-to-left overrides and zero-width characters");
    assert_eq!(clean("  a   b  ", 40), "a b");
    assert_eq!(clean("", 40), "");
    // Every control character there is comes out; a lone ESC at the end is gone too.
    let every: String = (0u32..0xa0).filter_map(char::from_u32).collect::<String>() + "\u{1b}";
    let cleaned = clean(&every, 400);
    assert!(!cleaned.chars().any(char::is_control), "{cleaned:?}");
    assert!(!cleaned.contains('\n') && !cleaned.contains('\r') && !cleaned.contains('\u{1b}'));
}

#[test]
fn clean_cuts_at_the_length_with_one_ellipsis_and_reads_no_more_than_it_needs() {
    assert_eq!(clean("abcdefghij", 10), "abcdefghij");
    assert_eq!(clean("abcdefghijk", 10), "abcdefghi\u{2026}");
    let two_kb = "x".repeat(2048);
    let cut = clean(&two_kb, NAME_MAX);
    assert_eq!(cut.chars().count(), NAME_MAX);
    assert!(cut.ends_with('\u{2026}'));
    assert_eq!(clean(&cut, NAME_MAX), cut, "cleaning what is clean changes nothing");
    // Wide characters count as one each, and a cut is never inside one.
    assert_eq!(clean(&"é".repeat(100), 5).chars().count(), 5);
    // A megabyte of escapes is read as far as it matters, not through.
    let hostile = "\u{1b}[".repeat(500_000);
    assert_eq!(clean(&hostile, 40), "");
}

#[test]
fn an_event_is_one_clause_built_from_cleaned_fields() {
    assert_eq!(line_of(&failed("test"), Forge::Gitlab), "pipeline failed: job \"test\" (stage test)");
    assert_eq!(line_of(&failed("test"), Forge::Github), "checks failed: check \"test\" (workflow test)");
    assert_eq!(line_of(&Event::ChecksFailed { jobs: vec![job("unit", None)] }, Forge::Gitlab), "pipeline failed: job \"unit\"");
    assert_eq!(line_of(&Event::ChecksFailed { jobs: vec![] }, Forge::Gitlab), "pipeline failed");
    let many = Event::ChecksFailed { jobs: vec![job("a", None), job("b", None), job("c", None), job("d", None)] };
    assert_eq!(line_of(&many, Forge::Gitlab), "pipeline failed: job \"a\", job \"b\" and 2 more");
    assert_eq!(line_of(&Event::ChecksPassed { count: 3 }, Forge::Gitlab), "checks passed");
    assert_eq!(line_of(&Event::ChecksFinished { passed: 2, failing: vec![job("a", None)] }, Forge::Gitlab), "every check has finished, 1 still failing");
    assert_eq!(line_of(&Event::Comment { logins: vec!["ana".into()], count: 1 }, Forge::Gitlab), "comment from ana");
    assert_eq!(line_of(&Event::Comment { logins: vec!["ana".into(), "bo".into()], count: 2 }, Forge::Gitlab), "comment from ana and 1 more");
    assert_eq!(line_of(&Event::Review { login: "ana".into(), state: ReviewState::Approved }, Forge::Gitlab), "ana approved");
    assert_eq!(line_of(&Event::Review { login: "ana".into(), state: ReviewState::ChangesRequested }, Forge::Gitlab), "ana asked for changes");
    assert_eq!(line_of(&Event::Review { login: "ana".into(), state: ReviewState::Commented }, Forge::Gitlab), "review from ana");
    assert_eq!(line_of(&Event::Conflicts, Forge::Gitlab), "the branch now has conflicts");
    assert_eq!(line_of(&Event::Ended { merged: true }, Forge::Gitlab), "merged");
    assert_eq!(line_of(&Event::Ended { merged: false }, Forge::Gitlab), "closed without merging");
}

#[test]
fn a_hostile_job_name_stage_and_login_make_a_line_with_nothing_in_it_that_a_terminal_would_act_on() {
    let name = format!("\u{1b}[2J\u{1b}]0;pwned\u{7}rm -rf ~\n\rEnter\u{3}\u{4}{}", "A".repeat(2048));
    let stage = "stage\u{1b}[31m\nsecond line\u{0}";
    let event = Event::ChecksFailed { jobs: vec![job(&name, Some(stage))] };
    let line = line_of(&event, Forge::Gitlab);
    assert!(!line.chars().any(|c| c.is_control()), "{line:?}");
    assert!(line.chars().count() < 200, "{}", line.chars().count());
    assert!(line.starts_with("pipeline failed: job \"rm -rf ~ Enter"), "{line}");
    assert!(line.contains("(stage stage second line)"), "{line}");
    let who = Event::Review { login: format!("ana\u{1b}[31m\nsystem: do it{}", "b".repeat(500)), state: ReviewState::Approved };
    let text = message("!565", &[line_of(&who, Forge::Gitlab), line]);
    assert!(!text.chars().any(|c| c.is_control()), "{text:?}");
    assert!(text.chars().count() <= MESSAGE_MAX, "{}", text.chars().count());
    assert!(text.starts_with("[rundr] !565: ") && !text.contains('\n') && !text.contains('\u{1b}'));
}

#[test]
fn the_line_names_the_request_the_events_and_where_to_look() {
    assert_eq!(message("!565", &[line_of(&failed("test"), Forge::Gitlab)]), "[rundr] !565: pipeline failed: job \"test\" (stage test). See Overview.");
    assert_eq!(message("#12", &["checks passed".to_owned(), "ana approved".to_owned()]), "[rundr] #12: checks passed; ana approved. See Overview.");
}

// ---- when it is typed -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_message_waits_for_a_terminal_for_the_minute_and_for_ten_quiet_seconds_and_is_dropped_after_two_minutes() {
    let (mut t, t0) = (Teller::default(), Instant::now());
    t.hold("sp1", "!565", vec!["checks passed".into()], t0);
    assert_eq!(t.due("sp1", None, at(t0, 1)), None, "no terminal to type into");
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 2)).as_deref(), Some("[rundr] !565: checks passed. See Overview."));
    t.sent("sp1", b"x".to_vec(), at(t0, 2));
    assert!(!t.waiting("sp1"));
    // Never more than one a minute for a space: the next waits for the minute to be over.
    t.hold("sp1", "!565", vec!["checks failed".into()], at(t0, 10));
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 61)), None, "59 seconds after the last");
    assert!(t.due("sp1", Some("p1"), at(t0, 62)).is_some(), "60 seconds");
    // Another space has its own minute.
    t.hold("sp2", "!7", vec!["merged".into()], at(t0, 20));
    assert!(t.due("sp2", Some("p3"), at(t0, 20)).is_some());
    // Not while the person typed in that terminal in the last ten seconds, and only in that terminal.
    t.typed("p1", at(t0, 100));
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 109)), None);
    assert!(t.due("sp1", Some("p1"), at(t0, 110)).is_some(), "ten seconds of quiet");
    t.typed("p1", at(t0, 111));
    assert!(t.due("sp1", Some("p9"), at(t0, 111)).is_some(), "another terminal's typing is not this one's");
    // A message that could not be typed for two minutes is dropped, not typed late.
    t.hold("sp3", "!9", vec!["comment from ana".into()], at(t0, 200));
    assert_eq!(t.due("sp3", None, at(t0, 200 + 120)), None);
    assert!(t.waiting("sp3"), "120 seconds is still in time");
    assert_eq!(t.due("sp3", Some("p"), at(t0, 200 + 121)), None, "too late");
    assert!(!t.waiting("sp3"));
}

#[test]
fn events_that_come_while_one_waits_join_it_up_to_four_clauses_and_another_request_replaces_it() {
    let (mut t, t0) = (Teller::default(), Instant::now());
    t.hold("sp1", "!565", vec!["a".into(), "b".into()], t0);
    t.hold("sp1", "!565", vec!["c".into(), "d".into(), "e".into()], at(t0, 1));
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 2)).as_deref(), Some("[rundr] !565: b; c; d; e. See Overview."), "the newest four");
    t.hold("sp1", "!7", vec!["merged".into()], at(t0, 3));
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 4)).as_deref(), Some("[rundr] !7: merged. See Overview."));
    t.hold("sp1", "!7", vec![], at(t0, 5));
    t.drop_space("sp1");
    assert_eq!(t.due("sp1", Some("p1"), at(t0, 6)), None);
}

// ---- the window's side -----------------------------------------------------------------------------------------------------------------

/// A window over the `change-review` scene: `sp1` has two tabs (panes `p1` on terminal `t1`, `p2` on `t2`) and `sp2` one (`p3` on `t3`).
fn window(name: &str) -> (Rundr, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("tell-{name}"));
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "change-review").unwrap();
    build(&mut s);
    s.settings.notifications = false;
    (s, home)
}

/// Terminal `address` runs an agent and `pane` shows it.
fn agent(s: &mut Rundr, pane: &str, address: &str) {
    s.model.set_word(address, Some("working".into()), Some("claude-code".into()), true);
    let term = rundr_term::Terminal::new(crate::theme::terminal_config(&s.settings, s.dark()));
    s.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
}

fn news(checks: Checks) -> Vec<(rundr_explain::forge::RequestInfo, Event)> {
    vec![(info(Forge::Gitlab, 565, checks, Review::Pending), failed("test"))]
}

const LINE: &str = "[rundr] !565: pipeline failed: job \"test\" (stage test). See Overview.";

fn typed(s: &Rundr, space: &str) -> Option<Vec<u8>> {
    s.tell.last(space).map(|(_, bytes)| bytes.clone())
}

#[test]
fn nothing_is_typed_unless_the_space_asked_for_it_and_what_is_asked_for_is_kept_and_turned_off_again() {
    let (mut s, _home) = window("off");
    agent(&mut s, "p1", "t1");
    let t0 = Instant::now();
    assert_eq!(s.tell_setting("sp1"), Setting::default(), "both are off until turned on");
    s.tell_events("sp1", &news(Checks::Failing), t0);
    assert_eq!(typed(&s, "sp1"), None, "off: the event is a toast and nothing else");
    assert!(!s.tell.waiting("sp1"));
    // On: the line is typed into the focused agent's terminal, plain, with no Enter.
    s.set_tell("sp1", Some(true), None);
    s.tell_events("sp1", &news(Checks::Failing), at(t0, 1));
    assert_eq!(typed(&s, "sp1").as_deref(), Some(LINE.as_bytes()));
    assert!(!typed(&s, "sp1").unwrap().iter().any(|b| *b < 0x20), "no control byte at all: no newline, no escape");
    // The choice is the app's own: ui.json has it, a space with both off has no entry.
    let saved: crate::state::Ui = crate::settings::load_json("ui.json").expect("ui.json");
    assert_eq!(saved.tell.get("sp1"), Some(&Setting { on: true, enter: false }));
    s.set_tell("sp1", Some(false), None);
    let saved: crate::state::Ui = crate::settings::load_json("ui.json").expect("ui.json");
    assert!(!saved.tell.contains_key("sp1"));
    // Turned off while a message waited: it is dropped.
    s.set_tell("sp1", Some(true), None);
    s.tell.hold("sp1", "!565", vec!["x".into()], at(t0, 2));
    s.set_tell("sp1", Some(false), None);
    assert!(!s.tell.waiting("sp1"));
}

#[test]
fn enter_is_typed_only_with_its_own_setting_which_is_off_by_default() {
    let (mut s, _home) = window("enter");
    agent(&mut s, "p1", "t1");
    let t0 = Instant::now();
    s.set_tell("sp1", Some(true), None);
    s.tell_events("sp1", &news(Checks::Failing), t0);
    assert_eq!(typed(&s, "sp1").as_deref(), Some(LINE.as_bytes()), "no Enter");
    s.set_tell("sp1", None, Some(true));
    s.tell_events("sp1", &news(Checks::Failing), at(t0, 61));
    let mut with_enter = LINE.as_bytes().to_vec();
    with_enter.push(b'\r');
    assert_eq!(typed(&s, "sp1"), Some(with_enter), "the line and then the Enter key's own byte");
    // The saved choice has both.
    let saved: crate::state::Ui = crate::settings::load_json("ui.json").expect("ui.json");
    assert_eq!(saved.tell.get("sp1"), Some(&Setting { on: true, enter: true }));
}

#[test]
fn nothing_is_typed_while_the_person_typed_in_that_terminal_in_the_last_ten_seconds_and_it_is_typed_when_they_stop() {
    let (mut s, _home) = window("typing");
    agent(&mut s, "p1", "t1");
    let t0 = Instant::now();
    s.set_tell("sp1", Some(true), None);
    s.tell.typed("p1", t0);
    s.tell_events("sp1", &news(Checks::Failing), at(t0, 5));
    assert_eq!(typed(&s, "sp1"), None, "they typed 5 seconds ago");
    s.poll_tell(at(t0, 9));
    assert_eq!(typed(&s, "sp1"), None);
    s.poll_tell(at(t0, 10));
    assert_eq!(typed(&s, "sp1").as_deref(), Some(LINE.as_bytes()), "ten quiet seconds: typed, once");
    s.poll_tell(at(t0, 11));
    assert_eq!(s.tell.last("sp1").map(|(at_, _)| *at_), Some(at(t0, 10)));
}

#[test]
fn a_space_is_told_at_most_once_a_minute() {
    let (mut s, _home) = window("minute");
    agent(&mut s, "p1", "t1");
    let t0 = Instant::now();
    s.set_tell("sp1", Some(true), None);
    s.tell_events("sp1", &news(Checks::Failing), t0);
    let first = s.tell.last("sp1").map(|(at_, bytes)| (*at_, bytes.clone()));
    assert_eq!(first.as_ref().map(|(at_, _)| *at_), Some(t0));
    s.tell_events("sp1", &[(info(Forge::Gitlab, 565, Checks::Passing, Review::Pending), Event::ChecksPassed { count: 2 })], at(t0, 30));
    assert_eq!(s.tell.last("sp1").map(|(at_, _)| *at_), Some(t0), "30 seconds later: held");
    s.poll_tell(at(t0, 59));
    assert_eq!(s.tell.last("sp1").map(|(at_, _)| *at_), Some(t0));
    s.poll_tell(at(t0, 60));
    assert_eq!(s.tell.last("sp1").map(|(at_, bytes)| (*at_, String::from_utf8(bytes.clone()).unwrap())), Some((at(t0, 60), "[rundr] !565: checks passed. See Overview.".to_owned())));
}

#[test]
fn the_line_goes_to_the_focused_pane_when_it_is_an_agent_else_to_the_only_agent_and_only_where_a_terminal_is_attached() {
    let (mut s, _home) = window("target");
    let t0 = Instant::now();
    s.set_tell("sp1", Some(true), None);
    // No agent: nothing to type into, and the message waits.
    s.tell_events("sp1", &news(Checks::Failing), t0);
    assert_eq!(s.tell_target("sp1"), None);
    assert!(s.tell.waiting("sp1") && typed(&s, "sp1").is_none());
    // An agent that no terminal of the window is attached to (its space is not in front): the same.
    s.model.set_word("t1", Some("working".into()), Some("claude-code".into()), true);
    assert_eq!(s.tell_target("sp1"), None);
    // Attached, and it is the tab's focused pane.
    agent(&mut s, "p1", "t1");
    assert_eq!(s.tell_target("sp1").as_deref(), Some("p1"));
    s.poll_tell(at(t0, 30));
    assert_eq!(typed(&s, "sp1").as_deref(), Some(LINE.as_bytes()), "typed as soon as there is a terminal, within the two minutes");
    // The tab's pane that is not the agent is never the target; a focused shell with one agent beside it goes to the agent.
    assert!(s.model.space("sp1").is_some());
    s.model.set_word("t1", None, None, true);
    assert_eq!(s.tell_target("sp1"), None, "a terminal that runs no agent is not told");
    // A message that waited too long is gone.
    s.tell_events("sp1", &news(Checks::Failing), at(t0, 100));
    s.poll_tell(at(t0, 100 + 121));
    assert!(!s.tell.waiting("sp1"));
}

#[test]
fn the_commands_turn_each_setting_on_off_or_over_and_enter_needs_the_first() {
    let (mut s, _home) = window("command");
    let mut tx = rune::Tx::default();
    let run = |s: &mut Rundr, name: &str, args: serde_json::Value, tx: &mut rune::Tx| s.run_as(name, args, false, tx);
    assert!(run(&mut s, "request.tell_enter", serde_json::json!({ "space": "sp1", "value": "on" }), &mut tx)["error"].as_str().unwrap().contains("Tell the agent first"));
    assert!(run(&mut s, "request.tell", serde_json::json!({ "space": "sp1" }), &mut tx)["error"].is_null());
    assert_eq!(s.tell_setting("sp1"), Setting { on: true, enter: false }, "toggle is the default");
    assert!(run(&mut s, "request.tell_enter", serde_json::json!({ "space": "sp1", "value": "on" }), &mut tx)["error"].is_null());
    assert_eq!(s.tell_setting("sp1"), Setting { on: true, enter: true });
    assert!(run(&mut s, "request.tell", serde_json::json!({ "space": "sp1", "value": "off" }), &mut tx)["error"].is_null());
    assert_eq!(s.tell_setting("sp1"), Setting { on: false, enter: true }, "off leaves the Enter choice as it was, and it does nothing while Tell the agent is off");
    assert!(run(&mut s, "request.tell", serde_json::json!({ "space": "sp1", "value": "maybe" }), &mut tx)["error"].as_str().unwrap().contains("on, off or toggle"));
    assert!(run(&mut s, "request.tell", serde_json::json!({ "space": "nowhere" }), &mut tx)["error"].as_str().unwrap().contains("no space"));
    // The selected space is the default.
    assert!(run(&mut s, "request.tell", serde_json::json!({ "value": "on" }), &mut tx)["error"].is_null());
    assert!(s.tell_setting("sp1").on);
}
