//! The Repositories page, in the window: the feature's host (`rundr_feature_repositories::RepositoriesHost`) on the state. The page, its reads and the checkout it makes are the feature's.

use crate::state::Rundr;
use rundr_core::model::FolderInfo;
use rundr_feature_repositories::{Facts, Repositories, RepositoriesHost, model};
use rundr_feature_worktree::WorktreeHost;
use rune::Tx;
use std::time::Instant;

impl RepositoriesHost for Rundr {
    fn repositories(&self) -> &Repositories {
        &self.toolbox.repositories
    }

    fn repositories_mut(&mut self) -> &mut Repositories {
        &mut self.toolbox.repositories
    }

    fn repository_places(&self) -> Vec<model::Place> {
        model::places(&self.model, |space| !self.change_is_remote(space))
    }

    fn repositories_facts(&self) -> Facts<'_> {
        let watch = self.settings.watch_requests && self.requests.awake(Instant::now());
        Facts { watch, now: self.activity_clock.now() as i64, settings: &self.settings }
    }

    fn leave_other_pages(&mut self) {
        self.show_page(super::Front::Repositories);
    }

    fn open_checkout(&mut self, folder: &str, info: Option<FolderInfo>, tx: &mut Tx) -> Result<String, String> {
        let pane = self.worktree_open_space(folder, tx)?.ok_or("the space has no terminal")?;
        if let Some(info) = info {
            self.worktree_folder_info(&pane, info);
        }
        self.model.active.clone().ok_or_else(|| "the space is gone".into())
    }
}
