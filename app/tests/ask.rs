//! Asking the agent about lines, through the real binary headless: scene `change-ask` (Review with two lines selected and the prompt open, a question typed,
//! Claude Code in the second tab) and `change-review`, with key scripts and a press on top, read back from `--tree`. The rules (the message, the agents, what is
//! typed) are held in process by `app/src/change/ask_tests.rs`; this is the keys, the focus and the toast's button in the window as it is drawn. A scene has no
//! core, so what is "typed into the terminal" is recorded and nothing reaches a shell.

use serde_json::{Value, json};

mod common;

struct Tree(Value);

impl Tree {
    fn elements(&self) -> &Vec<Value> {
        self.0["elements"].as_array().expect("a tree with elements")
    }

    fn with_key(&self, key: &str) -> Vec<&Value> {
        self.elements().iter().filter(|e| e["key"] == key).collect()
    }

    fn has(&self, key: &str) -> bool {
        !self.with_key(key).is_empty()
    }

    fn text(&self, key: &str) -> String {
        let found = self.with_key(key);
        assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }

    /// Whether any text on screen holds `words`.
    fn says(&self, words: &str) -> bool {
        self.elements().iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains(words)))
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        let found = self.with_key(key);
        assert!(!found.is_empty(), "no element {key:?}");
        let r = found[0]["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The centre of the first element whose text is `words`.
    fn centre_of(&self, words: &str) -> (f64, f64) {
        let e = self.elements().iter().find(|e| e["text"].as_str() == Some(words) || e["label"].as_str() == Some(words)).unwrap_or_else(|| panic!("no {words:?} on screen"));
        let r = e["rect"].as_array().unwrap();
        (r[0].as_f64().unwrap() + r[2].as_f64().unwrap() / 2.0, r[1].as_f64().unwrap() + r[3].as_f64().unwrap() / 2.0)
    }

    /// The path of the element that has the keyboard, if one has.
    fn focused(&self) -> Option<String> {
        self.elements().iter().find(|e| e["focused"] == true).map(|e| e["path"].as_str().unwrap_or_default().to_owned())
    }

    /// `row N of M`: the footer's position has it as its tooltip.
    fn rows(&self) -> (usize, usize) {
        let found = self.with_key("change-position");
        assert_eq!(found.len(), 1, "one position in the footer");
        let numbers: Vec<usize> = found[0]["help"].as_str().unwrap_or_default().split_whitespace().filter_map(|w| w.parse().ok()).collect();
        (numbers[0], numbers[1])
    }

    /// The ids of the tabs the strip draws as selected.
    fn selected_tabs(&self) -> Vec<String> {
        self.elements().iter().filter(|e| e["role"] == "tab" && e["itemSelected"] == true).filter_map(|e| e["key"].as_str()?.strip_prefix("t-").map(str::to_owned)).collect()
    }

    /// The key of the row the cursor is on.
    fn cursor(&self) -> String {
        let height = self.0["viewport"][1].as_f64().expect("a viewport");
        let marks: Vec<&Value> = self.with_key("cursor").into_iter().filter(|m| m["rect"][1].as_f64().is_some_and(|y| y >= 0.0 && y < height)).collect();
        assert_eq!(marks.len(), 1, "one cursor row on screen");
        marks[0]["path"].as_str().unwrap().rsplit('/').nth(1).unwrap().to_owned()
    }
}

/// A script of timed events, each added a little after the last, so a step has settled before the next.
#[derive(Default)]
struct Script {
    events: Vec<Value>,
    t: f64,
}

/// Seconds between steps: past the 250 ms a held key waits.
const STEP: f64 = 0.4;
const SIZE: &str = "1280x800";

impl Script {
    fn new() -> Script {
        Script { events: Vec::new(), t: 0.3 }
    }

    fn push(&mut self, event: Value) -> &mut Script {
        self.events.push(event);
        self.t += STEP;
        self
    }

    fn key(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name }))
    }

    fn type_text(&mut self, text: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "type", "text": text, "every": 0.03 }));
        self.t += 0.03 * text.chars().count() as f64;
        self
    }

    fn tap_at(&mut self, at: (f64, f64)) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "x": at.0, "y": at.1 }))
    }

    fn wait(&mut self, secs: f64) -> &mut Script {
        self.t += secs;
        self
    }

    /// The scene after the script so far, and the tree it drew (a second after the last step).
    fn tree(&self, scene: &str) -> Tree {
        let dir = common::tmp::Tmp::new("ask");
        let (tree, events) = (dir.join("tree.json"), dir.join("events.json"));
        std::fs::write(&events, serde_json::to_string(&self.events).unwrap()).unwrap();
        let at = (self.t + 1.0).to_string();
        common::run(scene, "dark", &[&"--tree", &tree, &"--script", &events, &"--at", &at, &"--size", &SIZE]);
        Tree(serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap())
    }
}

const ASK: &str = "change-ask";
const REVIEW: &str = "change-review";
const QUESTION: &str = "Why is the section trimmed here and not where it is read?";

#[test]
fn the_prompt_is_a_bar_under_the_diff_with_the_keyboard_the_lines_it_asks_about_and_the_question_typed() {
    let tree = Script::new().tree(ASK);
    assert!(tree.has("change-ask") && tree.has("change-ask-input"));
    assert!(tree.focused().is_some_and(|p| p.contains("change-ask-input")), "the prompt has the keyboard: {:?}", tree.focused());
    let input = tree.elements().iter().find(|e| e["key"] == "input" && e["path"].as_str().is_some_and(|p| p.contains("change-ask-input"))).unwrap();
    assert_eq!(input["text"], QUESTION);
    assert_eq!(input["label"], "Ask the agent about src/review/parse.rs:10-11", "what it asks about, as the field's label");
    assert_eq!(tree.text("change-ask-place"), "src/review/parse.rs:10-11");
    // One row of the card's width, right above the footer, 28 pt of field with 8 pt above and below (the card padding's y).
    let (bar, footer, input) = (tree.rect("change-ask"), tree.rect("change-footer"), tree.rect("change-ask-input"));
    assert_eq!((bar[2], bar[3]), (footer[2], 44.0), "{bar:?}");
    assert!((bar[1] + bar[3] - footer[1]).abs() < 0.5, "the bar ends where the footer starts: {bar:?} {footer:?}");
    assert_eq!(input[3], 28.0);
    assert!(tree.says("Enter types the question into the agent"), "the footer says what Enter does");
}

#[test]
fn enter_types_it_into_the_agent_shows_a_toast_and_gives_the_keys_back_to_the_view() {
    let before = Script::new().tree(ASK).rows();
    let mut s = Script::new();
    s.key("Enter");
    let sent = s.tree(ASK);
    assert!(!sent.has("change-ask"), "the prompt is gone");
    assert!(sent.says("Typed into Claude Code") && sent.says("Show terminal"), "the toast and its button");
    assert!(!sent.says("question copied"));
    assert!(sent.focused().is_none_or(|p| !p.contains("change-ask-input")));
    // The view has the keys at once: j moves the cursor (and stretches the selection that is still there).
    s.key("j");
    assert_eq!(s.tree(ASK).rows(), (before.0 + 1, before.1), "j moved one row, right after Enter");
}

#[test]
fn the_toasts_button_shows_the_terminal_it_was_typed_into_selecting_its_tab() {
    let mut s = Script::new();
    s.key("Enter").wait(1.5);
    let toast = s.tree(ASK);
    assert_eq!(toast.selected_tabs(), ["rundr:changes"], "the Changes tab is selected while the view is in front");
    let at = toast.centre_of("Show terminal");
    s.tap_at(at);
    let after = s.tree(ASK);
    assert_eq!(after.selected_tabs(), ["tab2"], "the tab the agent is in, not the first tab and not the Changes tab");
    assert!(!after.has("change-footer"), "the Change view went behind it");
}

#[test]
fn escape_closes_the_prompt_sends_nothing_and_the_keys_are_the_views_again() {
    let before = Script::new().tree(ASK).rows();
    let mut s = Script::new();
    s.key("Escape");
    let closed = s.tree(ASK);
    assert!(!closed.has("change-ask") && !closed.says("Typed into") && !closed.says("question copied"));
    s.key("k");
    assert_eq!(s.tree(ASK).rows(), (before.0 - 1, before.1), "k moves up one row at once");
}

#[test]
fn a_asks_about_the_cursors_line_or_the_selection_and_says_why_on_a_header() {
    // On the first file's header there is no line: a toast says so and nothing opens.
    let mut s = Script::new();
    s.key("a");
    let none = s.tree(REVIEW);
    assert!(!none.has("change-ask") && none.says("Put the cursor on a line of a hunk"));
    // Down to the first line of the first hunk: the prompt asks about it alone.
    let mut s = Script::new();
    for _ in 0..3 {
        s.key("j");
    }
    s.key("a");
    let line = s.tree(REVIEW);
    assert_eq!(line.text("change-ask-place"), "src/review/parse.rs:7");
    assert!(line.focused().is_some_and(|p| p.contains("change-ask-input")));
    // With two lines selected (V, j) it asks about both; the question is typed, Enter sends it: the space has no agent, so it is copied and the toast says so.
    let mut s = Script::new();
    for _ in 0..3 {
        s.key("j");
    }
    let t = s.t;
    s.push(json!({ "t": t, "type": "key", "name": "V", "shift": true }));
    s.key("j").key("a");
    assert_eq!(s.tree(REVIEW).text("change-ask-place"), "src/review/parse.rs:7-8");
    s.type_text("Is this right?").key("Enter");
    let copied = s.tree(REVIEW);
    assert!(!copied.has("change-ask") && copied.says("No agent in this space \u{b7} question copied"), "nothing to type into: copied");
    assert_eq!(copied.cursor(), "f0.h0.l1", "the cursor is where the selection ended, and the view has the keys");
}
