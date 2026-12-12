//! What an entry of the snapshot comes to, before anything is drawn: the one function that turns an [`Entry`] into what a view draws.
//!
//! A window reads a file any process of the user can write, so the spec is checked again ([`Entry::checked`]) and an answer the spec cannot have is dropped there. An entry that fails the check
//! draws none of it: [`Plan::Unshowable`] says so in one line. What is drawn of an entry that passes is its spec and, once it was answered, the label of what was pressed.
//!
//! The check walks up to 200 elements, so a frame never makes it: [`Plans`] holds one plan for each terminal's showing, made when the snapshot is read again (once for each revision of it), and a
//! view reads it.

use std::collections::BTreeMap;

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

/// The plans of what the terminals show, made from the snapshot as it was read at `revision`.
#[derive(Default)]
pub struct Plans {
    revision: Option<u64>,
    by_terminal: BTreeMap<String, (u64, Plan)>,
}

impl Plans {
    /// Makes the plan of every entry of the snapshot read at `revision`, unless it has them already. How many entries were checked.
    pub fn refresh(&mut self, revision: u64, entries: &[Entry]) -> usize {
        if self.revision == Some(revision) {
            return 0;
        }
        self.revision = Some(revision);
        self.by_terminal = entries.iter().map(|e| (e.terminal.clone(), (e.seq, plan(e)))).collect();
        entries.len()
    }

    /// The plan of the showing `seq` of `terminal`, if that is what was last planned for it.
    pub fn get(&self, terminal: &str, seq: u64) -> Option<&Plan> {
        self.by_terminal.get(terminal).filter(|(s, _)| *s == seq).map(|(_, p)| p)
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
