//! Settings › Requests (GitLab merge requests, GitHub pull requests): whether rundr looks for each space's open request, and whether "Send review" may post.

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
    Entry {
        key: "allow-posting",
        section: Section::Requests,
        group: "Forge",
        title: "Allow sending reviews to GitLab",
        detail: "Posts your notes as comments after you confirm; never approves, merges or replies",
        fields: &["allow_posting"],
        find: "post comment merge request review gitlab send",
        shown: always,
        build: posting::<H>,
    },
    ]
}

fn watch<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "watch-requests", "Watch requests", "Show a space's open request under it", s.settings().watch_requests, |st| st.watch_requests = !st.watch_requests)]
}

fn posting<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(
        k,
        "allow-posting",
        "Allow sending reviews to GitLab",
        "Posts your notes as comments after you confirm; never approves, merges or replies",
        s.settings().allow_posting,
        |st| st.allow_posting = !st.allow_posting,
    )]
}
