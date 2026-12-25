//! Where one machine being added stands, as an explicit state machine (the rule in `docs/architecture.md`). A target the person typed or picked in the "Add a machine"
//! dialog goes: **Adding** (`hc machine add` runs off the UI thread) → **Listing** (it was added; the core's machines list has not shown it yet) → **Asking** (listed; what
//! it runs is asked once) → **Mac** (a Mac: the one note about Full Disk Access, with its setting opened on the Mac's screen **once pressed**) or **Idle**. What needs the
//! person goes **Adding** → **Terminal** (the same command in a terminal over the window) → **Asking** once the machines list has the machine; anything else is **Failed**.
//!
//! This was four maps of the dialog (`progress`, `checking`, `macs`, `opened`) that agreed by convention. Sharing one state lets a target in a terminal be added a second time
//! (a second `hc`, a second terminal) and keeps every in-flight state out of reach of a late answer: an answer that does not belong to the state the target is in is ignored.
//! [`step`] returns what to do ([`Effect`]); the dialog's driver (`app/src/machine_add.rs`) does it and sends what came of it back as an [`Event`].

use super::Answer;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing is going on for this target.
    #[default]
    Idle,
    /// `hc machine add` is running.
    Adding,
    /// It needs the person: the command is open in the terminal of this address.
    Terminal { address: String },
    Failed { why: String },
    /// Added; the core's machines list has not shown it yet.
    Listing,
    /// Listed; what it runs is being asked.
    Asking,
    /// A Mac: `name` is how the core calls it, `core` where its core lives (what to give Full Disk Access).
    Mac { name: String, core: String },
    /// The same, with the setting opened on its screen.
    MacOpened { name: String, core: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Add was pressed (or Enter in the field); `valid` is the window's check of the target.
    Add { valid: Result<(), String> },
    /// What `hc machine add` came to. `terminal`: where the same command was opened, for an answer that needs the person; `command` is what to run by hand where it could not be.
    Answered { answer: Answer, terminal: Option<String>, command: String },
    /// The core's machines list changed: whether the target is in it.
    Listed(bool),
    /// What the machine runs: a Mac (how the core calls it, where its core lives), or something else.
    Asked(Option<(String, String)>),
    /// "Open the setting on <Mac>".
    OpenSetting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Run `hc machine add` for the target, off the UI thread.
    Run,
    /// Show the terminal of this address over the window.
    Peek(String),
    /// The target was added: the field that held it is cleared, where it still does.
    ClearInput,
    /// Ask what the machine runs.
    Ask,
    /// Open Full Disk Access on that Mac's own screen.
    OpenSetting { name: String },
}

impl State {
    /// The person has to be waited for or the command is running: another Add would start a second one.
    pub fn busy(&self) -> bool {
        matches!(self, State::Adding | State::Terminal { .. } | State::Listing | State::Asking)
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let old = std::mem::take(state);
    match (old, event) {
        (State::Idle | State::Failed { .. } | State::Mac { .. } | State::MacOpened { .. }, Event::Add { valid }) => match valid {
            Ok(()) => {
                *state = State::Adding;
                vec![Effect::Run]
            }
            Err(why) => {
                *state = State::Failed { why };
                Vec::new()
            }
        },
        (State::Adding, Event::Answered { answer: Answer::Added, .. }) => {
            *state = State::Listing;
            vec![Effect::ClearInput]
        }
        (State::Adding, Event::Answered { answer: Answer::Terminal, terminal: Some(address), .. }) => {
            *state = State::Terminal { address: address.clone() };
            vec![Effect::Peek(address)]
        }
        (State::Adding, Event::Answered { answer: Answer::Terminal, terminal: None, command }) => {
            *state = State::Failed { why: format!("Couldn\u{2019}t open a terminal for it. Run `{command}` in one.") };
            Vec::new()
        }
        (State::Adding, Event::Answered { answer: Answer::Failed(why), .. }) => {
            *state = State::Failed { why };
            Vec::new()
        }
        (State::Listing | State::Terminal { .. }, Event::Listed(true)) => {
            *state = State::Asking;
            vec![Effect::Ask]
        }
        (State::Asking, Event::Asked(Some((name, core)))) => {
            *state = State::Mac { name, core };
            Vec::new()
        }
        (State::Asking, Event::Asked(None)) => Vec::new(),
        (State::Mac { name, core } | State::MacOpened { name, core }, Event::OpenSetting) => {
            *state = State::MacOpened { name: name.clone(), core };
            vec![Effect::OpenSetting { name }]
        }
        // Every pair that is left changes nothing: an answer for a state that did not ask, an Add while one is going on, a list that does not have the machine yet.
        (old, _) => {
            *state = old;
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
