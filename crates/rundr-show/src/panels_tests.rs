//! The table of panels: whose content it is, what a late answer does, what a full table does, and what a snapshot's reader draws.

use std::collections::BTreeMap;

use serde_json::json;

use crate::answer::{Answer, Did, Given};
use crate::machine::Refusal;
use crate::panels::{MAX_PANELS, MIN_SHOW_GAP_MS, Panels, Snapshot, Wait};
use crate::spec::{Checked, check_value};

fn button(label: &str) -> Checked {
    check_value(json!({ "root": "go", "elements": { "go": { "type": "Button", "props": { "label": label } } } })).expect("a Button passes")
}

fn press() -> Answer {
    Answer { element: "go".into(), event: Did::Press, value: Given::One("go".into()), values: BTreeMap::new() }
}

#[test]
fn an_answer_goes_to_the_showing_it_was_given_to_and_only_once() {
    let mut panels = Panels::default();
    let first = panels.show("t1", button("Delete it"), 10).unwrap();
    let second = panels.show("t1", button("Keep it"), 200).unwrap();
    assert_eq!(panels.answer("t1", first, press()), Err(Refusal::Replaced), "a press on what was replaced does not answer what replaced it");
    assert_eq!(panels.wait("t1"), Wait::Pending { seq: second });
    assert_eq!(panels.answer("t2", second, press()), Err(Refusal::Nothing), "nor does another terminal's");
    assert_eq!(panels.answer("t1", second, press()), Ok(()));
    assert_eq!(panels.answer("t1", second, press()), Err(Refusal::Answered));
    assert_eq!(panels.wait("t1"), Wait::Answered { seq: second, answer: press() });
    assert_eq!(panels.wait("t1"), Wait::Answered { seq: second, answer: press() }, "asking again reads the same answer");
}

#[test]
fn a_terminal_that_is_gone_ends_its_content_and_a_wait_for_it() {
    let mut panels = Panels::default();
    panels.show("t1", button("Go"), 10).unwrap();
    let answered = panels.show("t2", button("Go"), 10).unwrap();
    panels.answer("t2", answered, press()).unwrap();
    assert!(panels.keep_live(|t| t == "t3"));
    assert!(!panels.keep_live(|t| t == "t3"), "said once");
    assert_eq!(panels.wait("t1"), Wait::Ended);
    assert_eq!(panels.wait("t2"), Wait::Answered { seq: answered, answer: press() }, "an answer given before the end is still read");
    let snapshot = panels.snapshot();
    assert!(snapshot.panels.iter().all(|e| e.ended), "and the window is told");
    assert!(panels.clear("t1") && !panels.clear("t1"));
    assert_eq!(panels.wait("t1"), Wait::Nothing);
}

#[test]
fn a_full_table_makes_room_from_what_has_ended_and_refuses_otherwise() {
    let mut panels = Panels::default();
    for i in 0..MAX_PANELS {
        panels.show(&format!("t{i}"), button("Go"), i as u64 * 1000).unwrap();
    }
    assert!(panels.show("one-more", button("Go"), 99_000).is_err(), "no terminal that still shows is dropped");
    assert!(panels.show("t3", button("Again"), 99_000).is_ok(), "a terminal that is in the table shows again");
    panels.keep_live(|t| t != "t5" && t != "t9");
    assert!(panels.show("one-more", button("Go"), 100_000).is_ok());
    assert_eq!(panels.wait("t5"), Wait::Nothing, "the oldest ended one made room");
    assert_eq!(panels.wait("t9"), Wait::Ended);
}

#[test]
fn a_snapshot_s_reader_draws_only_what_passes_the_check_again() {
    let mut panels = Panels::default();
    let seq = panels.show("t1", button("Go"), 10).unwrap();
    panels.answer("t1", seq, press()).unwrap();
    let written = serde_json::to_string(&panels.snapshot()).unwrap();
    let mut read: Snapshot = serde_json::from_str(&written).unwrap();
    assert_eq!(read, panels.snapshot());
    let (spec, answer) = read.panels[0].checked().expect("what the table wrote passes");
    assert_eq!((spec, answer), (button("Go"), Some(&press())));

    // The file is one any process of the user can write: an entry edited to hold what the catalog has not draws nothing, and an answer the spec cannot have is not shown as given.
    read.panels[0].answer = Some(Answer { value: Given::One("something else".into()), ..press() });
    assert_eq!(read.panels[0].checked().expect("the spec still passes").1, None);
    read.panels[0].spec["elements"]["go"]["props"]["href"] = json!("javascript:alert(1)");
    assert!(read.panels[0].checked().is_err());
    assert_eq!(serde_json::from_str::<Snapshot>("{\"version\":1}").unwrap().panels, vec![], "a snapshot with no panels reads as empty");
}

#[test]
fn a_terminal_that_shows_again_within_the_gap_is_refused_and_another_is_not() {
    let mut panels = Panels::default();
    let first = panels.show("t1", button("One"), 1000).unwrap();
    let why = panels.show("t1", button("Two"), 1000 + MIN_SHOW_GAP_MS - 1).expect_err("99 ms after");
    assert!(why.contains("one spec") && why.contains("100 ms") && why.starts_with(crate::panels::TOO_FAST), "{why}");
    // The other refusals are not the one the command line waits out.
    let mut full = Panels::default();
    for i in 0..crate::panels::MAX_PANELS {
        full.show(&format!("x{i}"), button("One"), 1000).unwrap();
    }
    assert!(!full.show("extra", button("One"), 1000).expect_err("full").starts_with(crate::panels::TOO_FAST));
    assert_eq!(panels.wait("t1"), Wait::Pending { seq: first }, "a refused show changes nothing");
    assert!(panels.show("t2", button("Other"), 1000 + MIN_SHOW_GAP_MS - 1).is_ok(), "the gap is each terminal's own");
    assert!(panels.show("t1", button("Three"), 1000 + MIN_SHOW_GAP_MS).is_ok(), "100 ms after is taken");
    // The refused show did not move the gap: it is measured from the last show taken.
    assert!(panels.show("t1", button("Four"), 1000 + 2 * MIN_SHOW_GAP_MS - 1).is_err());
    // A clear does not forget it, and a clock that went back is no reason to refuse.
    assert!(panels.clear("t1"));
    assert!(panels.show("t1", button("Again"), 1000 + 2 * MIN_SHOW_GAP_MS - 1).is_err());
    assert!(panels.show("t1", button("Later"), 5).is_ok());
}

#[test]
fn two_tables_made_a_second_apart_share_no_number() {
    let (start, mut seen) = (1_800_000_000_000u64, std::collections::BTreeSet::new());
    // The most one table numbers in a second: every terminal showing as often as the gap lets it.
    let mut first = Panels::starting_after(start);
    for round in 0..(1000 / MIN_SHOW_GAP_MS) {
        for t in 0..MAX_PANELS {
            let seq = first.show(&format!("t{t}"), button("Go"), start + round * MIN_SHOW_GAP_MS).unwrap();
            assert!(seen.insert(seq));
        }
    }
    let mut second = Panels::starting_after(start + 1000);
    for t in 0..MAX_PANELS {
        let seq = second.show(&format!("t{t}"), button("Go"), start + 1000).unwrap();
        assert!(seen.insert(seq), "{seq} was a number of the table before");
    }
}
