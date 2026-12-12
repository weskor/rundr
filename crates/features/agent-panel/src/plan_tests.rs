//! What is drawn of an entry, and what the form may send: an agent's file is not trusted.

use std::collections::BTreeMap;

use rundr_show::{Answer, Did, Given};
use serde_json::json;

use super::*;
use crate::fixtures::{self, entry};
use crate::form::Form;

#[test]
fn an_entry_that_fails_the_check_draws_none_of_it() {
    let hostile = [
        // A component the catalog has not, with a prop that would run something if it were honoured.
        json!({ "root": "x", "elements": { "x": { "type": "Script", "props": { "src": "alert(1)" } } } }),
        // A prop the catalog has not on a component it has: a colour is never the agent's to choose.
        json!({ "root": "x", "elements": { "x": { "type": "Button", "props": { "label": "Go", "color": "#ff0000" } } } }),
        // A label with an escape sequence in it.
        json!({ "root": "x", "elements": { "x": { "type": "Button", "props": { "label": "Go\u{1b}[2J" } } } }),
        // A child that is not there.
        json!({ "root": "x", "elements": { "x": { "type": "Stack", "children": ["gone"] } } }),
        json!("a string"),
    ];
    for spec in hostile {
        assert!(matches!(plan(&entry("t1", 1, 0, spec.clone())), Plan::Unshowable), "{spec}");
    }
    assert!(matches!(plan(&entry("t1", 1, 0, fixtures::form())), Plan::Show { .. }));
}

#[test]
fn an_answer_the_spec_cannot_have_is_not_drawn_as_sent() {
    let wrong = [
        // A control the spec has not.
        Answer { element: "nope".into(), event: Did::Press, value: Given::One("fix".into()), values: BTreeMap::new() },
        // A value the Button does not have.
        Answer { element: "go".into(), event: Did::Press, value: Given::One("delete everything".into()), values: fixtures::pressed().values },
        // An option that was not offered.
        Answer { values: BTreeMap::from([("which".to_owned(), Given::One("rm -rf".to_owned())), ("note".to_owned(), Given::One(String::new()))]), ..fixtures::pressed() },
    ];
    for answer in wrong {
        let mut e = entry("t1", 1, 0, fixtures::form());
        e.answer = Some(answer);
        let Plan::Show { answered, .. } = plan(&e) else { panic!("the spec passes") };
        assert!(answered.is_none());
    }
    let mut e = entry("t1", 1, 0, fixtures::form());
    e.answer = Some(fixtures::pressed());
    let Plan::Show { answered: Some(sent), .. } = plan(&e) else { panic!("the answer is the spec's") };
    assert_eq!(sent.label, "Fix the failures");
}

#[test]
fn the_form_sends_what_the_spec_can_have_and_nothing_else() {
    let spec = rundr_show::check_value(fixtures::form()).expect("a spec");
    let mut form = Form::new(1);
    // A single Pick that has to send its own value and has none picked sends nothing; a Button does, with `null` for it.
    assert!(form.answer(&spec, "which").is_none());
    assert_eq!(form.answer(&spec, "go").map(|a| a.values["which"].clone()), Some(Given::Nothing));
    // Text with a control character in it goes without it, so the engine takes it.
    form.pick("which", "app", false);
    form.typed("note").text = "a\u{1b}[31m b\tc".to_owned();
    let answer = form.answer(&spec, "go").expect("an answer");
    assert_eq!(answer.values["note"], Given::One("a[31m b c".to_owned()));
    assert!(answer.check(&spec).is_ok());
    // An option that is not the spec's is never sent, whatever was put in the form.
    form.pick("which", "not an option", false);
    assert!(form.answer(&spec, "go").is_none());
    // Something that is not a control sends nothing.
    assert!(form.answer(&spec, "tests").is_none());
}

#[test]
fn the_send_button_answers_as_a_control_that_has_something_to_send() {
    let spec = rundr_show::check_value(fixtures::multiple()).expect("a spec");
    let mut form = Form::new(1);
    // A `multiple` Pick has a value (the empty list) whatever is ticked, in the spec's order.
    form.pick("which", "app", true);
    form.pick("which", "core", true);
    let sender = form.send_as(&spec).expect("the Pick answers");
    assert_eq!(form.answer(&spec, &sender).map(|a| a.value), Some(Given::Many(vec!["core".into(), "app".into()])));
}

#[test]
fn a_snapshot_is_checked_once_for_each_revision_however_often_it_is_drawn() {
    let entries = [entry("t1", 1, 0, fixtures::form()), entry("t2", 2, 0, fixtures::form())];
    let mut plans = Plans::default();
    assert_eq!(plans.refresh(7, &entries), 2);
    for _ in 0..3 {
        assert_eq!(plans.refresh(7, &entries), 0, "a draw of the same revision checks nothing");
        assert!(matches!(plans.get("t1", 1), Some(Plan::Show { .. })));
    }
    assert!(plans.get("t1", 2).is_none(), "a plan is for the showing it was made from");
    assert_eq!(plans.refresh(8, &entries[..1]), 1);
    assert!(plans.get("t2", 2).is_none(), "and what the snapshot no longer has is gone");
}
