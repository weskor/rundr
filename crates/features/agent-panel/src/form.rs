//! What the person has picked and typed in what an agent showed (and how far they zoomed its diagrams), kept for the showing (terminal, `seq`) and dropped when the number changes; and the one [`Answer`] a press or a submit makes of it.
//!
//! The answer carries the sender's key, `Did::Press` for a Button and `Did::Submit` for a Pick or an Input, its value and the value of every Pick and Input (`Given::Nothing` for a single Pick with
//! nothing picked, `Given::Many` for `multiple`, `Given::One(text)` for an Input, the text as `rundr_show::clean_typed` lets it go). A single Pick that must send its own value and has none picked
//! makes no answer. Whatever is made is held to the spec's own check ([`Answer::check`]) before it is handed out: the engine checks it again.

use std::collections::BTreeMap;

use rundr_show::{Answer, Checked, Did, Given, Node, Part, clean_typed};
use rundr_ui::mermaid_view::Panes;
use rune::TextEdit;

use crate::machine::State;

/// The send button a spec that asks without a Button is given: it has no key of the spec's.
pub const SEND_KEY: &str = "agent-send";

pub struct Form {
    pub seq: u64,
    pub state: State,
    picked: BTreeMap<String, Vec<String>>,
    typed: BTreeMap<String, TextEdit>,
    /// The zoom and the scroll of the showing's diagrams: they go with the showing.
    pub diagrams: Panes,
}

impl Form {
    pub fn new(seq: u64) -> Form {
        Form { seq, state: State::Filling, picked: BTreeMap::new(), typed: BTreeMap::new(), diagrams: Panes::default() }
    }

    /// The form as it was when `answer` was sent: what the controls of an answered showing show.
    pub fn of_answer(seq: u64, answer: &Answer) -> Form {
        let mut form = Form::new(seq);
        for (key, given) in &answer.values {
            match given {
                Given::One(text) => {
                    form.picked.insert(key.clone(), vec![text.clone()]);
                    form.typed(key).text = text.clone();
                }
                Given::Many(values) => {
                    form.picked.insert(key.clone(), values.clone());
                }
                Given::Nothing => {}
            }
        }
        form
    }

    /// The option `value` of the Pick `key` was pressed: a single Pick takes it, a `multiple` one ticks or unticks it.
    pub fn pick(&mut self, key: &str, value: &str, multiple: bool) {
        let chosen = self.picked.entry(key.to_owned()).or_default();
        match (multiple, chosen.iter().position(|v| v == value)) {
            (true, Some(at)) => {
                chosen.remove(at);
            }
            (true, None) => chosen.push(value.to_owned()),
            (false, _) => *chosen = vec![value.to_owned()],
        }
    }

    pub fn is_picked(&self, key: &str, value: &str) -> bool {
        self.picked.get(key).is_some_and(|c| c.iter().any(|v| v == value))
    }

    /// The text of the Input `key`, for its field.
    pub fn typed(&mut self, key: &str) -> &mut TextEdit {
        self.typed.entry(key.to_owned()).or_default()
    }

    pub fn text_of(&self, key: &str) -> &str {
        self.typed.get(key).map_or("", |t| t.text.as_str())
    }

    /// The field's own text state, which the view draws and the handlers edit: one object, so the field keeps its caret and its focus across frames.
    pub fn edit_of(&self, key: &str) -> Option<&TextEdit> {
        self.typed.get(key)
    }

    /// A field for each Input of `spec`.
    pub fn with_fields(mut self, spec: &Checked) -> Form {
        for node in spec.nodes() {
            if matches!(node.part, Part::Input { .. }) {
                self.typed.entry(node.key.clone()).or_default();
            }
        }
        self
    }

    fn given(&self, node: &Node) -> Option<Given> {
        match &node.part {
            Part::Pick { options, multiple: true, .. } => Some(Given::Many(options.iter().filter(|o| self.is_picked(&node.key, &o.value)).map(|o| o.value.clone()).collect())),
            Part::Pick { multiple: false, .. } => Some(self.picked.get(&node.key).and_then(|c| c.first()).map_or(Given::Nothing, |v| Given::One(v.clone()))),
            Part::Input { multiline, .. } => Some(Given::One(clean_typed(self.text_of(&node.key), *multiline))),
            Part::Button { value, .. } => Some(Given::One(value.clone())),
            Part::Stack { .. } | Part::Markdown { .. } => None,
        }
    }

    /// The answer `sender` makes: none when it is not a control of the spec, or is a single Pick with nothing picked (it has no value of its own to send).
    pub fn answer(&self, spec: &Checked, sender: &str) -> Option<Answer> {
        let node = spec.find(sender).filter(|n| n.is_control())?;
        let value = self.given(node)?;
        if node.key == sender && value == Given::Nothing {
            return None;
        }
        let values = spec.nodes().into_iter().filter(|n| matches!(n.part, Part::Pick { .. } | Part::Input { .. })).filter_map(|n| Some((n.key.clone(), self.given(n)?))).collect();
        let event = if matches!(node.part, Part::Button { .. }) { Did::Press } else { Did::Submit };
        Some(Answer { element: node.key.clone(), event, value, values }).filter(|a| a.check(spec).is_ok())
    }

    /// The control the **Send** button answers as, for a spec with no Button: the last Pick or Input that has a value to send (an Input always has; a single Pick when something is picked).
    pub fn send_as(&self, spec: &Checked) -> Option<String> {
        spec.nodes().into_iter().rev().filter(|n| matches!(n.part, Part::Pick { .. } | Part::Input { .. })).find(|n| self.answer(spec, &n.key).is_some()).map(|n| n.key.clone())
    }
}
