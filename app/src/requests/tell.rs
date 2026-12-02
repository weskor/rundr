//! What is left of "Tell the agent" in the window. The setting is gone: the same thing is the automation **Tell the agent** (`rundr-automations`, `crate::automations`), made from each space's old
//! switches once (`Setting`, read from `ui.json` only to migrate them).
//!
//! What stays here is what the other flows use: the text rules ([`clean`], [`MESSAGE_MAX`], [`NAME_MAX`], one line of plain text with no escape sequence and no control character), the
//! [`Teller`] that remembers when the person typed in a terminal (a question the person asks of the agent is not typed over their own typing), and the typing itself ([`Rundr::type_into`]).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::state::Rundr;

pub use rundr_automations::legacy::line_of;
pub use rundr_automations::text::{MESSAGE_MAX, clean};

/// A terminal the person typed in less than this ago is left alone.
pub const QUIET_FOR: Duration = Duration::from_secs(10);

/// A space's old choice, kept in `ui.json`. Read once to make the **Tell the agent** automation (`Engine::migrate_tell`); nothing writes it any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub on: bool,
    pub enter: bool,
}

/// When the person last typed in each terminal, and what was last typed for each space. No I/O.
#[derive(Debug, Default)]
pub struct Teller {
    sent: HashMap<String, (Instant, Vec<u8>)>,
    typed: HashMap<String, Instant>,
}

impl Teller {
    /// The person typed in terminal `key` (a keystroke; never what rundr typed).
    pub fn typed(&mut self, key: &str, now: Instant) {
        self.typed.insert(key.to_owned(), now);
    }

    /// Whether the person did not type in `terminal` in the last ten seconds ([`QUIET_FOR`]). What a person's own press (a question asked about a selection) obeys.
    pub fn quiet(&self, terminal: &str, now: Instant) -> Result<(), Refusal> {
        if self.typed.get(terminal).is_some_and(|at| now.saturating_duration_since(*at) < QUIET_FOR) {
            return Err(Refusal::Typing);
        }
        Ok(())
    }

    /// `bytes` were typed for `space`.
    pub fn sent(&mut self, space: &str, bytes: Vec<u8>, now: Instant) {
        self.sent.insert(space.to_owned(), (now, bytes));
    }

    /// What was last typed for `space`, and when.
    #[cfg(test)]
    pub fn last(&self, space: &str) -> Option<&(Instant, Vec<u8>)> {
        self.sent.get(space)
    }
}

impl Rundr {
    /// The person typed in the terminal `key`: what a question asked of the agent and what Automations type obey it (ten seconds of quiet).
    pub fn person_typed(&mut self, key: &str, bytes: &[u8]) {
        let at = self.autos_now();
        if let Some(address) = self.terms.get(key).map(|t| t.address.clone()) {
            self.autos.outputs.entry(address).or_default().explained(at);
        }
        self.tell.typed(key, Instant::now());
        self.auto_person_typed(key, bytes);
    }

    /// Types `bytes` into the terminal `key`, as the keyboard does but without counting as the person typing. Where there is no core to type through, a scene or a test records it as typed,
    /// and the agent it stands in for shows what a real one would of what was typed (`scenes::agent`).
    pub fn type_into(&mut self, key: &str, bytes: &[u8]) -> bool {
        if let (Some(core), Some(ch)) = (self.core.as_ref(), self.terms.get(key).and_then(|t| t.channel)) {
            core.input(ch, bytes);
            return true;
        }
        let scene = crate::scenes::seams_allowed();
        if scene {
            crate::scenes::agent::echo(self, key, bytes);
        }
        scene
    }
}

/// Why a line was not typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The person typed in the terminal less than ten seconds ago.
    Typing,
}

impl Refusal {
    /// The reason, for a toast.
    pub fn words(self) -> &'static str {
        match self {
            Refusal::Typing => "You typed in the agent\u{2019}s terminal a moment ago.",
        }
    }
}
