//! The spec's check: a spec is drawn as written or not at all, and what is wrong is said with its place.

use serde_json::{Value, json};

use crate::catalog::CATALOG;
use crate::spec::{Gap, MAX_BYTES, MAX_DEPTH, MAX_ELEMENTS, MAX_ISSUES, MAX_MARKDOWN, MAX_OPTIONS, Part, Tone, check, check_value};

fn form() -> Value {
    json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "props": { "gap": "l" }, "children": ["intro", "which", "note", "go", "stop"] },
            "intro": { "type": "Markdown", "props": { "text": "## Tests\n\n- [x] core\n- [ ] app" } },
            "which": { "type": "Pick", "props": { "label": "Which first?", "options": [{ "value": "core", "label": "Core", "detail": "2 failures" }, "app"] } },
            "note": { "type": "Input", "props": { "label": "Leave out", "multiline": true } },
            "go": { "type": "Button", "props": { "label": "Fix", "tone": "primary" }, "on": { "press": { "action": "answer", "params": { "value": "fix" } } } },
            "stop": { "type": "Button", "props": { "label": "Stop" } }
        }
    })
}

/// The issues of a spec, as lines.
fn issues(spec: Value) -> Vec<String> {
    check_value(spec).err().map(|all| all.iter().map(ToString::to_string).collect()).unwrap_or_default()
}

/// `form()` with one thing changed.
fn with(change: impl FnOnce(&mut Value)) -> Value {
    let mut spec = form();
    change(&mut spec);
    spec
}

#[test]
fn a_spec_that_passes_is_the_tree_it_wrote_with_its_defaults() {
    let spec = check(&form().to_string()).expect("the form passes");
    let Part::Stack { gap, children } = &spec.root().part else { panic!("the root is the Stack") };
    assert_eq!(*gap, Gap::L);
    assert_eq!(children.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(), ["intro", "which", "note", "go", "stop"], "the children in the order written");
    let Part::Pick { options, multiple, .. } = &spec.find("which").unwrap().part else { panic!() };
    assert!(!multiple);
    assert_eq!((options[1].value.as_str(), options[1].label.as_str()), ("app", "app"), "a plain string is the value and the label");
    assert_eq!(spec.find("go").unwrap().part, Part::Button { label: "Fix".into(), tone: Tone::Primary, value: "fix".into() });
    assert_eq!(spec.find("stop").unwrap().part, Part::Button { label: "Stop".into(), tone: Tone::Default, value: "stop".into() }, "a Button with no `on` answers with its key");
    assert!(spec.asks() && spec.has_button());
}

#[test]
fn what_is_wrong_is_refused_with_the_element_and_the_prop_it_is_about() {
    let cases: Vec<(&str, Value, &str)> = vec![
        ("a component the catalog has not", with(|s| s["elements"]["intro"]["type"] = json!("Html")), "elements.intro.type: no component \"Html\""),
        ("a styling prop", with(|s| s["elements"]["go"]["props"]["color"] = json!("#f00")), "elements.go.props.color: no such prop; Button has label, tone"),
        ("a tone that is not a word of the catalog", with(|s| s["elements"]["go"]["props"]["tone"] = json!("red")), "elements.go.props.tone: one of"),
        ("a needed prop left out", with(|s| s["elements"]["note"]["props"] = json!({})), "elements.note.props.label: needed"),
        ("a child that is not there", with(|s| s["elements"]["page"]["children"][1] = json!("nope")), "elements.page.children[1]: no element \"nope\""),
        ("an element in two places", with(|s| s["elements"]["page"]["children"][4] = json!("go")), "elements.page.children[4]: \"go\" has a place already"),
        ("a circle", with(|s| s["elements"]["page"]["children"][0] = json!("page")), "elements.page.children[0]: \"page\" has a place already (it is the root)"),
        ("an element under nothing", with(|s| s["elements"]["lost"] = json!({ "type": "Markdown", "props": { "text": "x" } })), "elements.lost: not under the root"),
        ("children of a control", with(|s| s["elements"]["go"]["children"] = json!(["intro"])), "elements.go.children: Button has no children"),
        ("an action that is not the one", with(|s| s["elements"]["go"]["on"]["press"]["action"] = json!("run")), "elements.go.on.press.action: the one action is \"answer\""),
        ("an event the component has not", with(|s| s["elements"]["intro"]["on"] = json!({ "press": { "action": "answer" } })), "elements.intro.on.press: no such event; Markdown has no events"),
        ("an escape sequence in a label", with(|s| s["elements"]["go"]["props"]["label"] = json!("Fix\u{1b}[31m")), "elements.go.props.label: U+001B is not shown"),
        ("a line break in a label", with(|s| s["elements"]["go"]["props"]["label"] = json!("Fix\nall")), "elements.go.props.label: U+000A is not shown"),
        ("a direction override in Markdown", with(|s| s["elements"]["intro"]["props"]["text"] = json!("safe \u{202e}txt.exe")), "elements.intro.props.text: U+202E is not shown"),
        ("two options with one value", with(|s| s["elements"]["which"]["props"]["options"][1] = json!("core")), "elements.which.props.options[1].value: \"core\" is an earlier option's value too"),
        ("a field json-render has and rundr has not", with(|s| s["state"] = json!({})), "state: no such field"),
        ("a field of an element rundr has not", with(|s| s["elements"]["go"]["visible"] = json!(false)), "elements.go.visible: no such field"),
        ("a root that is not there", with(|s| s["root"] = json!("top")), "root: no element \"top\""),
        ("a key with a path in it", with(|s| s["elements"]["a/b"] = json!({ "type": "Markdown", "props": { "text": "x" } })), "elements.a/b: a key is"),
    ];
    for (what, spec, want) in cases {
        let got = issues(spec);
        assert!(got.iter().any(|line| line.starts_with(want)), "{what}: wanted an issue starting {want:?}, got {got:?}");
    }
}

#[test]
fn everything_wrong_is_said_at_once_up_to_the_limit() {
    let two = issues(with(|s| {
        s["elements"]["go"]["props"]["color"] = json!("red");
        s["elements"]["note"]["props"]["rows"] = json!(4);
    }));
    assert_eq!(two.len(), 2, "{two:?}");
    let mut many = form();
    for i in 0..40 {
        many["elements"][format!("lost{i}")] = json!({ "type": "Markdown", "props": { "text": "x" } });
    }
    assert_eq!(issues(many).len(), MAX_ISSUES);
}

#[test]
fn over_a_limit_is_refused_and_at_it_is_not() {
    let stack = |n: usize| {
        let mut elements = serde_json::Map::new();
        for i in 0..n {
            elements.insert(format!("s{i}"), json!({ "type": "Stack", "children": [format!("s{}", i + 1)] }));
        }
        elements.insert(format!("s{n}"), json!({ "type": "Markdown", "props": { "text": "x" } }));
        json!({ "root": "s0", "elements": elements })
    };
    assert!(issues(stack(MAX_DEPTH - 1)).is_empty(), "the deepest Stack at the limit");
    assert!(issues(stack(MAX_DEPTH))[0].contains("nested deeper"), "one Stack deeper");

    let flat = |n: usize| {
        let mut elements = serde_json::Map::new();
        let keys: Vec<String> = (0..n).map(|i| format!("m{i}")).collect();
        for key in &keys {
            elements.insert(key.clone(), json!({ "type": "Markdown", "props": { "text": "x" } }));
        }
        elements.insert("page".into(), json!({ "type": "Stack", "children": keys }));
        json!({ "root": "page", "elements": elements })
    };
    assert!(issues(flat(MAX_ELEMENTS - 1)).is_empty());
    assert!(issues(flat(MAX_ELEMENTS))[0].starts_with("elements: 201 elements"));

    let text = |bytes: usize| with(|s| s["elements"]["intro"]["props"]["text"] = json!("x".repeat(bytes)));
    assert!(issues(text(MAX_MARKDOWN)).is_empty());
    assert!(issues(text(MAX_MARKDOWN + 1))[0].starts_with("elements.intro.props.text: 32769 bytes"));

    let options = |n: usize| with(|s| s["elements"]["which"]["props"]["options"] = json!((0..n).map(|i| format!("o{i}")).collect::<Vec<_>>()));
    assert!(issues(options(MAX_OPTIONS)).is_empty());
    assert!(issues(options(MAX_OPTIONS + 1))[0].starts_with("elements.which.props.options: 51 options"));

    let big = format!("{{\"root\":\"a\",\"elements\":{{\"a\":{{\"type\":\"Markdown\",\"props\":{{\"text\":\"x\"}}}}}}{}}}", " ".repeat(MAX_BYTES));
    assert!(check(&big).unwrap_err()[0].to_string().starts_with("spec: "), "a spec over its bytes is not read at all");
    assert!(check("{ not json").unwrap_err()[0].to_string().starts_with("spec: not JSON"));
}

/// The catalog is the table the check reads and the text an agent reads: every prop it names with the example it shows passes, a needed prop left out fails, and one left out that is not needed passes.
#[test]
fn the_catalog_s_props_and_examples_are_what_the_check_takes() {
    for component in CATALOG {
        let element = |skip: Option<&str>| {
            let props: serde_json::Map<String, Value> =
                component.props.iter().filter(|p| Some(p.name) != skip).map(|p| (p.name.to_owned(), serde_json::from_str(p.example).unwrap_or_else(|e| panic!("{}.{}'s example is not JSON: {e}", component.name, p.name)))).collect();
            let mut element = json!({ "type": component.name, "props": props });
            if component.children {
                element["children"] = json!(["leaf"]);
            }
            if let Some(event) = component.event {
                element["on"] = json!({ event: { "action": "answer" } });
            }
            element
        };
        let spec = |element: Value| {
            let mut elements = serde_json::Map::new();
            elements.insert("it".into(), element);
            if component.children {
                elements.insert("leaf".into(), json!({ "type": "Markdown", "props": { "text": "x" } }));
            }
            json!({ "root": "it", "elements": elements })
        };
        assert_eq!(issues(spec(element(None))), Vec::<String>::new(), "{} with every prop set to its example", component.name);
        for prop in component.props {
            let got = issues(spec(element(Some(prop.name))));
            if prop.needed {
                assert!(got.iter().any(|line| line.starts_with(&format!("elements.it.props.{}: needed", prop.name))), "{}.{} is needed: {got:?}", component.name, prop.name);
            } else {
                assert_eq!(got, Vec::<String>::new(), "{}.{} may be left out", component.name, prop.name);
            }
        }
    }
}
