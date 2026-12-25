//! What the window adds to the pending closes (`rundr_shell::closing`'s own tests hold the rest): the question a space's close still asks, and the keys a pane that is away does not get.

use crate::state::{Host, Rundr};
use rune::Tx;
use rundr_core::{fake, model::Tab};
use serde_json::{Value, json};

/// A window made live by a scene, over a fake core that runs `t1` and `t2` (the panes `p1` and `p2` of the tab `tab1` of the space `sp1`).
fn world() -> (Rundr, fake::Fake, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new("closed");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    (crate::scenes::table().iter().find(|(n, _)| *n == "automations-empty").expect("the scene").1)(&mut s);
    let (core, fake) = fake::start(fake::Options::default()).expect("a fake core");
    (s.link.core, s.model) = (Some(core), Default::default());
    s.link.documents.entry(String::new()).or_default().available = true;
    s.model.add_space("sp1", "one", "/work", Tab::new("tab1", "a", "p1", "t1"));
    s.model.split("p1", rundr_core::layout::Axis::Row, "p2", "t2");
    for a in ["t1", "t2"] { fake.add_terminal(a, &["sh"], "/work", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" })) }
    s.known.live = rundr_core::listing::shape_listing(&fake.live());
    (s, fake, home)
}

fn run(s: &mut Rundr, name: &str, person: bool, args: Value) -> Value {
    s.run_as(name, args, person, &mut Tx::default())
}

#[test]
fn a_space_still_asks_first_and_a_script_must_say_it_is_sure() {
    let (mut s, _fake, _home) = world();
    assert_eq!(run(&mut s, "space.close", true, json!({ "id": "sp1" }))["error"], Value::Null);
    assert!(s.model.space("sp1").is_some() && s.model.closed.items().is_empty(), "the question comes first: nothing is closed");
    assert!(run(&mut s, "space.close", false, json!({ "id": "sp1" }))["error"].is_string());
    run(&mut s, "space.close", true, json!({ "id": "sp1", "confirmed": true }));
    assert!(s.model.space("sp1").is_none() && s.model.closed.items().len() == 1, "closed, and held");
}

#[test]
fn closing_the_other_tabs_asks_first_and_keeps_the_one_it_was_asked_of() {
    let (mut s, _fake, _home) = world();
    run(&mut s, "tab.close_others", true, json!({ "id": "tab1", "confirmed": true }));
    assert_eq!(s.model.space("sp1").map(|sp| sp.tabs.len()), Some(1), "alone, the tab and its space stay");
    let sp = s.model.spaces.iter_mut().find(|sp| sp.id == "sp1").unwrap();
    sp.tabs.extend([Tab::new("tab2", "b", "p3", "t3"), Tab::new("tab3", "c", "p4", "t4")]);
    let tabs = |s: &Rundr| s.model.space("sp1").map(|sp| sp.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>());
    run(&mut s, "tab.close_others", true, json!({ "id": "tab2" }));
    assert_eq!(tabs(&s).unwrap().len(), 3, "the question comes first: nothing is closed");
    assert!(run(&mut s, "tab.close_others", false, json!({ "id": "tab2" }))["error"].is_string());
    run(&mut s, "tab.close_others", true, json!({ "id": "tab2", "confirmed": true }));
    assert_eq!((tabs(&s), s.model.closed.items().len()), (Some(vec!["tab2".to_owned()]), 2), "only the others, each held for an undo");
}

#[test]
fn a_restored_pane_got_no_key_that_was_typed_while_it_was_away() {
    let (mut s, fake, _home) = world();
    s.sync_terms();
    assert!(s.panes.terms.contains_key("p2"), "the pane has its terminal slot");
    run(&mut s, "pane.close", true, json!({ "pane": "p2" }));
    s.sync_terms();
    assert!(!s.panes.terms.contains_key("p2"), "away, it has no slot to type into");
    s.terminal_input("p2", b"echo hi\n");
    run(&mut s, "closed.reopen", true, json!({}));
    s.sync_terms();
    assert!(s.panes.terms.contains_key("p2") && fake.typed("t2").is_empty(), "nothing reached it");
}

#[test]
fn an_undo_gives_the_restored_pane_the_keyboard_also_from_a_floating_pane_that_held_it() {
    let (mut s, _fake, _home) = world();
    run(&mut s, "pane.float", true, json!({ "pane": "p1" }));
    run(&mut s, "pane.close", true, json!({ "pane": "p2" }));
    assert_eq!(s.float_keys(), Some("p1"), "the card holds the keys");
    run(&mut s, "closed.reopen", true, json!({}));
    assert_eq!((s.float_keys(), s.model.focused_pane().as_deref()), (None, Some("p2")));
}
