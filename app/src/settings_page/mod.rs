//! The sections of the Settings page that need what only the window has: Open in (the editors found on this computer), Walkthrough (the narration voices, the models omp and
//! claude offer), the frame rewind, tips and dictation rows (the tools of the window), and the Automations section (the engine's own settings). The page, its search and rail, the
//! other sections and the shortcut editor are the feature's (`crates/features/settings`); the page lists these among its entries ([`registry`]).

pub mod automations;
pub mod models;
pub mod open_in;
#[cfg(test)]
mod tests;
pub mod tools;
pub mod walkthrough;

pub use models::Offer;

use crate::state::Rundr;
use rundr_feature_settings::{Entry, appearance, changes, files, machines, notifications, requests, terminal};
use rundr_settings::Settings;
use rune::TextEdit;
use rune_kit::ComboboxState;

/// What the page keeps for these sections: what is typed into their fields, what the model chooser read, the voices.
pub struct AppPage {
    /// Claude Code's model alias (`explain_model` while Claude Code is what makes walkthroughs).
    pub alias: TextEdit,
    /// The names of `explain_env`, as typed: separated by commas.
    pub env_input: TextEdit,
    /// The text of `explain_instructions`, as typed.
    pub instructions: TextEdit,
    /// The command typed for "Open in" (`open_in_custom`), and its editor chooser.
    pub open_in_custom: TextEdit,
    pub open_in_box: ComboboxState,
    /// What omp and claude offer, read off the UI thread each time the page opens (`models`).
    pub offer: Offer,
    pub offer_id: u64,
    pub provider_box: ComboboxState,
    pub model_box: ComboboxState,
    /// The voices installed on this computer, read each time the page opens.
    pub voices: Vec<crate::speech::Voice>,
    pub voice_language: String,
    pub voice_box: ComboboxState,
}

impl Default for AppPage {
    fn default() -> Self {
        AppPage {
            alias: TextEdit::new(""),
            env_input: TextEdit::new(""),
            instructions: TextEdit::new(""),
            open_in_custom: TextEdit::new(""),
            open_in_box: ComboboxState::default(),
            offer: Offer::NotAsked,
            offer_id: 0,
            provider_box: ComboboxState::default(),
            model_box: ComboboxState::default(),
            voices: Vec::new(),
            voice_language: String::new(),
            voice_box: ComboboxState::default(),
        }
    }
}

impl AppPage {
    /// Puts what the settings say into the fields that hold text, where it is not what they hold.
    pub fn sync_edits(&mut self, s: &Settings) {
        if self.alias.text.trim() != s.claude_alias() {
            self.alias = TextEdit::new(s.claude_alias().to_owned());
        }
        if rundr_settings::env_names_from_text(&self.env_input.text) != s.explain_env {
            self.env_input = TextEdit::new(rundr_settings::env_names_text(&s.explain_env));
        }
        if self.instructions.text != s.explain_instructions {
            self.instructions = TextEdit::new(s.explain_instructions.clone());
        }
        if self.open_in_custom.text.trim() != s.open_in_custom {
            self.open_in_custom = TextEdit::new(s.open_in_custom.clone());
        }
    }
}

/// Every entry of the page, in its order: the feature's sections and, among them, the window's.
pub fn registry() -> Vec<Entry<Rundr>> {
    [
        appearance::entries::<Rundr>(),
        terminal::entries(),
        open_in::ENTRIES.to_vec(),
        changes::entries(),
        files::entries(),
        requests::entries(),
        walkthrough::ENTRIES.to_vec(),
        notifications::entries(),
        automations::ENTRIES.to_vec(),
        machines::entries(),
        tools::ENTRIES.to_vec(),
        crate::toolbox::skills::ENTRIES.to_vec(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
