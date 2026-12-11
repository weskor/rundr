//! The answer's check: only what a person could have given to this spec is taken.

use std::collections::BTreeMap;

use serde_json::json;

use crate::answer::{Answer, Did, Given, clean_typed};
use crate::spec::{Checked, MAX_INPUT, check_value};

fn spec() -> Checked {
    check_value(json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "children": ["which", "many", "note", "go"] },
            "which": { "type": "Pick", "props": { "options": ["core", "app"] } },
            "many": { "type": "Pick", "props": { "options": ["a", "b", "c"], "multiple": true } },
            "note": { "type": "Input", "props": { "label": "Note" } },
            "go": { "type": "Button", "props": { "label": "Go" }, "on": { "press": { "action": "answer", "params": { "value": "fix" } } } }
        }
    }))
    .expect("the form passes")
}

fn one(s: &str) -> Given {
    Given::One(s.to_owned())
}

fn values(which: Given, many: &[&str], note: &str) -> BTreeMap<String, Given> {
    BTreeMap::from([("which".to_owned(), which), ("many".to_owned(), Given::Many(many.iter().map(|s| (*s).to_owned()).collect())), ("note".to_owned(), one(note))])
}

fn press(values: BTreeMap<String, Given>) -> Answer {
    Answer { element: "go".into(), event: Did::Press, value: one("fix"), values }
}

#[test]
fn an_answer_the_form_can_have_is_taken_and_reads_as_the_agent_is_told() {
    let answer = press(values(Given::Nothing, &["a", "c"], "not the slow ones"));
    assert_eq!(answer.check(&spec()), Ok(()));
    assert_eq!(serde_json::to_value(&answer).unwrap(), json!({ "element": "go", "event": "press", "value": "fix", "values": { "many": ["a", "c"], "note": "not the slow ones", "which": null } }));
    assert_eq!(serde_json::from_value::<Answer>(serde_json::to_value(&answer).unwrap()).unwrap(), answer, "and reads back as it was");
    let submit = Answer { element: "which".into(), event: Did::Submit, value: one("app"), values: values(one("app"), &[], "") };
    assert_eq!(submit.check(&spec()), Ok(()));
}

#[test]
fn what_the_form_cannot_have_is_refused() {
    let cases: Vec<(&str, Answer)> = vec![
        ("a Button's value that is not the spec's", Answer { value: one("delete"), ..press(values(Given::Nothing, &[], "")) }),
        ("an option that was not offered", press(values(one("web"), &[], ""))),
        ("several of a Pick that takes one", press(BTreeMap::from([("which".to_owned(), Given::Many(vec!["core".into(), "app".into()])), ("many".to_owned(), Given::Many(vec![])), ("note".to_owned(), one(""))]))),
        ("an option picked twice", press(values(Given::Nothing, &["a", "a"], ""))),
        ("a control left out", press(BTreeMap::from([("which".to_owned(), Given::Nothing), ("note".to_owned(), one(""))]))),
        ("a value for something that is not a field", { let mut v = values(Given::Nothing, &[], ""); v.insert("go".into(), one("fix")); press(v) }),
        ("an escape sequence in typed text", press(values(Given::Nothing, &[], "x\u{1b}[2J"))),
        ("a line break in an Input of one line", press(values(Given::Nothing, &[], "a\nb"))),
        ("typed text over its limit", press(values(Given::Nothing, &[], &"x".repeat(MAX_INPUT + 1)))),
        ("a submit of a Button", Answer { event: Did::Submit, ..press(values(Given::Nothing, &[], "")) }),
        ("a single Pick submitted with nothing picked", Answer { element: "which".into(), event: Did::Submit, value: Given::Nothing, values: values(Given::Nothing, &[], "") }),
        ("a Pick whose value and whose entry differ", Answer { element: "which".into(), event: Did::Submit, value: one("app"), values: values(one("core"), &[], "") }),
        ("an element that is not a control", Answer { element: "page".into(), event: Did::Press, value: one("page"), values: values(Given::Nothing, &[], "") }),
    ];
    let spec = spec();
    for (what, answer) in cases {
        assert!(answer.check(&spec).is_err(), "{what} was taken");
    }
}

#[test]
fn typed_text_is_cleaned_to_what_the_check_takes() {
    assert_eq!(clean_typed("a\tb\r\nc\u{1b}[31m \u{202e}d", false), "a b c[31m d");
    assert_eq!(clean_typed("a\r\nb", true), "a\nb");
    let long = clean_typed(&"é".repeat(MAX_INPUT), false);
    assert_eq!(long.len(), MAX_INPUT, "cut at a character, at the limit");
    assert_eq!(press(values(Given::Nothing, &[], &long)).check(&spec()), Ok(()), "what the cleaning gives passes the check");
}
