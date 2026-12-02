//! The transitions of the history machine, one at a time: what a place is, when a move is an entry and when it only updates one, how Back and Forward go
//! and settle, what a closed tab does to the entries that name it.

use super::*;

fn tab(space: &str, id: &str) -> Place {
    Place { space: space.into(), at: Where::Tab(id.into()), detail: Detail::None }
}

fn review(space: &str, file: &str, ord: usize) -> Place {
    Place { space: space.into(), at: Where::Changes, detail: Detail::Review { file: file.into(), ord } }
}

fn all(_: &Place) -> bool {
    true
}

/// Feeds `events` through the machine with every place alive; returns the state and what the last event asked.
fn run(state: Nav, events: impl IntoIterator<Item = Event>) -> (Nav, Vec<Effect>) {
    events.into_iter().fold((state, Vec::new()), |(state, _), event| step(state, event, &all))
}

fn seen(place: Place, now: f64) -> Event {
    Event::Observed { place, now }
}

fn names(nav: &Nav) -> Vec<String> {
    nav.places()
        .iter()
        .map(|p| match (&p.at, &p.detail) {
            (Where::Tab(id), _) => format!("{}/{id}", p.space),
            (Where::Changes, Detail::Review { file, .. }) => format!("{}/changes:{file}", p.space),
            (Where::Changes, _) => format!("{}/changes", p.space),
            (Where::Files, Detail::File(f)) => format!("{}/files:{f}", p.space),
            (Where::Files, _) => format!("{}/files", p.space),
        })
        .collect()
}

#[test]
fn the_first_look_is_the_first_entry_and_each_new_tab_or_space_is_one_more() {
    let (nav, effects) = run(Nav::default(), [seen(tab("a", "1"), 0.0)]);
    assert_eq!((names(&nav), nav.index(), effects.len()), (vec!["a/1".to_owned()], 0, 0));
    let (nav, _) = run(nav, [seen(tab("a", "1"), 0.1), seen(tab("a", "2"), 0.2), seen(tab("b", "1"), 0.3), seen(tab("b", "1"), 0.4)]);
    assert_eq!(names(&nav), ["a/1", "a/2", "b/1"], "looking again at the same place adds nothing");
    assert_eq!(nav.index(), 2);
    let (nav, _) = run(nav, [seen(Place { space: "b".into(), at: Where::Files, detail: Detail::None }, 1.0)]);
    assert_eq!(names(&nav), ["a/1", "a/2", "b/1", "b/files"], "the Files tab of a space is a place of its own");
}

#[test]
fn back_and_forward_go_to_the_neighbour_and_the_arrival_settles_the_traversal() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0), seen(tab("a", "3"), 2.0)]);
    let (nav, effects) = run(nav, [Event::Back]);
    assert_eq!(effects, [Effect::Go(tab("a", "2"))]);
    assert!(nav.going() && nav.index() == 1, "under way, aimed at the entry before");
    let (nav, effects) = run(nav, [seen(tab("a", "2"), 3.0)]);
    assert!(effects.is_empty() && !nav.going() && nav.index() == 1, "arrived: the entry is the one at");
    assert_eq!(names(&nav), ["a/1", "a/2", "a/3"], "going back does not add entries");
    let (nav, effects) = run(nav, [Event::Forward]);
    assert_eq!(effects, [Effect::Go(tab("a", "3"))]);
    let (nav, _) = run(nav, [seen(tab("a", "3"), 4.0)]);
    assert_eq!(nav.index(), 2);
    let (_, effects) = run(nav, [Event::Forward]);
    assert!(effects.is_empty(), "there is nothing after the last place");
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0)]);
    let (nav, effects) = run(nav, [Event::Back]);
    assert!(effects.is_empty() && !nav.going(), "nor before the first");
}

#[test]
fn a_second_back_before_the_arrival_goes_on_from_the_target() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0), seen(tab("a", "3"), 2.0)]);
    let (nav, effects) = run(nav, [Event::Back, Event::Back]);
    assert_eq!(effects, [Effect::Go(tab("a", "1"))]);
    assert_eq!(nav.index(), 0);
    let (nav, _) = run(nav, [seen(tab("a", "1"), 3.0)]);
    assert!(!nav.going() && nav.index() == 0);
}

#[test]
fn a_visit_while_going_elsewhere_is_an_ordinary_visit_from_where_it_began() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0), seen(tab("a", "3"), 2.0)]);
    let (nav, _) = run(nav, [Event::Back]);
    // The place could not be shown: the app is somewhere else.
    let (nav, _) = run(nav, [seen(tab("b", "9"), 3.0)]);
    assert!(!nav.going());
    assert_eq!(names(&nav), ["a/1", "a/2", "a/3", "b/9"], "from the place Back began at, which was the last one");
}

#[test]
fn a_new_visit_after_going_back_drops_what_was_ahead() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0), seen(tab("a", "3"), 2.0)]);
    let (nav, _) = run(nav, [Event::Back, seen(tab("a", "2"), 3.0), seen(tab("a", "9"), 4.0)]);
    assert_eq!(names(&nav), ["a/1", "a/2", "a/9"], "a/3 was ahead of a/2");
    let (_, effects) = run(nav, [Event::Forward]);
    assert!(effects.is_empty());
}

#[test]
fn the_history_keeps_fifty_places_and_forgets_the_oldest() {
    let mut nav = Nav::default();
    for n in 0..60 {
        nav = run(nav, [seen(tab("a", &n.to_string()), n as f64)]).0;
    }
    assert_eq!(nav.places().len(), MAX);
    assert_eq!(names(&nav).first().map(String::as_str), Some("a/10"));
    assert_eq!(names(&nav).last().map(String::as_str), Some("a/59"));
    assert_eq!(nav.index(), MAX - 1);
}

#[test]
fn scrolling_inside_a_place_follows_in_the_entry_and_adds_none() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(review("a", "f0", 0), 1.0)]);
    // Down through ten files, one after another, a few tenths of a second each.
    let (nav, _) = run(nav, (1..10).map(|n| seen(review("a", &format!("f{n}"), n), 1.0 + n as f64 * 0.3)));
    assert_eq!(names(&nav), ["a/1", "a/changes:f9"], "one entry for Changes, holding where the person is");
    let (nav, _) = run(nav, [seen(review("a", "f8", 8), 5.0), seen(review("a", "f9", 9), 5.2)]);
    assert_eq!(nav.places().len(), 2);
}

#[test]
fn a_jump_is_an_entry_only_once_it_has_been_held_and_a_fast_scroll_past_many_files_is_none() {
    let (nav, _) = run(Nav::default(), [seen(review("a", "f0", 0), 0.0)]);
    // The scroll bar dragged: far files, never held for a second.
    let (nav, _) = run(nav, [seen(review("a", "f20", 20), 1.0), seen(review("a", "f31", 31), 1.4), seen(review("a", "f38", 38), 1.8)]);
    assert_eq!(names(&nav), ["a/changes:f0"], "nothing yet: the entry is where the reading began");
    // Held at f38, not yet for the dwell (since 1.8: 0.7 s and 0.9 s), then for it.
    let (nav, _) = run(nav, [seen(review("a", "f38", 38), 2.5), seen(review("a", "f38", 38), 2.7)]);
    assert_eq!(names(&nav), ["a/changes:f0"], "held for 0.9 s: not yet");
    let (nav, _) = run(nav, [seen(review("a", "f38", 38), 2.9)]);
    assert_eq!(names(&nav), ["a/changes:f0", "a/changes:f38"], "held for the dwell: the jump is a place");
}

#[test]
fn back_pressed_while_a_jump_is_held_takes_the_jump_as_made() {
    let (nav, _) = run(Nav::default(), [seen(review("a", "f0", 0), 0.0), seen(review("a", "f30", 30), 1.0)]);
    let (nav, effects) = run(nav, [Event::Back]);
    assert_eq!(effects, [Effect::Go(review("a", "f0", 0))], "back to where it jumped from");
    assert_eq!(names(&nav), ["a/changes:f0", "a/changes:f30"]);
}

#[test]
fn leaving_a_place_with_a_jump_held_records_where_it_was_left_without_a_new_entry() {
    let (nav, _) = run(Nav::default(), [seen(review("a", "f0", 0), 0.0), seen(review("a", "f30", 30), 1.0), seen(tab("a", "2"), 1.5)]);
    assert_eq!(names(&nav), ["a/changes:f30", "a/2"], "the entry for Changes holds where it was left");
}

#[test]
fn files_and_steps_are_jumps_too_and_a_step_next_to_this_one_is_not() {
    let files = |f: &str| Place { space: "a".into(), at: Where::Files, detail: Detail::File(f.into()) };
    let (nav, _) = run(Nav::default(), [seen(files("a.rs"), 0.0), seen(files("b.rs"), 1.0), seen(files("b.rs"), 2.1)]);
    assert_eq!(names(&nav), ["a/files:a.rs", "a/files:b.rs"]);
    let walk = |n: usize| Place { space: "a".into(), at: Where::Changes, detail: Detail::Walkthrough { step: n } };
    let (nav, _) = run(nav, [seen(walk(0), 3.0), seen(walk(1), 4.0), seen(walk(2), 5.0)]);
    assert_eq!(names(&nav).len(), 3, "the player stepping on is one entry");
}

#[test]
fn a_view_still_loading_says_nothing_of_where_it_is() {
    let changes = Place { space: "a".into(), at: Where::Changes, detail: Detail::None };
    let (nav, _) = run(Nav::default(), [seen(changes.clone(), 0.0), seen(review("a", "f3", 3), 1.0), seen(changes, 2.0)]);
    assert_eq!(names(&nav), ["a/changes:f3"], "the entry keeps the file it learned");
}

#[test]
fn places_that_are_gone_are_skipped_and_dropped_as_they_are_passed() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0), seen(tab("a", "3"), 2.0), seen(tab("a", "4"), 3.0)]);
    let gone = |p: &Place| !matches!(&p.at, Where::Tab(id) if id == "2" || id == "3");
    let (nav, effects) = step(nav, Event::Back, &gone);
    assert_eq!(effects, [Effect::Go(tab("a", "1"))], "tabs 3 and 2 are closed: back goes to 1");
    assert_eq!(names(&nav), ["a/1", "a/4"], "the closed tabs' entries are gone");
    assert_eq!(nav.index(), 0);
    let (nav, _) = step(nav, Event::Observed { place: tab("a", "1"), now: 4.0 }, &gone);
    let (nav, effects) = step(nav, Event::Forward, &gone);
    assert_eq!(effects, [Effect::Go(tab("a", "4"))]);
    assert_eq!(nav.index(), 1);
    // A whole history of places that are gone: nowhere to go.
    let none = |_: &Place| false;
    let (nav, effects) = step(nav, Event::Back, &none);
    assert!(effects.is_empty());
    assert!(!nav.going(), "nothing under way");
}

#[test]
fn a_traversal_with_nothing_further_stays_aimed_at_where_it_is_going() {
    let (nav, _) = run(Nav::default(), [seen(tab("a", "1"), 0.0), seen(tab("a", "2"), 1.0)]);
    let (nav, _) = run(nav, [Event::Back]);
    let (nav, effects) = run(nav, [Event::Back]);
    assert!(effects.is_empty() && nav.going() && nav.index() == 0, "the second Back had nowhere to go, and the first has not arrived");
}

// ---- in the window: what the app observes, what it does about Back and Forward, and the keys ----------------------------------------------------

mod app {
    use super::super::{Detail, Where};
    use crate::drag::pointer_tests::{settle, window};
    use rune::Tx;
    use serde_json::json;

    fn run(rt: &mut rune::Runtime<crate::state::Rundr>, name: &str, args: serde_json::Value) -> serde_json::Value {
        let answer = rt.state.run_as(name, args, false, &mut Tx::default());
        rt.invalidate();
        settle(rt);
        answer
    }

    fn here(rt: &rune::Runtime<crate::state::Rundr>) -> (String, String) {
        let s = &rt.state;
        let tab = if s.change_front().is_some() { "changes".to_owned() } else if s.files_front().is_some() { "files".to_owned() } else { s.model.active_tab().map(|t| t.id.clone()).unwrap_or_default() };
        (s.model.active.clone().unwrap_or_default(), tab)
    }

    #[test]
    fn going_to_tabs_and_spaces_is_remembered_and_back_and_forward_walk_it() {
        let mut rt = window("drag", (1280.0, 800.0));
        rt.state.nav_observe(0.0);
        run(&mut rt, "tab.select", json!({ "id": "tab2" }));
        run(&mut rt, "tab.select", json!({ "id": "tab3" }));
        run(&mut rt, "space.select", json!({ "id": "sp2" }));
        assert_eq!(rt.state.nav.places().iter().map(|p| (p.space.as_str(), &p.at)).collect::<Vec<_>>(), [("sp1", &Where::Tab("tab1".into())), ("sp1", &Where::Tab("tab2".into())), ("sp1", &Where::Tab("tab3".into())), ("sp2", &Where::Tab("tab4".into()))]);
        assert!(run(&mut rt, "nav.back", json!(null)).get("error").is_none());
        assert_eq!(here(&rt), ("sp1".to_owned(), "tab3".to_owned()), "back across a space");
        run(&mut rt, "nav.back", json!(null));
        run(&mut rt, "nav.back", json!(null));
        assert_eq!(here(&rt), ("sp1".to_owned(), "tab1".to_owned()));
        assert_eq!(run(&mut rt, "nav.back", json!(null))["moved"], json!(false), "the first place has nothing before it");
        run(&mut rt, "nav.forward", json!(null));
        assert_eq!(here(&rt), ("sp1".to_owned(), "tab2".to_owned()));
        assert_eq!(rt.state.nav.places().len(), 4, "going back and forth adds no places");
        // Somewhere new from the middle drops what was ahead.
        run(&mut rt, "tab.select", json!({ "id": "tab3" }));
        assert_eq!(rt.state.nav.places().len(), 3, "what was ahead (tab3, then sp2's tab) is dropped and tab3 is the new last place");
        assert_eq!(rt.state.nav.places().last().map(|p| p.at.clone()), Some(Where::Tab("tab3".into())));
    }

    #[test]
    fn a_closed_tab_is_skipped_by_back() {
        let mut rt = window("drag", (1280.0, 800.0));
        rt.state.nav_observe(0.0);
        run(&mut rt, "tab.select", json!({ "id": "tab2" }));
        run(&mut rt, "tab.select", json!({ "id": "tab3" }));
        run(&mut rt, "tab.close", json!({ "id": "tab2" }));
        run(&mut rt, "nav.back", json!(null));
        assert_eq!(here(&rt), ("sp1".to_owned(), "tab1".to_owned()), "tab2 is closed: back goes to the place before it");
        assert!(rt.state.nav.places().iter().all(|p| p.at != Where::Tab("tab2".into())), "its entry is gone");
    }

    #[test]
    fn the_changes_tab_is_a_place_and_back_to_it_shows_the_view_again() {
        let mut rt = window("next-review", (1280.0, 800.0));
        rt.state.nav_observe(0.0);
        assert!(rt.state.change_front().is_some());
        let first = rt.state.nav.places()[0].clone();
        assert_eq!(first.at, Where::Changes);
        assert!(matches!(first.detail, Detail::Review { .. } | Detail::None), "{:?}", first.detail);
        let tab = rt.state.model.active_tab().unwrap().id.clone();
        run(&mut rt, "tab.select", json!({ "id": tab }));
        assert!(rt.state.change_front().is_none(), "the real tab is in front");
        run(&mut rt, "nav.back", json!(null));
        assert!(rt.state.change_front().is_some(), "back to the Changes tab");
        run(&mut rt, "nav.forward", json!(null));
        assert!(rt.state.change_front().is_none(), "and forward to the tab");
    }

    #[test]
    fn both_shipped_key_files_bind_back_and_forward_to_chords_nothing_else_has() {
        for (file, text, back, forward) in [("keys.json", include_str!("../../assets/keys.json"), "ctrl-alt-left", "ctrl-alt-right"), ("keys.macos.json", include_str!("../../assets/keys.macos.json"), "cmd-ctrl-left", "cmd-ctrl-right")] {
            let all: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>> = serde_json::from_str(text).unwrap();
            let global = &all["global"];
            assert_eq!(global.get(back).map(String::as_str), Some("nav.back"), "{file}");
            assert_eq!(global.get(forward).map(String::as_str), Some("nav.forward"), "{file}");
            // No other key of any section is the same chord, and the keys have the exact modifiers (the pane keys are Alt or Cmd-Alt, the terminal's word jumps Ctrl).
            for key in [back, forward] {
                let chord = crate::keys::chord_of(key).unwrap();
                let clashes: Vec<(&String, &String)> = all.iter().flat_map(|(section, keys)| keys.keys().map(move |k| (section, k))).filter(|(_, k)| k.as_str() != key && crate::keys::chord_of(k).is_ok_and(|c| c.same_keys(&chord, rune::KeyPlatform::current()))).collect();
                assert!(clashes.is_empty(), "{file}: {key} is also {clashes:?}");
            }
        }
        let map = crate::keys::Keymap::defaults();
        assert!(map.label_for("nav.back").is_some() && map.label_for("nav.forward").is_some(), "the shortcut editor and the tooltips can name them");
        let titles: Vec<String> = ["nav.back", "nav.forward"].iter().map(|a| crate::keyedit::title_of(a)).collect();
        assert_eq!(titles, ["Go back", "Go forward"]);
    }
}
