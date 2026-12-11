//! What an entry of the snapshot comes to, before anything is drawn: the one function that turns an [`Entry`] into what a view draws.
//!
//! A window reads a file any process of the user can write, so the spec is checked again ([`Entry::checked`]) and an answer the spec cannot have is dropped there. An entry that fails the check
//! draws none of it: [`Plan::Unshowable`] says so in one line. What is drawn of an entry that passes is its spec and, once it was answered, the label of what was pressed.

use rundr_show::{Answer, Checked, Entry, Part};

/// What a view draws of an entry.
pub enum Plan {
    /// The agent sent something rundr could not show: nothing of it is drawn.
    Unshowable,
    Show { spec: Box<Checked>, answered: Option<Sent>, ended: bool },
}

/// The answer that was given: what was pressed, as the person read it.
pub struct Sent {
    pub label: String,
    pub answer: Answer,
}

pub const UNSHOWABLE: &str = "The agent sent something rundr could not show.";

/// The label of the control that sent `answer`: a Button's own, "Send" for the Send button a spec that asks without a Button is given.
fn pressed(spec: &Checked, answer: &Answer) -> String {
    match spec.find(&answer.element).map(|n| &n.part) {
        Some(Part::Button { label, .. }) => label.clone(),
        _ => "Send".to_owned(),
    }
}

pub fn plan(entry: &Entry) -> Plan {
    match entry.checked() {
        Err(_) => Plan::Unshowable,
        Ok((spec, answer)) => {
            let answered = answer.map(|a| Sent { label: pressed(&spec, a), answer: a.clone() });
            Plan::Show { spec: Box::new(spec), answered, ended: entry.ended }
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
