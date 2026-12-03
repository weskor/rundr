//! New worktree, in the window: the feature's host (`rundr_feature_worktree::WorktreeHost`) on the state, the git a window starts with, and the verbs the rest of the
//! window (the command table, the space menu, the scenes and the tests) calls the dialog by.
//!
//! The dialog, its form and its view are the feature's (`crates/features/worktree`); the overlay stack, the model of spaces and the command table are the window's,
//! so what needs them is here.

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use rundr_core::model::FolderInfo;
use rundr_feature_worktree::WorktreeHost;
use rundr_feature_worktree::dialog::{self, REMOTE_ONLY, State};
use rundr_feature_worktree::fixture;
use rundr_feature_worktree::model::{Facts, Git, Mode, REAL, REFUSES, Refusal};
use rune::Tx;
use serde_json::json;

/// The git a window starts with: the real one, except under `--scene` (nothing is run: [`fixture::git`]) and in this crate's tests (which start nothing:
/// [`REFUSES`]).
pub fn default_git() -> Git {
    if cfg!(test) {
        REFUSES
    } else if crate::scenes::requested() {
        fixture::git()
    } else {
        REAL
    }
}

impl WorktreeHost for Rundr {
    fn worktree(&self) -> &State {
        &self.worktree
    }

    fn worktree_mut(&mut self) -> &mut State {
        &mut self.worktree
    }

    fn worktree_is_open(&self) -> bool {
        self.overlays.iter().any(|o| matches!(o, Overlay::NewWorktree))
    }

    fn worktree_overlay_open(&mut self) {
        self.open_overlay(Overlay::NewWorktree);
    }

    fn worktree_overlay_cancel(&mut self) {
        self.cancel_overlay(Kind::NewWorktree);
    }

    fn worktree_overlay_finish(&mut self) {
        self.finish_overlay(Kind::NewWorktree);
    }

    fn worktree_folder_of(&self, space: Option<&str>) -> Result<String, String> {
        let id = space.map(str::to_owned).or_else(|| self.model.active.clone()).ok_or("no space to make a worktree of")?;
        if self.model.space(&id).is_none() {
            return Err(format!("no space {id:?}"));
        }
        if self.change_is_remote(&id) {
            return Err(REMOTE_ONLY.into());
        }
        Ok(self.folder_for(&id))
    }

    fn worktree_work(&self, name: &str, work: rundr_feature_worktree::Work) {
        self.host.spawn(name, move |host| {
            let then = work();
            host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
        });
    }

    fn worktree_open_space(&mut self, folder: &str, tx: &mut Tx) -> Result<Option<String>, String> {
        let answer = self.run_as("space.new", json!({ "folder": folder }), true, tx);
        match answer["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer["terminal"].as_str().map(str::to_owned)),
        }
    }

    fn worktree_folder_info(&mut self, terminal: &str, info: FolderInfo) {
        self.model.folder_info.insert(terminal.to_owned(), info);
    }
}

impl Rundr {
    /// `worktree.new`: the dialog for the repository `space` (default: the selected one) is in.
    pub fn open_worktree(&mut self, space: Option<String>) -> Result<(), String> {
        dialog::open(self, space.as_deref())
    }

    /// Git has answered about the repository.
    pub fn worktree_read(&mut self, token: u64, answer: Result<Facts, Refusal>) {
        dialog::read(self, token, answer);
    }

    /// Whether git has said that the folder of `space` is in a repository (the sidebar's facts for it): the space menu offers the dialog only there.
    pub fn worktree_repo_known(&self, space: &str) -> bool {
        self.model.space(space).and_then(|p| self.model.space_info(p)).is_some_and(|i| !i.repo.is_empty())
    }

    /// Escape, the cross, a press outside, Cancel: it closes, unless git is at work.
    pub fn worktree_close(&mut self) {
        dialog::close(self);
    }

    pub fn worktree_mode(&mut self, mode: Mode) {
        dialog::set_mode(self, mode);
    }

    pub fn worktree_picker_toggle(&mut self) {
        dialog::picker_toggle(self);
    }

    pub fn worktree_choose(&mut self, id: &str) {
        dialog::choose(self, id);
    }
}
