//! The pending closes: the transition table, and what a restored pane, tab or space is (the same terminals, in the same place, none twice).

use super::*;
use crate::layout::{Axis, Size};
use crate::model::{Model, Tab};
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};
use serde_json::json;

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Pending { .. } => "Pending",
        State::Ended => "Ended",
        State::Restored => "Restored",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Tick { .. } => "Tick",
        Event::Undo => "Undo",
        Event::Quit => "Quit",
        Event::Lost => "Lost",
    }
}

fn run(s: State, e: Event) -> String {
    let before = format!("{s:?}");
    let (after, effects) = step(s, e);
    outcome(&before, &format!("{after:?}"), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[test]
fn every_state_meets_every_event() {
    let labels = ["tick before the end", "tick at the end", "undo", "quit", "lost"];
    const I: &str = IGNORED;
    let table = machine_table::matrix(
        &labels,
        &[
            // Time passing only wakes the window for the end; the end, the quit and the lost connection all end the terminals; Undo puts it back and ends nothing.
            ("pending", &["Pending { ends_at: 10.0 } [Wake(10.0)]", "Ended [End]", "Restored [Restore]", "Ended [End]", "Ended [End]"]),
            // What is over stays over: no second end, no second restore.
            ("ended", &[I, I, I, I, I]),
            ("restored", &[I, I, I, I, I]),
        ],
    );
    machine_table::check(Spec {
        what: "a pending close",
        states: vec![("pending", State::Pending { ends_at: 10.0 }), ("ended", State::Ended), ("restored", State::Restored)],
        events: vec![("tick before the end", Event::Tick { now: 4.0 }), ("tick at the end", Event::Tick { now: 10.0 }), ("undo", Event::Undo), ("quit", Event::Quit), ("lost", Event::Lost)],
        state_variant,
        event_variant,
        state_variants: &["Pending", "Ended", "Restored"],
        event_variants: &["Tick", "Undo", "Quit", "Lost"],
        run,
        table: &table,
    });
}

/// Two spaces: `a` with tabs t1 (one pane p1), t2 (p2 | p3 | p4, weights 1, 2, 1) and t3 (p5); `b` with one tab holding p6.
fn model() -> Model {
    let mut m = Model::default();
    m.add_space("a", "alpha", "/a", Tab::new("t1", "one", "p1", "t/1"));
    m.add_tab("a", Tab::new("t2", "two", "p2", "t/2"));
    m.split("p2", Axis::Row, "p3", "t/3");
    m.split("p3", Axis::Row, "p4", "t/4");
    let root = &mut m.tab_mut("t2").unwrap().root;
    for (id, weight) in [("p2", 1.0), ("p3", 2.0), ("p4", 1.0)] {
        root.find_mut(id).unwrap().size = Some(Size::Weight { weight });
    }
    m.add_tab("a", Tab::new("t3", "three", "p5", "t/5"));
    m.add_space("b", "beta", "/b", Tab::new("t4", "", "p6", "t/6"));
    m
}

fn order(m: &Model, space: &str) -> Vec<String> {
    m.space(space).unwrap().tabs.iter().map(|t| t.id.clone()).collect()
}

fn weights(m: &Model, tab: &str) -> Vec<(String, f32)> {
    let root = &m.tab(tab).unwrap().root;
    root.panes().iter().map(|p| (p.terminal().unwrap().to_owned(), match p.size { Some(Size::Weight { weight }) => weight, _ => 1.0 })).collect()
}

#[test]
fn a_pane_comes_back_in_its_row_with_its_share_and_the_keyboard() {
    let mut m = model();
    let was = weights(&m, "t2");
    let cut = m.cut_pane("p3").unwrap();
    assert_eq!(cut.addresses(), ["t/3"]);
    assert!(m.pane_of("t/3").is_none());
    m.restore(cut);
    assert_eq!(weights(&m, "t2"), was, "the same terminals in the same order with the same shares");
    assert_eq!(m.focused_pane().as_deref(), Some("p3"));
}

#[test]
fn a_pane_of_two_comes_back_on_the_side_it_was_even_though_its_row_was_folded_away() {
    let mut m = Model::default();
    m.add_space("a", "alpha", "/a", Tab::new("t1", "one", "p1", "t/1"));
    m.split("p1", Axis::Row, "p2", "t/2");
    m.tab_mut("t1").unwrap().root.find_mut("p1").unwrap().size = Some(Size::Weight { weight: 3.0 });
    m.tab_mut("t1").unwrap().root.find_mut("p2").unwrap().size = Some(Size::Weight { weight: 1.0 });
    let was = weights(&m, "t1");
    let first = m.cut_pane("p1").unwrap();
    m.restore(first);
    assert_eq!(weights(&m, "t1"), was, "the first of two goes back first, 3 to 1");
    let second = m.cut_pane("p2").unwrap();
    m.restore(second);
    assert_eq!(weights(&m, "t1"), was, "the second of two goes back second, 3 to 1");
}

#[test]
fn a_tab_comes_back_at_its_index_and_a_pane_whose_tab_went_comes_back_as_a_tab() {
    let mut m = model();
    let tab = m.cut_tab("t2").unwrap();
    assert_eq!(order(&m, "a"), ["t1", "t3"]);
    m.restore(tab);
    assert_eq!(order(&m, "a"), ["t1", "t2", "t3"]);
    assert_eq!(m.tab("t2").unwrap().root.panes().len(), 3, "with all its panes");
    // The pane is closed, then the tab that held it: the tab comes back (without the pane), then the pane is a tab of its own where the tab was.
    let pane = m.cut_pane("p4").unwrap();
    let tab = m.cut_tab("t2").unwrap();
    m.restore(tab);
    assert_eq!(m.pane_of("t/4"), None);
    m.restore(pane);
    assert_eq!(weights(&m, "t2").len(), 3, "a tab that is here takes the pane back: nothing is started twice");
    assert_eq!(m.all_addresses().iter().filter(|a| *a == "t/4").count(), 1);
    // The tab it was in is gone for good (closed, not pending): the pane becomes a tab of the space.
    let pane = m.cut_pane("p4").unwrap();
    m.remove_tab("t2");
    m.restore(pane);
    assert_eq!(m.space_of("p4").unwrap().id, "a");
    assert_eq!(m.all_addresses().iter().filter(|a| *a == "t/4").count(), 1);
}

#[test]
fn a_space_comes_back_at_its_place_with_all_its_tabs_and_a_tab_whose_space_went_makes_the_space() {
    let mut m = model();
    let space = m.cut_space("a").unwrap();
    assert_eq!(space.addresses(), ["t/1", "t/2", "t/3", "t/4", "t/5"]);
    m.restore(space);
    assert_eq!(m.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(order(&m, "a"), ["t1", "t2", "t3"]);
    assert_eq!(m.active.as_deref(), Some("a"));
    // The tab is closed, then its space: the space comes back first, the tab into it at its index.
    let tab = m.cut_tab("t2").unwrap();
    let space = m.cut_space("a").unwrap();
    m.restore(space);
    m.restore(tab);
    assert_eq!(order(&m, "a"), ["t1", "t2", "t3"]);
    // Only the tab is pending, its space was closed for good: it comes back as a space of its own at the place the space was.
    let tab = m.cut_tab("t3").unwrap();
    m.remove_space("a");
    m.restore(tab);
    assert_eq!(m.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(m.space("a").unwrap().name, "alpha");
}

#[test]
fn a_terminal_another_window_put_back_is_not_put_in_a_second_pane() {
    let mut m = model();
    let cut = m.cut_pane("p3").unwrap();
    // The layout document of another window, which had not seen the close, brings the pane back.
    m.split("p2", Axis::Row, "p9", "t/3");
    m.restore(cut);
    assert_eq!(m.all_addresses().iter().filter(|a| *a == "t/3").count(), 1);
    assert_eq!(m.focused_pane().as_deref(), Some("p9"));
}

#[test]
fn the_last_pane_of_a_tab_and_the_last_tab_of_a_space_are_not_cut_that_small() {
    let mut m = model();
    assert!(m.cut_pane("p1").is_none() && m.cut_tab("t4").is_none(), "a tab's only pane is the tab's close, a space's only tab is the space's");
    assert_eq!(m.all_addresses().len(), 6, "nothing was removed");
}

#[test]
fn closing_the_same_thing_twice_is_one_pending_close() {
    let mut m = model();
    let mut closed = Closed::default();
    let cut = m.cut_pane("p3").unwrap();
    let again = cut.clone();
    assert!(closed.begin("pane", cut, 0.0, 10.0).is_some());
    assert!(closed.begin("pane", again, 1.0, 10.0).is_none(), "a second close of the same terminals is not a second window");
    assert_eq!(closed.items().len(), 1);
}

#[test]
fn the_end_comes_once_and_undo_after_it_finds_nothing() {
    let mut m = model();
    let mut closed = Closed::default();
    closed.begin("one", m.cut_pane("p3").unwrap(), 0.0, 10.0).unwrap();
    closed.begin("two", m.cut_pane("p4").unwrap(), 5.0, 10.0).unwrap();
    assert_eq!(closed.next_due(), Some(10.0));
    assert!(closed.tick(9.9).is_empty(), "nothing ends before its time");
    let ended = closed.tick(10.0);
    assert_eq!(ended.iter().map(|e| e.addresses.clone()).collect::<Vec<_>>(), [["t/3"]], "the first, not the second");
    assert!(closed.tick(10.0).is_empty(), "it ends once");
    assert_eq!(closed.undo(None).unwrap().what.addresses(), ["t/4"], "the newest is what Undo takes");
    assert!(closed.undo(None).is_none());
    closed.begin("three", m.cut_tab("t3").unwrap(), 11.0, 10.0).unwrap();
    assert_eq!(closed.end_all(Event::Quit).len(), 1, "a quit ends what is pending, every one of them");
    assert!(closed.items().is_empty() && closed.next_due().is_none());
}

#[test]
fn a_parked_terminal_whose_time_has_passed_and_nobody_holds_is_what_the_next_window_ends() {
    let record = |v: serde_json::Value| crate::terminal::TerminalRecord::read(&v);
    let live: crate::terminal::Terminals = [
        ("t/1".to_owned(), record(json!({ "labels": { LABEL: "5000" }, "state": "live" }))),
        ("t/2".to_owned(), record(json!({ "labels": { LABEL: "9000" }, "state": "live" }))),
        ("t/3".to_owned(), record(json!({ "labels": { LABEL: "1000" }, "state": "live" }))),
        ("t/4".to_owned(), record(json!({ "labels": { "herdr.space": "a" }, "state": "live" }))),
        ("t/5".to_owned(), record(json!({ "labels": { LABEL: "nonsense" }, "state": "live" }))),
    ]
    .into();
    let mut gone = overdue(&live, 6000, |a| a == "t/3");
    gone.sort();
    let mixed: crate::terminal::Terminals = [
        ("t/1".to_owned(), record(json!({ "labels": { LABEL: "5000", "herdr.space": "" }, "state": "live" }))),
        ("t/2".to_owned(), record(json!({ "labels": { LABEL: "5000", "herdr.space": "a" }, "state": "live" }))),
        ("t/3".to_owned(), record(json!({ "labels": { LABEL: "5000", "herdr.tab": "x" }, "state": "live" }))),
        ("t/4".to_owned(), record(json!({ "labels": { LABEL: "5000" }, "state": "killed" }))),
    ]
    .into();
    assert_eq!(overdue(&mixed, 6000, |_| false), ["t/1"], "only one parked as a close parks it (no space, no tab) and still running: the label alone is not trusted");
    assert_eq!(gone, ["t/1"], "past its time, not held here; not one that is early, one with no such label, or one a close of this window holds");
}

/// After an Undo of `what`, every terminal of it is in exactly one pane.
fn placed_once(m: &Model, what: &[String]) {
    for a in what {
        assert_eq!(m.all_addresses().iter().filter(|x| *x == a).count(), 1, "{a} is in one pane");
    }
}

#[test]
fn whatever_is_undone_in_whatever_order_every_terminal_ends_up_in_a_pane() {
    // row[A, col[B, C]]: close B, then C, then Undo B (its column is gone and its neighbour is closed), then C.
    for order in [[0, 1], [1, 0]] {
        let mut m = Model::default();
        m.add_space("a", "alpha", "/a", Tab::new("t1", "one", "pa", "t/A"));
        m.split("pa", Axis::Row, "pb", "t/B");
        m.split("pb", Axis::Column, "pc", "t/C");
        let cuts = [m.cut_pane("pb").unwrap(), m.cut_pane("pc").unwrap()];
        let all: Vec<String> = cuts.iter().flat_map(What::addresses).collect();
        let mut cuts: Vec<Option<What>> = cuts.into_iter().map(Some).collect();
        for i in order {
            assert!(m.restore(cuts[i].take().unwrap()).is_some());
        }
        placed_once(&m, &all);
        assert!(m.pane_of("t/A").is_some());
    }
    // A tab whose space is gone, with a pane that has no tab: a space and a tab of its own.
    let mut m = model();
    let pane = m.cut_pane("p3").unwrap();
    let tab = m.cut_tab("t2").unwrap();
    m.remove_space("a");
    m.restore(pane);
    m.restore(tab);
    placed_once(&m, &["t/2".into(), "t/3".into(), "t/4".into()]);
}

#[test]
fn a_tab_or_a_space_with_one_terminal_in_a_pane_again_comes_back_without_it_and_with_the_rest() {
    let mut m = model();
    let tab = m.cut_tab("t2").unwrap();
    m.split("p1", Axis::Row, "p9", "t/3");
    m.restore(tab);
    placed_once(&m, &["t/2".into(), "t/3".into(), "t/4".into()]);
    assert_eq!(weights(&m, "t2").into_iter().map(|w| w.0).collect::<Vec<_>>(), ["t/2", "t/4"], "the tab has what was not placed elsewhere");

    let mut m = model();
    let space = m.cut_space("a").unwrap();
    // t/2 is placed in the other space, t/5's whole tab too: the space comes back with the tabs that have something left.
    m.split("p6", Axis::Row, "p8", "t/2");
    m.split("p6", Axis::Row, "p9", "t/5");
    m.restore(space);
    placed_once(&m, &["t/1".into(), "t/2".into(), "t/3".into(), "t/4".into(), "t/5".into()]);
    assert_eq!(order(&m, "a"), ["t1", "t2"], "t3 had nothing left to put back");
    // All of it placed elsewhere: nothing comes back, and the keyboard goes to where it is.
    let mut m = model();
    let tab = m.cut_tab("t3").unwrap();
    m.split("p6", Axis::Row, "p9", "t/5");
    assert_eq!(m.restore(tab).as_deref(), Some("p9"));
    assert_eq!(order(&m, "a"), ["t1", "t2"]);
}

#[test]
fn a_terminal_that_runs_is_asked_again_to_end_after_a_while_and_one_that_is_gone_is_forgotten() {
    let mut closed = Closed::default();
    let late = || vec!["t/1".to_owned()];
    assert_eq!(closed.reap(late(), 1000), ["t/1"]);
    assert!(closed.reap(late(), 2000).is_empty(), "a kill on its way is not asked twice");
    assert_eq!(closed.reap(late(), 1000 + RETRY_MS), ["t/1"], "a kill that failed is tried again");
    assert!(closed.reap(vec![], 5000).is_empty());
    assert_eq!(closed.reap(late(), 6000), ["t/1"], "and what was gone is asked afresh if it is back");
}
