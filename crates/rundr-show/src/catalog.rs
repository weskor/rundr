//! The catalog: the components an agent may name and the props of each, as one table. The check allows exactly these names and [`docs`] writes them out for an agent (`rundr show --catalog`, the
//! skill's catalog section), so a component cannot be checked one way and described another.
//!
//! Small on purpose (docs/agent-panel.md, "The catalog"): a component is added when an agent needs it, and each is a view that meets the design system.

use std::fmt::Write as _;

use crate::panels::MIN_SHOW_GAP_MS;
use crate::spec::{MAX_BYTES, MAX_DEPTH, MAX_DETAIL, MAX_ELEMENTS, MAX_INPUT, MAX_LABEL, MAX_MARKDOWN, MAX_OPTIONS, MAX_VALUE};

/// Which component: what the check and a view match on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Stack,
    Markdown,
    Button,
    Pick,
    Input,
}

/// One prop of a component.
#[derive(Debug)]
pub struct Prop {
    pub name: &'static str,
    /// What it holds, in the words an agent reads.
    pub holds: &'static str,
    pub needed: bool,
    /// A value that passes the check, as JSON: what the docs show and what the catalog's own test sets.
    pub example: &'static str,
}

/// One component of the catalog.
#[derive(Debug)]
pub struct Component {
    pub kind: Kind,
    /// Its name in a spec's `type`.
    pub name: &'static str,
    pub about: &'static str,
    pub props: &'static [Prop],
    /// Whether it has children (only the container has).
    pub children: bool,
    /// Its one event, when it is a control.
    pub event: Option<&'static str>,
}

impl Component {
    /// Its props' names, for an issue's words.
    pub fn prop_names(&self) -> String {
        self.props.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
    }
}

const fn prop(name: &'static str, holds: &'static str, needed: bool, example: &'static str) -> Prop {
    Prop { name, holds, needed, example }
}

pub const CATALOG: &[Component] = &[
    Component {
        kind: Kind::Stack,
        name: "Stack",
        about: "The container: its children one under another. The root is usually one.",
        props: &[prop("gap", "the space between the children: \"s\", \"m\" (the default) or \"l\"", false, "\"m\"")],
        children: true,
        event: None,
    },
    Component {
        kind: Kind::Markdown,
        name: "Markdown",
        about: "Text: headings, lists, task lists, tables, code and links. A ```mermaid fence is drawn as a diagram (a flowchart, a sequence diagram and the other kinds rundr draws; one that does not read stays code). Everything you only want read goes here.",
        props: &[prop("text", "the Markdown", true, "\"## Tests\\n\\n| Suite | Result |\\n|---|---|\\n| core | pass |\"")],
        children: false,
        event: None,
    },
    Component {
        kind: Kind::Button,
        name: "Button",
        about: "A press answers with the button's value (its key, unless `on.press.params.value` gives another) and the value of every Pick and Input.",
        props: &[
            prop("label", "what the button says", true, "\"Fix the failures\""),
            prop("tone", "\"default\", \"primary\" (the one you suggest) or \"danger\" (it destroys something)", false, "\"primary\""),
        ],
        children: false,
        event: Some("press"),
    },
    Component {
        kind: Kind::Pick,
        name: "Pick",
        about: "A choice among options: one, or several with `multiple`. Its value is the option's `value` (a list of them with `multiple`).",
        props: &[
            prop("label", "the question", false, "\"Which first?\""),
            prop("options", "1 to 50 of { \"value\", \"label\", \"detail\" } (`label` and `detail` may be left out), or plain strings", true, "[{ \"value\": \"core\", \"label\": \"core\", \"detail\": \"2 failures\" }, \"app\"]"),
            prop("multiple", "true: any number may be picked", false, "false"),
        ],
        children: false,
        event: Some("submit"),
    },
    Component {
        kind: Kind::Input,
        name: "Input",
        about: "Text the person types. Its value is the text.",
        props: &[
            prop("label", "the question", true, "\"Anything to leave out?\""),
            prop("placeholder", "what an empty field shows", false, "\"a path, a test name\""),
            prop("multiline", "true: several lines", false, "false"),
        ],
        children: false,
        event: Some("submit"),
    },
];

/// The component a spec's `type` names.
pub fn component(name: &str) -> Option<&'static Component> {
    CATALOG.iter().find(|c| c.name == name)
}

/// Every component's name, for an issue's words.
pub fn names() -> String {
    CATALOG.iter().map(|c| c.name).collect::<Vec<_>>().join(", ")
}

/// What an agent reads before it writes a spec: the shape, each component with its props, the answer and the limits.
pub fn docs() -> String {
    let mut out = String::from(
        "A spec is JSON: `root` (the key of one element) and `elements` (every element by its key).\n\
         An element is { \"type\", \"props\", \"children\", \"on\" }; only a Stack has `children` (keys of other elements); every element is under the root, once.\n\
         No prop takes a colour, a size, a font or HTML: what you name is drawn in the window's own style.\n\n\
         Components:\n",
    );
    for c in CATALOG {
        let _ = writeln!(out, "\n{}: {}", c.name, c.about);
        for p in c.props {
            let _ = writeln!(out, "  {}{}: {}. Example: {}", p.name, if p.needed { " (needed)" } else { "" }, p.holds, p.example);
        }
        if let Some(event) = c.event {
            let _ = writeln!(out, "  event: {event} (answers by itself; `\"on\": {{ \"{event}\": {{ \"action\": \"answer\" }} }}` says the same)");
        }
    }
    let _ = write!(
        out,
        "\nThe answer is one JSON object, once for each spec you show:\n\
         {{ \"element\": \"go\", \"event\": \"press\", \"value\": \"fix\", \"values\": {{ \"which\": \"core\", \"note\": \"\" }} }}\n\
         `element` is the control that sent it, `value` its value, `values` the value of every Pick and Input (null where nothing was picked).\n\
         A spec with a Pick or an Input and no Button gets a Send button from the window.\n\n\
         Limits (over one, the spec is refused with the element and the prop named; nothing is cut short):\n\
         a spec {MAX_BYTES} bytes, {MAX_ELEMENTS} elements, {MAX_DEPTH} deep; Markdown {MAX_MARKDOWN} bytes; a label {MAX_LABEL} characters, a detail {MAX_DETAIL}, a value {MAX_VALUE};\n\
         a Pick {MAX_OPTIONS} options; typed text {MAX_INPUT} bytes. A key is 1 to 64 of a-z, A-Z, 0-9, - and _.\n\
         A terminal may show again {MIN_SHOW_GAP_MS} ms after it showed last (sooner is refused: put what you have to show in one spec).\n\
         A label is one line of plain text; no text may hold control or direction-override characters.\n",
    );
    out
}
