//! The window's side of the Overview (`rundr-feature-overview`): the Change view of a space and the Overview's own state beside it, what the request watcher found, what a row opens in Review, the system's opener and
//! the scenes' state. Thin verbs on `Rundr` keep the call sites of the command table, the poll and the keys as they were.

use rundr_feature_review::traits::*;
use crate::state::Rundr;
use rundr_change::commitpick::Entry;
use rundr_explain::forge::{ForgeError, RequestDetails, RequestInfo};
use rundr_feature_overview::scenes::Scene;
use rundr_feature_overview::{Facts, OverviewHost, Section, State, keys};
use rundr_ui::mermaid_view::Panes;
use rune::Tx;
use std::time::Duration;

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
    type Views = crate::change::views::Views;

    fn change(&self, space: &str) -> Option<&crate::change::ChangeView> {
        self.changes.get(space)
    }

    fn overview(&self, space: &str) -> Option<&State> {
        self.changes.get(space).map(|v| &v.views.overview)
    }

    fn overview_mut(&mut self, space: &str) -> Option<&mut State> {
        self.changes.get_mut(space).map(|v| &mut v.views.overview)
    }

    fn mermaid(&self, space: &str) -> Option<&Panes> {
        self.changes.get(space).map(|v| &v.views.mermaid)
    }

    fn commit_rows(&self, space: &str, now_ms: u64) -> Vec<Entry> {
        let Some(v) = self.changes.get(space) else { return Vec::new() };
        rundr_feature_review::commitpick::entries(v, now_ms).into_iter().skip(1).filter(|e| rundr_change::since::kind_of_id(&e.id).is_none()).collect()
    }

    fn request_detail(&self, space: &str) -> Option<Facts<'_>> {
        Rundr::request_detail(self, space).map(|d| Facts { fetch: &d.fetch, details: d.details.as_ref() })
    }

    fn request_details_of(&self, space: &str) -> Option<&RequestDetails> {
        Rundr::request_details_of(self, space)
    }

    fn request_info(&self, space: &str) -> Option<&RequestInfo> {
        Rundr::request_info(self, space)
    }

    fn request_event(&self, space: &str) -> Option<(&str, Duration)> {
        Rundr::request_event(self, space)
    }

    fn request_problem(&self, space: &str) -> Option<&ForgeError> {
        self.requests.problem(space)
    }

    fn request_given_up(&self, space: &str) -> bool {
        self.requests.is_given_up(space)
    }

    fn refresh_requests(&mut self, tx: &mut Tx) {
        self.run("requests.refresh", serde_json::Value::Null, tx);
    }

    fn goto_thread(&mut self, space: &str, thread: usize, tx: &mut Tx) {
        self.change_goto_thread(space, thread, tx);
    }

    fn pick_commit(&mut self, space: &str, sha: String, tx: &mut Tx) -> Result<(), String> {
        self.change_pick_source(space, rundr_change::commits::Pick::Commit(sha), tx)
    }

    fn show_mode(&mut self, mode: rundr_change::Mode, tx: &mut Tx) {
        self.change_mode(mode, tx);
    }

    fn open_request(&mut self, space: &str, tx: &mut Tx) {
        self.run("request.open", serde_json::json!({ "space": space }), tx);
    }

    fn open_worktree(&mut self, space: &str, tx: &mut Tx) {
        self.overview_open_worktree(space, tx);
    }

    fn open_url(&mut self, url: &str) {
        open_url(url);
    }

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
