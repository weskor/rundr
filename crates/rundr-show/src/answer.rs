//! What a person answers with, and its check against the spec it answers.
//!
//! One press or one submit sends the whole form: the control that sent it, that control's value, and the value of every Pick and Input, so an agent that asks two things gets both from one
//! answer. The window makes an answer and the engine takes it; the engine checks it ([`Answer::check`]) because the one who sends is only a process of the same user: a value that is not the
//! spec's, an option that was not offered or text that could not have been typed is refused.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::spec::{Checked, MAX_INPUT, Node, Part, shown};

/// A control's value: nothing picked (`null`), one value (a Button's, a single Pick's option, an Input's text) or several (a Pick with `multiple`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Given {
    Nothing,
    One(String),
    Many(Vec<String>),
}

/// What was done to the control: a Button is pressed, a Pick and an Input are submitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Did {
    Press,
    Submit,
}

/// An answer, as the agent reads it: `{ "element": "go", "event": "press", "value": "fix", "values": { "which": "core", "note": "" } }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The key of the control that sent it.
    pub element: String,
    pub event: Did,
    /// That control's value.
    pub value: Given,
    /// Every Pick's and Input's value, by key.
    #[serde(default)]
    pub values: BTreeMap<String, Given>,
}

impl Answer {
    /// Whether this is an answer `spec` can have: `Err` says what is not.
    pub fn check(&self, spec: &Checked) -> Result<(), String> {
        let sender = spec.find(&self.element).filter(|n| n.is_control()).ok_or_else(|| format!("{:?} is not a control of what is shown", self.element))?;
        let event = if matches!(sender.part, Part::Button { .. }) { Did::Press } else { Did::Submit };
        if self.event != event {
            return Err(format!("{:?} is not sent by that event", self.element));
        }
        fits(sender, &self.value, true)?;
        let fields: Vec<&Node> = spec.nodes().into_iter().filter(|n| matches!(n.part, Part::Pick { .. } | Part::Input { .. })).collect();
        if let Some(stray) = self.values.keys().find(|key| !fields.iter().any(|n| n.key == **key)) {
            return Err(format!("{stray:?} is not a Pick or an Input of what is shown"));
        }
        for field in fields {
            let given = self.values.get(&field.key).ok_or_else(|| format!("no value for {:?}", field.key))?;
            fits(field, given, false)?;
            if field.key == self.element && *given != self.value {
                return Err(format!("two values for {:?}", field.key));
            }
        }
        Ok(())
    }
}

/// Whether `given` is a value this control can have. `sent`: the control is the one that sent the answer (a single Pick must then have its option).
fn fits(node: &Node, given: &Given, sent: bool) -> Result<(), String> {
    let offered = |options: &[crate::spec::Choice], value: &String| options.iter().any(|o| o.value == *value);
    let ok = match (&node.part, given) {
        (Part::Button { value, .. }, Given::One(v)) => v == value,
        (Part::Pick { options, multiple: false, .. }, Given::One(v)) => offered(options, v),
        (Part::Pick { multiple: false, .. }, Given::Nothing) => !sent,
        (Part::Pick { options, multiple: true, .. }, Given::Many(vs)) => vs.iter().all(|v| offered(options, v)) && vs.iter().enumerate().all(|(i, v)| !vs[..i].contains(v)),
        (Part::Input { multiline, .. }, Given::One(text)) => text.len() <= MAX_INPUT && clean_typed(text, *multiline) == *text,
        _ => false,
    };
    if ok { Ok(()) } else { Err(format!("{:?} cannot have that value", node.key)) }
}

/// What a person typed, as it may be sent: no character a spec's text could not hold either (a tab becomes a space; a line break stays only in text of several lines, and becomes a space in
/// one line), and at most [`MAX_INPUT`] bytes, cut at a character.
pub fn clean_typed(text: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_INPUT));
    for c in text.chars() {
        let c = match c {
            '\r' => continue,
            '\n' if multiline => '\n',
            '\n' | '\t' => ' ',
            c if shown(c, false) => c,
            _ => continue,
        };
        if out.len() + c.len_utf8() > MAX_INPUT {
            break;
        }
        out.push(c);
    }
    out
}
