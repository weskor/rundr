//! What the Walkthrough keeps for the window, not for one view: the share of the code pane while the Play divider is dragged, the failure card's details, what a run would use, the environment the
//! generator looks for `claude` in, and the person's instructions.

use crate::instructions;
use opencode_code_view::diff::DiffDocState;
use rundr_change::plan::WalkPlan;

#[derive(Default)]
pub struct State {
    /// The share of the code pane when the pointer went down on the Play divider, while it is dragged.
    pub split_from: Option<f32>,
    /// The failure card's "Details" are open: the part of the reason after its first line (`states::plan_failed`, `states::failed`).
    pub details: bool,
    /// What a walkthrough run would use, found off the UI thread and kept for the session (`plan`): the Walkthrough card says it before a run.
    pub plan: WalkPlan,
    /// Where the generator looks for `claude` (the whole `PATH` and `HOME` of its environment) instead of this process's: set from
    /// `RUNDR_TEST_CLAUDE_DIR` when the window is made, only for a scene or a test, and by tests directly. `None` is the real thing, and what a
    /// normal launch always has (see `generate`).
    pub generate_env: Option<Vec<(String, String)>>,
    /// The excerpts' code view state for a space with no view, so a handler that outlives the view has something to read.
    pub doc_none: DiffDocState,
    /// The same for the excerpts drawn by the kit's diff view.
    pub kit_none: rune_kit::diff::DiffState,
    /// The walkthrough instructions the app knows of: which repository each space is in, what applies to each repository, the dialog's text (`instructions`).
    pub instructions: instructions::State,
}
