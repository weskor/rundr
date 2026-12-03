//! What the window keeps for the Changes views, as one value of `Rundr`: the views by space, and what no one view owns (the loads counted, the text fields, the popovers, the chips of the sidebar's rows, the sends and the walkthrough plan).

use super::ChangeView;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

/// The views derefs to the map of the views by space (`changes.get(space)`): that is what most of the window asks of it.
pub struct Changes {
    /// The Change views, by space (`change`): only for spaces on this computer, made when one is opened.
    pub views: HashMap<String, ChangeView>,
    /// Counts the loads of Change views: an answer for an older one is dropped.
    pub loads: u64,
    /// The Change view's search input.
    pub search_edit: rune::TextEdit,
    /// The note composer's text, under the line the note is written on.
    pub note_edit: rune::TextEdit,
    /// The prompt that asks the agent about lines of the change.
    pub ask_edit: rune::TextEdit,
    /// The repository search's input.
    pub grep_edit: rune::TextEdit,
    /// The file tree's filter field.
    pub tree_edit: rune::TextEdit,
    /// What a view's tree model stands in for where it has none (a `Tree` finds its model by a plain function of the state).
    pub tree_none: rundr_change::tree::Model,
    /// The file jump's popover: open or not, its query and the row the keys are on (the kit's `Combobox`).
    pub picker: rune_kit::ComboboxState,
    /// The Changes view's file jump (its field and lit row) and the whole-file buffer's fallback document (see `change::filejump`).
    pub file_jump: crate::change::filejump::FileJump,
    /// The source picker's popover (see `change::commitpick`): open or not, its filter and the row the keys are on.
    pub commits_pick: crate::change::commitpick::Pick,
    /// The Changes view's code view state for a space with no view, so a handler that outlives the view has something to read.
    pub code_none: opencode_code_view::diff::DiffDocState,
    /// The share of the code pane when the pointer went down on the Play divider, while it is dragged.
    pub walk_split_from: Option<f32>,
    /// The sub-bar's notices popover (see `change::notices`): closed, or open for a space (`change::notices::popover`).
    pub notices: rundr_change::notices::popover::State,
    /// When the cursor of the Change view last moved and is not saved yet (`Tx::clock`).
    pub dirty: Option<f64>,
    /// What a space shows on its sidebar row of the change it has a session for, where its Change view is not open
    /// (`rundr_change::Chip`): read again off the UI thread each time its folder was looked at (`change_looks`).
    pub chips: HashMap<String, rundr_change::Chip>,
    /// How many times each folder (as `folder_for` names it) of this computer has been looked at by `folders`: bumped by every answer,
    /// which comes when a commit, a checkout or a fetch moved the repository, and as the periodic look. A chip older than it is read again.
    pub looks: HashMap<String, u64>,
    /// What the Changes view's "Since…" sources know outside a view: which snapshots are being taken for which space (`change::since`).
    pub since: rundr_change::since::Hub,
    /// The spaces that were told this run that files now count as viewed only when they are ticked (`change::ChangeView::unticked_reads`): once each.
    pub told_viewed: std::collections::HashSet<String>,
    /// The walkthrough instructions the app knows of: which repository each space is in, what applies to each repository, the dialog's text
    /// (`change::instructions`).
    pub instructions: crate::change::instructions::State,
    /// The review being sent, while its dialog is open (`change::send`).
    pub send: Option<rundr_change::send::Sending>,
    /// What does the sending: the real one calls `glab`; a test or a scene holds one that touches nothing (`crate::change::send::default_poster`).
    pub poster: rundr_change::send::Poster,
    /// Where the generator looks for `claude` (the whole `PATH` and `HOME` of its environment) instead of this process's: set from
    /// `RUNDR_TEST_CLAUDE_DIR` when the window is made, only for a scene or a test (`scenes::seam`), and by tests directly. `None` is
    /// the real thing, and what a normal launch always has (see `change::generate`).
    pub generate_env: Option<Vec<(String, String)>>,
    /// What a walkthrough run would use, found off the UI thread and kept for the session (`change::plan`): the Walkthrough card says it before a run.
    pub walk_plan: rundr_change::plan::WalkPlan,
    /// The failure card's "Details" are open: the part of the reason after its first line (`change::genview::failure_text`).
    pub walk_details: bool,
}

impl Default for Changes {
    fn default() -> Changes {
        Changes {
            views: HashMap::new(),
            loads: 0,
            search_edit: rune::TextEdit::new(""),
            note_edit: rune::TextEdit::new(""),
            ask_edit: rune::TextEdit::new(""),
            grep_edit: rune::TextEdit::new(""),
            tree_edit: rune::TextEdit::new(""),
            tree_none: Default::default(),
            picker: Default::default(),
            file_jump: Default::default(),
            commits_pick: Default::default(),
            code_none: Default::default(),
            walk_split_from: None,
            notices: Default::default(),
            dirty: None,
            chips: HashMap::new(),
            looks: HashMap::new(),
            since: Default::default(),
            told_viewed: Default::default(),
            instructions: Default::default(),
            send: None,
            poster: super::send::default_poster(),
            generate_env: super::generate::env_from_process(),
            walk_plan: Default::default(),
            walk_details: false,
        }
    }
}

impl Deref for Changes {
    type Target = HashMap<String, ChangeView>;

    fn deref(&self) -> &Self::Target {
        &self.views
    }
}

impl DerefMut for Changes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.views
    }
}
