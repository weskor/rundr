//! The window's side of the Overview (`rundr-feature-overview`): what a row opens in Review and the scenes' state; the views, the request facts, the commands and the opener are `hosts/change.rs`. The system's opener is here. Thin verbs on `Rundr` keep the call sites of the command table, the poll and the keys as they were.

use rundr_feature_review::traits::*;
use crate::state::Rundr;
use rundr_feature_overview::scenes::Scene;
use rundr_feature_overview::{OverviewHost, OverviewScenes, Section, keys};
use rune::Tx;

#[cfg(test)]
thread_local! {
    /// What a test's opener was asked to open: a test never starts the system's.
    pub static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Hands `url` to the system's opener, as a link in a terminal is. The caller has decided that it may be opened.
pub fn open_url(url: &str) {
    #[cfg(test)]
    OPENED.with(|o| o.borrow_mut().push(url.to_owned()));
    #[cfg(not(test))]
    rundr_term::links::open(&rundr_term::links::Target::Url(url.to_owned()));
}

impl OverviewHost for Rundr {
    fn goto_thread(&mut self, space: &str, thread: usize, tx: &mut Tx) {
        self.change_goto_thread(space, thread, tx);
    }

    fn pick_commit(&mut self, space: &str, sha: String, tx: &mut Tx) -> Result<(), String> {
        self.change_pick_source(space, rundr_change::commits::Pick::Commit(sha), tx)
    }

    fn open_worktree(&mut self, space: &str, tx: &mut Tx) {
        self.overview_open_worktree(space, tx);
    }
}

impl OverviewScenes for Rundr {
    fn scene_overview(&mut self, scene: Scene) {
        crate::scenes::overview(self, scene);
    }
}

impl Rundr {
    /// The motions and `Enter` in the Overview of `id`.
    pub(crate) fn overview_act(&mut self, id: &str, act: rundr_settings::seq::Act, tx: &mut Tx) {
        keys::act(self, id, act, tx);
    }

    /// Makes a jump to a section that was asked for before the page was drawn, once its layout has settled.
    pub(crate) fn overview_poll(&mut self, id: &str, tx: &mut Tx) -> bool {
        keys::poll(self, id, tx)
    }

    /// Scrolls the Overview of `id` to `section`.
    pub fn overview_goto(&mut self, id: &str, section: Section, tx: &mut Tx) {
        keys::goto(self, id, section, tx);
    }

    /// Opens an address from the forge's text, if it may be (`rundr_change::safe::open_rule`).
    pub fn change_open_link(&mut self, url: &str, host: &str) {
        keys::open_link(self, url, host);
    }
}
