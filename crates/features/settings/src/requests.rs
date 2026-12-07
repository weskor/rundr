//! Settings › Requests (GitLab merge requests, GitHub pull requests): whether rundr looks for each space's open request.

use super::rows::switch;
use super::{Entry, Section, always};
use crate::*;
use rune::El;
use rune_kit::Kit;

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "watch-requests",
        section: Section::Requests,
        group: "Forge",
        title: "Watch requests",
        detail: "Show a space's open request under it",
        fields: &["watch_requests"],
        find: "merge pull gitlab github glab gh forge",
        shown: always,
        build: watch::<H>,
    },
    ]
}

fn watch<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "watch-requests", "Watch requests", "Show a space's open request under it", s.settings().watch_requests, |st| st.watch_requests = !st.watch_requests)]
}
