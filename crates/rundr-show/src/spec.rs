//! A spec and its check. The shape is json-render's (`root`, a flat `elements` map, `children` by key, `on` for events), so a model that writes those writes these; the components and their
//! props are rundr's own ([`crate::catalog`]).
//!
//! [`check`] reads the JSON by hand, not through derived types, so that an issue can name the place (`elements.go.props.tone`) and say what belongs there, and so that everything wrong is
//! said at once (up to [`MAX_ISSUES`]). Nothing is repaired and nothing is cut short: a spec is drawn as written or not at all.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value};

use crate::catalog::{self, Component, Kind};

/// A spec's bytes, as sent.
pub const MAX_BYTES: usize = 64 * 1024;
pub const MAX_ELEMENTS: usize = 200;
/// How deep a Stack may be nested: the root is 1.
pub const MAX_DEPTH: usize = 12;
/// One Markdown element's text, in bytes.
pub const MAX_MARKDOWN: usize = 32 * 1024;
/// A label, a placeholder or an option's label, in characters.
pub const MAX_LABEL: usize = 200;
/// An option's detail, in characters.
pub const MAX_DETAIL: usize = 500;
/// A Button's or an option's value, in characters.
pub const MAX_VALUE: usize = 200;
pub const MAX_OPTIONS: usize = 50;
/// What a person types into an Input, in bytes.
pub const MAX_INPUT: usize = 4 * 1024;
/// How many issues one check says: an agent fixes these and asks again.
pub const MAX_ISSUES: usize = 20;

/// One thing wrong with a spec: where, and what belongs there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// The place, as a path into the JSON: `elements.t1.props.options[3].value`.
    pub at: String,
    pub what: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.what)
    }
}

/// The space between a Stack's children: a word, which a view turns into a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    S,
    M,
    L,
}

/// What a Button is for: a word, which a view turns into a button style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Default,
    Primary,
    Danger,
}

/// One option of a Pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub detail: Option<String>,
}

/// A component with its props, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Stack { gap: Gap, children: Vec<Node> },
    Markdown { text: String },
    Button { label: String, tone: Tone, value: String },
    Pick { label: Option<String>, options: Vec<Choice>, multiple: bool },
    Input { label: String, placeholder: Option<String>, multiline: bool },
}

/// One element of a checked spec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub key: String,
    pub part: Part,
}

impl Node {
    pub fn kind(&self) -> Kind {
        match self.part {
            Part::Stack { .. } => Kind::Stack,
            Part::Markdown { .. } => Kind::Markdown,
            Part::Button { .. } => Kind::Button,
            Part::Pick { .. } => Kind::Pick,
            Part::Input { .. } => Kind::Input,
        }
    }

    /// A Button, a Pick or an Input: what a person can answer with.
    pub fn is_control(&self) -> bool {
        matches!(self.kind(), Kind::Button | Kind::Pick | Kind::Input)
    }

    fn walk<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        if let Part::Stack { children, .. } = &self.part {
            for child in children {
                child.walk(out);
            }
        }
    }
}

/// A spec that passed every check. Only [`check`] and [`check_value`] make one, so holding one is the proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    root: Node,
    json: Value,
}

impl Checked {
    pub fn root(&self) -> &Node {
        &self.root
    }

    /// The spec as it was sent: what a snapshot keeps, to be checked again by its reader.
    pub fn json(&self) -> &Value {
        &self.json
    }

    /// Every element, a parent before its children, in the order they are drawn.
    pub fn nodes(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        self.root.walk(&mut out);
        out
    }

    pub fn find(&self, key: &str) -> Option<&Node> {
        self.nodes().into_iter().find(|n| n.key == key)
    }

    /// Whether it has a control: a spec that asks something.
    pub fn asks(&self) -> bool {
        self.nodes().iter().any(|n| n.is_control())
    }

    /// Whether it has a Button; a spec that asks without one is given a Send button by the view.
    pub fn has_button(&self) -> bool {
        self.nodes().iter().any(|n| n.kind() == Kind::Button)
    }
}

/// The spec in `src`, checked: the tree, or everything wrong with it.
pub fn check(src: &str) -> Result<Checked, Vec<Issue>> {
    if src.len() > MAX_BYTES {
        return Err(vec![issue("spec", format!("{} bytes; a spec is at most {MAX_BYTES}", src.len()))]);
    }
    let json: Value = serde_json::from_str(src).map_err(|e| vec![issue("spec", format!("not JSON: {e}"))])?;
    check_value(json)
}

/// The same for JSON that is already read (a snapshot's entry): its size is its reader's to bound.
pub fn check_value(json: Value) -> Result<Checked, Vec<Issue>> {
    let mut issues = Issues(Vec::new());
    match read(&json, &mut issues) {
        Some(root) if issues.0.is_empty() => Ok(Checked { root, json }),
        _ => Err(issues.0),
    }
}

fn issue(at: impl Into<String>, what: impl Into<String>) -> Issue {
    Issue { at: at.into(), what: what.into() }
}

struct Issues(Vec<Issue>);

impl Issues {
    fn add(&mut self, at: impl Into<String>, what: impl Into<String>) {
        if self.0.len() < MAX_ISSUES {
            self.0.push(issue(at, what));
        }
    }
}

/// Where an element already is, for the words of "it has one place".
enum Place {
    Root,
    Under(String),
}

/// The tree under `root`. `None` only with an issue said.
fn read(json: &Value, issues: &mut Issues) -> Option<Node> {
    let Some(top) = json.as_object() else {
        issues.add("spec", "an object with `root` and `elements`");
        return None;
    };
    for field in top.keys() {
        if field != "root" && field != "elements" {
            issues.add(field.as_str(), "no such field; a spec has `root` and `elements`");
        }
    }
    let Some(root) = top.get("root").and_then(Value::as_str) else {
        issues.add("root", "needed: the key of the element everything is under (a string)");
        return None;
    };
    let Some(elements) = top.get("elements").and_then(Value::as_object) else {
        issues.add("elements", "needed: an object, every element by its key");
        return None;
    };
    if elements.len() > MAX_ELEMENTS {
        issues.add("elements", format!("{} elements; at most {MAX_ELEMENTS}", elements.len()));
        return None;
    }
    for key in elements.keys() {
        if !key_ok(key) {
            issues.add(format!("elements.{key}"), "a key is 1 to 64 of a-z, A-Z, 0-9, - and _");
        }
    }
    let Some((root, _)) = elements.get_key_value(root) else {
        issues.add("root", format!("no element {root:?}"));
        return None;
    };
    let mut placed: BTreeMap<&str, Place> = BTreeMap::new();
    placed.insert(root.as_str(), Place::Root);
    let node = element(root, elements, 1, &mut placed, issues);
    for key in elements.keys() {
        if !placed.contains_key(key.as_str()) {
            issues.add(format!("elements.{key}"), "not under the root: no element has it as a child");
        }
    }
    if node.is_none() && issues.0.is_empty() {
        issues.add("root", "could not be read");
    }
    node
}

fn key_ok(key: &str) -> bool {
    (1..=64).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// One element and what is under it. `None` only with an issue said.
fn element<'a>(key: &'a str, all: &'a Map<String, Value>, depth: usize, placed: &mut BTreeMap<&'a str, Place>, issues: &mut Issues) -> Option<Node> {
    let at = format!("elements.{key}");
    let Some(el) = all.get(key).and_then(Value::as_object) else {
        issues.add(at, "an object with `type` and `props`");
        return None;
    };
    for field in el.keys() {
        if !matches!(field.as_str(), "type" | "props" | "children" | "on") {
            issues.add(format!("{at}.{field}"), "no such field; an element has `type`, `props`, `children` and `on`");
        }
    }
    let Some(kind) = el.get("type").and_then(Value::as_str) else {
        issues.add(format!("{at}.type"), format!("needed: one of {}", catalog::names()));
        return None;
    };
    let Some(component) = catalog::component(kind) else {
        issues.add(format!("{at}.type"), format!("no component {kind:?}; the catalog has {}", catalog::names()));
        return None;
    };
    let none = Map::new();
    let map = match el.get("props") {
        None => &none,
        Some(Value::Object(map)) => map,
        Some(_) => {
            issues.add(format!("{at}.props"), "an object");
            &none
        }
    };
    for name in map.keys() {
        if !component.props.iter().any(|p| p.name == name) {
            issues.add(format!("{at}.props.{name}"), format!("no such prop; {} has {}", component.name, component.prop_names()));
        }
    }
    let children = children(&at, el, component, all, depth, placed, issues);
    let given = handler(&at, el.get("on"), component, issues);
    let prefix = format!("{at}.props");
    let props = Props { at: &prefix, map };
    let part = match component.kind {
        Kind::Stack => Part::Stack { gap: props.word("gap", &[("s", Gap::S), ("m", Gap::M), ("l", Gap::L)], Gap::M, issues), children },
        Kind::Markdown => Part::Markdown { text: props.need("text", MAX_MARKDOWN, true, issues)? },
        Kind::Button => Part::Button {
            tone: props.word("tone", &[("default", Tone::Default), ("primary", Tone::Primary), ("danger", Tone::Danger)], Tone::Default, issues),
            value: given.unwrap_or_else(|| key.to_owned()),
            label: props.need("label", MAX_LABEL, false, issues)?,
        },
        Kind::Pick => Part::Pick { label: props.opt("label", MAX_LABEL, false, issues), multiple: props.flag("multiple", issues), options: options(&props, issues)? },
        Kind::Input => Part::Input {
            placeholder: props.opt("placeholder", MAX_LABEL, false, issues),
            multiline: props.flag("multiline", issues),
            label: props.need("label", MAX_LABEL, false, issues)?,
        },
    };
    Some(Node { key: key.to_owned(), part })
}

/// A Stack's children, each read in turn; for the others, that they have none.
fn children<'a>(at: &str, el: &'a Map<String, Value>, component: &Component, all: &'a Map<String, Value>, depth: usize, placed: &mut BTreeMap<&'a str, Place>, issues: &mut Issues) -> Vec<Node> {
    let here = format!("{at}.children");
    let list: &[Value] = match el.get("children") {
        None => &[],
        Some(Value::Array(list)) => list,
        Some(_) => {
            issues.add(here, "a list of element keys");
            return Vec::new();
        }
    };
    if !component.children {
        if !list.is_empty() {
            issues.add(here, format!("{} has no children; only a Stack has", component.name));
        }
        return Vec::new();
    }
    if list.is_empty() {
        issues.add(here, "needed: a Stack has at least one child");
        return Vec::new();
    }
    if depth >= MAX_DEPTH {
        issues.add(here, format!("nested deeper than {MAX_DEPTH}"));
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, child) in list.iter().enumerate() {
        let here = format!("{at}.children[{i}]");
        let Some(name) = child.as_str() else {
            issues.add(here, "an element's key (a string)");
            continue;
        };
        let Some((child, _)) = all.get_key_value(name) else {
            issues.add(here, format!("no element {name:?}"));
            continue;
        };
        if let Some(place) = placed.get(child.as_str()) {
            let first = match place {
                Place::Root => "it is the root".to_owned(),
                Place::Under(parent) => format!("it is under {parent}"),
            };
            issues.add(here, format!("{name:?} has a place already ({first}); an element is in one place"));
            continue;
        }
        placed.insert(child.as_str(), Place::Under(at.to_owned()));
        if let Some(node) = element(child, all, depth + 1, placed, issues) {
            out.push(node);
        }
    }
    out
}

/// `on`: the component's own event with the one action. What comes back is the value a Button's `params` give, when they give one.
fn handler(at: &str, on: Option<&Value>, component: &Component, issues: &mut Issues) -> Option<String> {
    let on = match on? {
        Value::Object(on) => on,
        _ => {
            issues.add(format!("{at}.on"), "an object: an event and what it does");
            return None;
        }
    };
    let mut value = None;
    for (event, handler) in on {
        let here = format!("{at}.on.{event}");
        if component.event != Some(event.as_str()) {
            let has = match component.event {
                Some(own) => format!("{} has one event: {own}", component.name),
                None => format!("{} has no events", component.name),
            };
            issues.add(here, format!("no such event; {has}"));
            continue;
        }
        let Some(handler) = handler.as_object() else {
            issues.add(here, "an object: { \"action\": \"answer\" }");
            continue;
        };
        for field in handler.keys() {
            if field != "action" && field != "params" {
                issues.add(format!("{here}.{field}"), "no such field; a handler has `action` and `params`");
            }
        }
        if handler.get("action").and_then(Value::as_str) != Some("answer") {
            issues.add(format!("{here}.action"), "the one action is \"answer\": it sends the value back to you");
        }
        match handler.get("params") {
            None => {}
            Some(Value::Object(params)) if component.kind == Kind::Button => {
                for name in params.keys() {
                    if name != "value" {
                        issues.add(format!("{here}.params.{name}"), "no such param; `answer` takes `value`");
                    }
                }
                if let Some(v) = params.get("value") {
                    match line(v, MAX_VALUE, false) {
                        Ok(v) => value = Some(v),
                        Err(what) => issues.add(format!("{here}.params.value"), what),
                    }
                }
            }
            Some(Value::Object(_)) => issues.add(format!("{here}.params"), format!("a {}'s answer is what the person gave; only a Button's has `params`", component.name)),
            Some(_) => issues.add(format!("{here}.params"), "an object"),
        }
    }
    value
}

/// A Pick's options. `None` only with an issue said.
fn options(props: &Props<'_>, issues: &mut Issues) -> Option<Vec<Choice>> {
    let at = props.path("options");
    let Some(list) = props.map.get("options") else {
        issues.add(at, format!("needed: the choices, 1 to {MAX_OPTIONS}"));
        return None;
    };
    let Some(list) = list.as_array() else {
        issues.add(at, "a list of { \"value\", \"label\" } or of strings");
        return None;
    };
    if list.is_empty() || list.len() > MAX_OPTIONS {
        issues.add(at, format!("{} options; a Pick has 1 to {MAX_OPTIONS}", list.len()));
        return None;
    }
    let mut out = Vec::new();
    let mut values = BTreeSet::new();
    for (i, option) in list.iter().enumerate() {
        let here = format!("{at}[{i}]");
        let choice = match option {
            Value::String(_) => match line(option, MAX_VALUE, false) {
                Ok(text) => Some(Choice { value: text.clone(), label: text, detail: None }),
                Err(what) => {
                    issues.add(here.clone(), what);
                    None
                }
            },
            Value::Object(map) => {
                for name in map.keys() {
                    if !matches!(name.as_str(), "value" | "label" | "detail") {
                        issues.add(format!("{here}.{name}"), "no such field; an option has `value`, `label` and `detail`");
                    }
                }
                let option = Props { at: &here, map };
                let label = option.opt("label", MAX_LABEL, false, issues);
                let detail = option.opt("detail", MAX_DETAIL, false, issues);
                option.need("value", MAX_VALUE, false, issues).map(|value| Choice { label: label.unwrap_or_else(|| value.clone()), value, detail })
            }
            _ => {
                issues.add(here.clone(), "a { \"value\", \"label\" } or a string");
                None
            }
        };
        if let Some(choice) = choice {
            if values.insert(choice.value.clone()) {
                out.push(choice);
            } else {
                issues.add(format!("{here}.value"), format!("{:?} is an earlier option's value too", choice.value));
            }
        }
    }
    (out.len() == list.len()).then_some(out)
}

/// An object's fields read as props, each issue under `at`.
struct Props<'a> {
    at: &'a str,
    map: &'a Map<String, Value>,
}

impl Props<'_> {
    fn path(&self, name: &str) -> String {
        format!("{}.{name}", self.at)
    }

    /// Text that may be left out. `None` when it is, and (with an issue) when it is not text that may be shown.
    fn opt(&self, name: &str, max: usize, lines: bool, issues: &mut Issues) -> Option<String> {
        match line(self.map.get(name)?, max, lines) {
            Ok(text) => Some(text),
            Err(what) => {
                issues.add(self.path(name), what);
                None
            }
        }
    }

    /// Text that must be there. `None` only with an issue said.
    fn need(&self, name: &str, max: usize, lines: bool, issues: &mut Issues) -> Option<String> {
        if !self.map.contains_key(name) {
            issues.add(self.path(name), "needed");
            return None;
        }
        self.opt(name, max, lines, issues)
    }

    fn flag(&self, name: &str, issues: &mut Issues) -> bool {
        match self.map.get(name) {
            None => false,
            Some(Value::Bool(on)) => *on,
            Some(_) => {
                issues.add(self.path(name), "true or false");
                false
            }
        }
    }

    fn word<T: Copy>(&self, name: &str, words: &[(&str, T)], default: T, issues: &mut Issues) -> T {
        let Some(given) = self.map.get(name) else { return default };
        match words.iter().find(|(word, _)| given.as_str() == Some(*word)) {
            Some((_, value)) => *value,
            None => {
                issues.add(self.path(name), format!("one of {}", words.iter().map(|(w, _)| format!("{w:?}")).collect::<Vec<_>>().join(", ")));
                default
            }
        }
    }
}

/// Text that may be shown: a string that is not blank, within `max` (bytes for text of several lines, characters for one line), with no character that hides or reorders what is read.
fn line(v: &Value, max: usize, lines: bool) -> Result<String, String> {
    let Some(text) = v.as_str() else { return Err("text (a string)".to_owned()) };
    if text.trim().is_empty() {
        return Err("empty".to_owned());
    }
    if lines && text.len() > max {
        return Err(format!("{} bytes of text; at most {max}", text.len()));
    }
    let count = text.chars().count();
    if !lines && count > max {
        return Err(format!("{count} characters; at most {max}"));
    }
    if let Some(c) = text.chars().find(|c| !shown(*c, lines)) {
        let rule = if lines { "text has no control or direction-override characters" } else { "one line of plain text: no line breaks, control or direction-override characters" };
        return Err(format!("U+{:04X} is not shown; {rule}", c as u32));
    }
    Ok(text.to_owned())
}

/// Whether a character may be in text an agent sends: no control character (an escape sequence starts with one) and no direction override or isolate (which make text read as something it is
/// not). Line breaks and tabs only in text of several lines.
pub(crate) fn shown(c: char, lines: bool) -> bool {
    if matches!(c, '\n' | '\r' | '\t') {
        return lines;
    }
    !c.is_control() && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}
