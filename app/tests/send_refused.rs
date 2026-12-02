//! A send of the person's own that was not typed, through the real binary headless: each scene is Review with Claude Code in the second tab and the question asked for, in a state the delivery machine
//! will not type into (`scenes/send.rs`). What it holds: nothing was typed (the question is on the dialog, not on the agent's line), the dialog says what rundr sees in plain words, its Cancel is the
//! button that has the keyboard, "Copy instead" is the one filled button, and "Type anyway" is there only where rundr cannot tell what the terminal is, not where the agent asks something or text is on
//! the line. Rules are held in process by `requests/send_tests.rs`.

use serde_json::Value;

mod common;

/// `(scene, what the title says, whether "Type anyway" is offered)`.
const SCENES: &[(&str, &str, bool)] = &[
    ("send-refused-asking", "is asking you to choose", false),
    ("send-refused-blocked", "is asking for permission", false),
    ("send-refused-draft", "There is already text on the input line", false),
    ("send-refused-unknown", "rundr cannot tell what this terminal is doing", true),
    ("send-refused-shell", "This terminal is not a known agent", true),
];

fn tree(scene: &str, theme: &str) -> Value {
    let dir = common::tmp::Tmp::new(&format!("send-refused-{scene}-{theme}"));
    let file = dir.join("tree.json");
    common::run(scene, theme, &[&"--tree", &file, &"--size", &"1280x800"]);
    serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
}

fn elements(tree: &Value) -> &Vec<Value> {
    tree["elements"].as_array().expect("a tree with elements")
}

fn has(tree: &Value, key: &str) -> bool {
    elements(tree).iter().any(|e| e["key"] == key)
}

fn says(tree: &Value, words: &str) -> bool {
    elements(tree).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains(words)))
}

#[test]
fn a_send_that_was_not_typed_says_what_rundr_sees_and_offers_what_can_be_done_in_both_themes() {
    for (scene, title, anyway) in SCENES {
        for theme in ["dark", "light"] {
            let t = tree(scene, theme);
            assert!(has(&t, "send-refused-body") && has(&t, "send-refused-detail"), "{scene} {theme}: the dialog");
            assert!(says(&t, title), "{scene} {theme}: the title says {title:?}");
            assert!(says(&t, "Why is the section trimmed here"), "{scene} {theme}: the text that was not typed is shown");
            assert!(has(&t, "send-refused-copy") && has(&t, "send-refused-cancel"), "{scene} {theme}: copy and cancel");
            assert_eq!(has(&t, "send-refused-anyway"), *anyway, "{scene} {theme}: Type anyway only where rundr cannot tell");
            assert!(elements(&t).iter().any(|e| e["focused"] == true && e["path"].as_str().is_some_and(|p| p.contains("send-refused-cancel"))), "{scene} {theme}: Cancel has the keyboard, so Enter types nothing");
            assert!(!says(&t, "Typed into"), "{scene} {theme}: no toast says it was typed");
        }
    }
}

#[test]
fn an_agent_that_does_not_report_gets_the_one_sentence_of_what_to_do() {
    let t = tree("send-refused-unknown", "dark");
    assert!(has(&t, "send-refused-hint") && says(&t, "There is no installer in rundr for this: Claude Code"), "the dialog says what to do");
}
