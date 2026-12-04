//! What Review keeps for the window, not for one view: the text fields (search, the note's composer, the ask prompt, the repository search, the tree's filter), the popovers (the file jump, the source picker),
//! the hub of the "Since…" snapshots, the review being sent and what sends it.

use crate::{commitpick, filejump, send};
use opencode_code_view::diff::DiffDocState;

pub struct State {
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
    /// The Changes view's file jump (its field and lit row) and the whole-file buffer's fallback document (see [`filejump`]).
    pub file_jump: filejump::FileJump,
    /// The source picker's popover (see [`commitpick`]): open or not, its filter and the row the keys are on.
    pub commits_pick: commitpick::Pick,
    /// The Changes view's code view state for a space with no view, so a handler that outlives the view has something to read.
    pub code_none: DiffDocState,
    /// What the Changes view's "Since…" sources know outside a view: which snapshots are being taken for which space (see [`crate::since`]).
    pub since: rundr_change::since::Hub,
    /// Where the cursor goes once the source a note's status asked for has loaded: the space and the place the note is at ([`crate::sends`]).
    pub reveal: Option<(String, rundr_automations::sendrec::Place)>,
    /// The spaces that were told this run that files now count as viewed only when they are ticked: once each.
    pub told_viewed: std::collections::HashSet<String>,
    /// The review being sent, while its dialog is open (see [`send`]).
    pub send: Option<rundr_change::send::Sending>,
    /// What does the sending: the real one calls `glab`; a test or a scene holds one that touches nothing (see [`send::default_poster`]).
    pub poster: rundr_change::send::Poster,
}

impl Default for State {
    fn default() -> State {
        State {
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
            since: Default::default(),
            reveal: None,
            told_viewed: Default::default(),
            send: None,
            poster: send::default_poster(),
        }
    }
}
