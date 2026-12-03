//! What is left of "Tell the agent" in the window. The setting is gone: the same thing is the automation **Tell the agent** (`rundr-automations`, `crate::automations`), made from each space's old
//! switches once (`Setting`, read from `ui.json` only to migrate them).
//!
//! What stays here is what the other flows use: the text rules ([`clean`], [`MESSAGE_MAX`], [`NAME_MAX`], one line of plain text with no escape sequence and no control character), the
//! [`Teller`] that remembers when the person typed in a terminal (a question the person asks of the agent is not typed over their own typing), and the typing itself ([`Rundr::type_into`]).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A space's old choice, kept in `ui.json`. Read once to make the **Tell the agent** automation (`Engine::migrate_tell`); nothing writes it any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub on: bool,
    pub enter: bool,
}

/// What was last sent for each space where there is no core to send through (a scene, a test): the text, and how many were sent. Nothing about when to send is kept here.
#[derive(Debug, Default)]
pub struct Teller {
    sent: HashMap<String, String>,
    count: u64,
}

impl Teller {
    /// `text` was sent for `space`; the number of sends so far (a stand-in for the core's turn).
    pub fn sent(&mut self, space: &str, text: String) -> u64 {
        self.sent.insert(space.to_owned(), text);
        self.count += 1;
        self.count
    }

    /// What was last sent for `space`.
    #[cfg(test)]
    pub fn last(&self, space: &str) -> Option<&String> {
        self.sent.get(space)
    }
}
