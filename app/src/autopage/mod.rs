//! The Automations page of the main window, in OpenCode's anatomy (`packages/app/src/automations/`, and the Rune rewrite's `surfaces/automations/`): a header with the title, a search field and
//! "New automation"; the list of every automation (Global, then each workspace's own) on the left with its status dot, its words and its last and next time; the inspector on the right (the
//! title with its status and trigger, the Action, Arguments, Last output, the history, the quiet footer). rundr adds what OpenCode leaves to agents: the editor (an automation made by hand, with
//! the trigger builder, simple conditions, the script and a Test panel that never sends), the per-workspace layer (a switch and "Customise for this workspace"), and the history.
//!
//! The page is a page of the main window like Settings (`settings_page`): it opens from the sidebar's Automations row, the palette, a space's menu and the Changes Overview's `⋯` menu, and
//! Escape or any tab or space returns. What it is doing is one machine ([`mode`]); the form is a [`draft::Draft`]; what it lists is read from the engine each frame ([`model`]); the
//! marks an automation leaves on a terminal are another machine ([`mark`]).

pub mod actions;
pub mod dialogs;
pub mod draft;
pub mod editor;
pub mod history;
pub mod list;
pub mod mark;
pub mod mode;
pub mod model;
pub mod parts;
pub mod detail;
pub mod testpanel;
pub mod view;
pub mod words;

#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod mark_tests;
#[cfg(test)]
mod mode_tests;
#[cfg(test)]
mod page_tests;

use std::collections::{HashMap, HashSet};

use rundr_automations::model::{Event, Ms};
use rundr_automations::preview::Preview;
use rune::TextEdit;

use crate::state::Rundr;

/// What the workspace's own view shows: its automations, or its history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Automations,
    History,
}

/// What the form's last check found: the request it makes, or every problem with it; whether the script reads; the next runs of a timer.
#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub problems: Vec<draft::Problem>,
    pub runs: Vec<String>,
    pub valid: bool,
}

/// The Test panel: which sample, and what the last test said. Nothing here sends anything.
#[derive(Clone, Debug, Default)]
pub struct Test {
    pub sample: usize,
    /// "Last real event": the newest event of this automation in the history, with its data.
    pub last_real: Option<Event>,
    pub result: Option<Preview>,
    /// The form as it was when the result was made: a result of an older form is not shown as this one's.
    pub stamp: String,
}

/// What the page keeps.
pub struct Page {
    pub mode: mode::State,
    pub query: TextEdit,
    /// One workspace's own view (its key), else every workspace.
    pub workspace: Option<String>,
    /// The automation the inspector shows.
    pub selected: Option<String>,
    pub show_done: bool,
    pub tab: Tab,
    /// The open form, and the form as it was opened (to tell whether it changed).
    pub draft: Option<Box<draft::Draft>>,
    pub opened_with: String,
    /// Editing a workspace's version of a global automation (its key), not the automation itself.
    pub customising: Option<String>,
    pub checked: Checked,
    pub test: Test,
    /// A line the page says in its banner: why an action did not happen.
    pub notice: Option<String>,
    /// The relative times the page drew last: a poll that finds the same words has nothing to draw.
    pub seen: u64,
    /// The folds of long texts that the person opened (`<automation>/<slot>`).
    pub open_folds: HashSet<String>,
    /// The marks automations left on terminals, by terminal address.
    pub marks: HashMap<String, mark::State>,
    /// When each terminal last produced output that was the agent's (what a status report is told from a stale one by), by terminal address; fed by the terminals the window shows.
    pub outputs: HashMap<String, rundr_automations::report::Output>,
    /// The agents a scene (or a test with no core) types into, by terminal address: what a real agent would show of what was typed (`scenes::agent`).
    pub scene_agents: HashMap<String, crate::scenes::agent::SceneAgent>,
    /// The sample the "Run now" dialog stands on is in `mode`; its list is made when it opens.
    pub run_samples: Vec<(String, Event)>,
    /// What the "Run now" dialog's search field holds: the samples whose words contain it are listed.
    pub run_query: TextEdit,
    /// The allowlist field of Settings, as typed.
    pub login: TextEdit,
    /// What the shown keys is of the inspector's history (how many entries are listed).
    pub history_shown: usize,
    /// "Copied" feedback: the slot copied last and when (ms).
    pub copied: Option<(String, Ms)>,
    /// What a field handler that outlived its form edits instead (so none ever has nothing to edit).
    pub stray: TextEdit,
    /// A narrow window shows the inspector in place of the list while this is set.
    pub show_detail: bool,
    /// A section of the editor to bring into view once it is laid out (a scene, a refused save).
    pub scroll_to: Option<String>,
    /// The element a dialog closed without a `Tx` (Escape, the scrim) hands the keyboard back to, at the next poll.
    pub refocus: Option<String>,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            mode: mode::State::Closed,
            query: TextEdit::new(""),
            workspace: None,
            selected: None,
            show_done: false,
            tab: Tab::Automations,
            draft: None,
            opened_with: String::new(),
            customising: None,
            checked: Checked::default(),
            test: Test::default(),
            notice: None,
            seen: 0,
            open_folds: HashSet::new(),
            marks: HashMap::new(),
            outputs: HashMap::new(),
            scene_agents: HashMap::new(),
            run_samples: Vec::new(),
            run_query: TextEdit::new(""),
            login: TextEdit::new(""),
            history_shown: 20,
            copied: None,
            refocus: None,
            stray: TextEdit::new(""),
            show_detail: false,
            scroll_to: None,
        }
    }
}

impl Page {
    /// Whether the page is in front: its machine is anywhere but Closed.
    pub fn is_open(&self) -> bool {
        self.mode != mode::State::Closed
    }
}

impl Rundr {
    /// Whether a full page (Settings or Automations) is in front of the panes.
    pub fn page_front(&self) -> bool {
        self.page.open || self.autos.is_open()
    }

    /// The words of the mark an automation left on the terminal `address`, for a tooltip: which automation, when, and what waits.
    pub fn autos_mark_words(&self, address: &str) -> Option<String> {
        let state = self.autos.marks.get(address)?;
        let (by, at, sent) = state.by()?;
        let when = words::relative(at, self.autos_now());
        Some(if sent { format!("\u{201c}{by}\u{201d} typed a message and pressed Enter {when}") } else { format!("\u{201c}{by}\u{201d} typed a message {when}: it waits for you to press Enter or clear it") })
    }
}
