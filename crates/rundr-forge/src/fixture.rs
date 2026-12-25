//! A request with fixed data, for the scenes (a scene calls no forge): the address is on the forge's own host, so it may be opened.

use super::{Checks, RequestInfo, Review};
use rundr_git::model::Forge;

/// An open request `number` on `forge`, called `title`, in the repository `path`, with the state `checks` and `review` and no draft or conflict (the caller sets those fields), aimed at `target`.
pub fn request(forge: Forge, number: u64, title: &str, path: &str, checks: Checks, review: Review, target: &str) -> RequestInfo {
    let (host, url) = match forge {
        Forge::Gitlab => ("gitlab.com", format!("https://gitlab.com/{path}/-/merge_requests/{number}")),
        Forge::Github => ("github.com", format!("https://github.com/{path}/pull/{number}")),
    };
    RequestInfo { number, forge, host: host.into(), title: title.into(), url, draft: false, checks, review, conflicts: false, target_branch: target.into(), head_sha: None }
}
