//! The panes that are starting: what the shared document and the saved window make of a placeholder, the order of tabs, a closed pane's terminal, a late or doubled terminal, and that what is typed in a
//! pane reaches only the terminal that pane gets.

use crate::boot::Snapshot;
use rundr_core::layout::Axis;
use rundr_core::mirror::Document;
use rundr_core::model::{Model, Tab};
use crate::start::{self, Event, SLOW_AFTER};
use crate::starts::{Do, LABEL, Place, Spec, Starts, is_starting};
use serde_json::json;

fn window() -> Model {
    let mut m = Model::default();
    m.add_space("sp1", "work", "/work", Tab::new("tb1", "main", "p1", "t1"));
    m
}

fn spec(pane: &str, place: Place) -> Spec {
    Spec { pane: pane.into(), title: "zsh".into(), place, argv: Vec::new(), cwd: Some("/work".into()), labels: json!({ "herdr.space": "sp1" }), on: None, after: None }
}

fn new_tab(space: &str, tab: &str) -> Place {
    Place::Tab { space: space.into(), tab: tab.into(), tab_name: String::new() }
}

fn token_of(dos: &[Do]) -> String {
    dos.iter().find_map(|d| if let Do::Send { token, .. } = d { Some(token.clone()) } else { None }).expect("the request goes off")
}

fn tabs(m: &Model) -> Vec<String> {
    m.space("sp1").unwrap().tabs.iter().map(|t| t.id.clone()).collect()
}

// ---- the shared document and the saved window never see a pane without a terminal --------------------------------------------------------------------------------------------------------

#[test]
fn a_placeholder_is_not_in_the_layout_document_until_the_core_has_answered() {
    let mut m = window();
    let before = Document::capture(&m, None);
    let mut starts = Starts::new();
    // A new tab, and a new space, are not in the document at all.
    starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    starts.begin(&mut m, 0.0, spec("p3", Place::Space { space: "sp2".into(), tab: "tb3".into(), name: "other".into(), folder: "/o".into(), machine: None, tab_name: String::new() }));
    assert_eq!(Document::capture(&m, None), before, "the document is what it was: no tab, no space, no pane");
    assert!(is_starting(&m, "p2") && is_starting(&m, "p3"), "the window has them");
    // A split is not in it either: the pane that was split is as it was.
    starts.begin(&mut m, 0.0, spec("p4", Place::Split { target: "p1".into(), axis: Axis::Row }));
    let text = serde_json::to_string(&Document::capture(&m, None)).unwrap();
    assert!(!text.contains("starting") && !text.contains("\"p4\""), "no placeholder in {text}");
    assert_eq!(text.matches("\"terminal\"").count(), 1, "one terminal, as before");
}

#[test]
fn the_document_a_start_ends_in_is_the_one_a_synchronous_start_would_have_made() {
    let mut made = window();
    made.split("p1", Axis::Row, "p2", "t2");
    let mut m = window();
    let mut starts = Starts::new();
    let dos = starts.begin(&mut m, 0.0, spec("p2", Place::Split { target: "p1".into(), axis: Axis::Row }));
    let token = token_of(&dos);
    starts.answer(&mut m, 0.01, "p2", &token, Ok("t2".into()));
    assert!(!is_starting(&m, "p2"));
    assert_eq!(m.address_of("p2").as_deref(), Some("t2"), "the same pane, the same place");
    assert_eq!(Document::capture(&m, None), Document::capture(&made, None), "sizes and structure as if the terminal had been there at once");
}

#[test]
fn the_saved_window_leaves_out_a_pane_that_is_starting() {
    let mut m = window();
    let mut starts = Starts::new();
    starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    starts.begin(&mut m, 0.0, spec("p3", Place::Space { space: "sp2".into(), tab: "tb3".into(), name: "other".into(), folder: "/o".into(), machine: None, tab_name: String::new() }));
    let snap = Snapshot::capture(&m, &Default::default(), 1).expect("the first tab is in it");
    let text = serde_json::to_string(&snap).unwrap();
    assert!(!text.contains("starting") && !text.contains("tb2") && !text.contains("sp2"), "nothing of a placeholder is saved: {text}");
    assert_eq!(snap.spaces.len(), 1);
}

#[test]
fn a_document_that_replaces_the_window_does_not_take_the_panes_that_are_starting_with_it() {
    let mut m = window();
    let mut starts = Starts::new();
    let dos = starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    let token = token_of(&dos);
    Document::capture(&m, None).replace(&mut m, None);
    assert!(!is_starting(&m, "p2") && tabs(&m) == ["tb1"], "the replacement has no placeholder: {:?}", tabs(&m));
    assert!(starts.restore(&mut m, 0.5).is_empty());
    assert_eq!(tabs(&m), ["tb1", "tb2"], "put back where it was");
    // Its place is gone (the space was closed elsewhere): the start is over, and the terminal that comes is killed.
    m.remove_space("sp1");
    assert!(starts.restore(&mut m, 0.6).is_empty());
    let dos = starts.answer(&mut m, 0.7, "p2", &token, Ok("t8".into()));
    assert_eq!(dos, vec![Do::Kill("t8".into())]);
}

// ---- tabs, in the order they were pressed ------------------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn two_quick_presses_make_two_panes_each_with_its_own_request_and_the_tabs_keep_the_order_pressed() {
    let mut m = window();
    let mut starts = Starts::new();
    let first = starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    let second = starts.begin(&mut m, 0.001, spec("p3", new_tab("sp1", "tb3")));
    assert_ne!(token_of(&first), token_of(&second), "each has its own request");
    assert_eq!(tabs(&m), ["tb1", "tb2", "tb3"], "both are there before any answer");
    // The second answers first.
    starts.answer(&mut m, 0.01, "p3", &token_of(&second), Ok("t3".into()));
    assert_eq!(tabs(&m), ["tb1", "tb2", "tb3"], "the order is the order pressed");
    assert!(is_starting(&m, "p2") && m.address_of("p3").as_deref() == Some("t3"));
    starts.answer(&mut m, 0.02, "p2", &token_of(&first), Ok("t2".into()));
    assert_eq!(tabs(&m), ["tb1", "tb2", "tb3"]);
    assert_eq!(m.address_of("p2").as_deref(), Some("t2"));
}

// ---- no terminal is orphaned, none is doubled ---------------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_pane_closed_while_it_starts_kills_the_terminal_the_core_answers_with_and_nothing_appears() {
    let mut m = window();
    let mut starts = Starts::new();
    let dos = starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    let token = token_of(&dos);
    m.remove_pane("p2");
    assert!(starts.reap(&mut m, 0.1).is_empty());
    assert!(starts.get("p2").is_none(), "the machine is over");
    let dos = starts.answer(&mut m, 5.0, "p2", &token, Ok("t7".into()));
    assert_eq!(dos, vec![Do::Kill("t7".into())], "the late terminal is ended, not kept");
    assert_eq!(tabs(&m), ["tb1"], "nothing appears");
    // The listing that shows it before it is gone does not kill it again.
    assert_eq!(starts.claim(&mut m, 5.1, &token, "t7"), Some(Vec::new()));
}

#[test]
fn a_terminal_found_by_its_label_fills_its_pane_and_a_second_one_for_the_same_request_is_killed() {
    let mut m = window();
    let mut starts = Starts::new();
    let dos = starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    let token = token_of(&dos);
    // The core's event came before its answer.
    let dos = starts.claim(&mut m, 0.2, &token, "t5").expect("it is ours");
    assert_eq!(dos, vec![Do::Attached { pane: "p2".into(), address: "t5".into() }]);
    assert_eq!(m.address_of("p2").as_deref(), Some("t5"));
    // Its answer follows: the same terminal, nothing to do.
    assert!(starts.answer(&mut m, 0.3, "p2", &token, Ok("t5".into())).is_empty());
    // A request that was sent twice (after a timeout) and made a second terminal: that one is nobody's.
    assert_eq!(starts.answer(&mut m, 0.4, "p2", &token, Ok("t6".into())), vec![Do::Kill("t6".into())]);
    // A terminal that was placed and then parked or moved by the person is not touched: its token is settled with its address.
    assert_eq!(starts.claim(&mut m, 9.0, &token, "t5"), None);
    // A token that is not this window's is not for the starts to judge.
    assert_eq!(starts.claim(&mut m, 9.0, "someone-1", "t9"), None);
}

#[test]
fn try_again_asks_with_the_same_token_and_labels_and_a_late_first_answer_still_fills_the_pane() {
    let mut m = window();
    let mut starts = Starts::new();
    let first = starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2")));
    let token = token_of(&first);
    starts.tick(&mut m, 10.0);
    assert!(matches!(starts.get("p2").unwrap().state, start::State::Failed { .. }), "ten seconds: failed");
    let again = starts.feed(&mut m, 11.0, "p2", Event::Retry { now: 11.0 });
    assert_eq!(token_of(&again), token, "the same request");
    let Some(Do::Send { request, .. }) = again.iter().find(|d| matches!(d, Do::Send { .. })) else { unreachable!() };
    assert_eq!(request.labels[LABEL], json!(token));
    // The first request answers after all: the pane has its terminal; the second request's terminal is the extra one.
    assert!(!starts.answer(&mut m, 11.5, "p2", &token, Ok("t1x".into())).is_empty());
    assert_eq!(m.address_of("p2").as_deref(), Some("t1x"));
    assert_eq!(starts.claim(&mut m, 12.0, &token, "t2x"), Some(vec![Do::Kill("t2x".into())]));
}

// ---- what is typed -----------------------------------------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn what_is_held_reaches_only_the_terminal_of_the_pane_it_was_typed_in() {
    let mut m = window();
    let mut starts = Starts::new();
    let a = token_of(&starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2"))));
    let b = token_of(&starts.begin(&mut m, 0.0, spec("p3", new_tab("sp1", "tb3"))));
    // Focus has moved to the second pane; the first one still has its keys.
    starts.feed(&mut m, 0.1, "p2", Event::Typed { bytes: b"ls".to_vec() });
    starts.feed(&mut m, 0.2, "p3", Event::Typed { bytes: b"q".to_vec() });
    starts.answer(&mut m, 0.3, "p3", &b, Ok("t3".into()));
    starts.answer(&mut m, 0.4, "p2", &a, Ok("t2".into()));
    assert_eq!(starts.take_typed("t3", 0.5), (b"q".to_vec(), false));
    assert_eq!(starts.take_typed("t2", 0.5), (b"ls".to_vec(), false));
    assert_eq!(starts.take_typed("t2", 0.5), (Vec::new(), false), "once");
    assert_eq!(starts.take_typed("t1", 0.5), (Vec::new(), false), "a terminal that was already there gets nothing");
}

#[test]
fn nothing_is_delivered_after_a_failure_and_held_text_is_let_go_when_the_terminal_does_not_attach_in_time() {
    let mut m = window();
    let mut starts = Starts::new();
    let token = token_of(&starts.begin(&mut m, 0.0, spec("p2", new_tab("sp1", "tb2"))));
    starts.feed(&mut m, 0.1, "p2", Event::Typed { bytes: b"rm -rf x".to_vec() });
    starts.answer(&mut m, 0.2, "p2", &token, Err("cannot start a terminal: no".into()));
    assert_eq!(starts.get("p2").unwrap().said, Some(start::NOT_SENT), "the pane says so");
    // The terminal comes after all (a late yes): it gets nothing of what was typed.
    starts.claim(&mut m, 3.0, &token, "t2");
    assert_eq!(starts.take_typed("t2", 3.1), (Vec::new(), false));
    // A terminal that attaches later than the pane holds anything: let go, said.
    let token = token_of(&starts.begin(&mut m, 10.0, spec("p3", new_tab("sp1", "tb3"))));
    starts.feed(&mut m, 10.1, "p3", Event::Typed { bytes: b"ls".to_vec() });
    starts.answer(&mut m, 10.2, "p3", &token, Ok("t3".into()));
    assert_eq!(starts.take_typed("t3", 10.2 + SLOW_AFTER + 0.1), (Vec::new(), true));
}
