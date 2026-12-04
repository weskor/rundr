//! What the watcher's tests (and the window's) are made of: the looks, the answers and the full reads a forge would give. No forge is asked.

use super::*;
use rundr_explain::forge::watch::Watched;
use rundr_explain::forge::{Checks, Review};

pub fn at(t0: Instant, secs: u64) -> Instant {
    t0 + Duration::from_secs(secs)
}

pub fn look(branch: &str, head: &str) -> Look {
    Look { top: "/work/app".into(), branch: branch.into(), head: head.into() }
}

pub fn wants(ids: &[&str]) -> Vec<(String, Look)> {
    ids.iter().map(|id| (id.to_string(), look("fix", "a1"))).collect()
}

pub fn info(forge: Forge, number: u64, checks: Checks, review: Review) -> RequestInfo {
    RequestInfo {
        number,
        forge,
        host: "gitlab.com".into(),
        title: "Fix it".into(),
        url: "https://gitlab.com/a/b/-/merge_requests/1".into(),
        draft: false,
        checks,
        review,
        conflicts: false,
        target_branch: "main".into(),
        head_sha: None,
    }
}

pub fn open(number: u64) -> Result<Option<RequestInfo>, ForgeError> {
    Ok(Some(info(Forge::Gitlab, number, Checks::Passing, Review::Pending)))
}

pub fn ids(started: &[(String, Look)]) -> Vec<&str> {
    started.iter().map(|(id, _)| id.as_str()).collect()
}

/// A full read of a request that looks as `info` says: one check of the state's standing, the review as given, the conflicts and the head.
pub fn watched_of(info: &RequestInfo) -> Watched {
    let check = |status| forge::Check { name: "build".into(), status, url: None, external_url: None, duration: None, group: None };
    let checks = match info.checks {
        Checks::Passing => vec![check(forge::CheckStatus::Passing)],
        Checks::Failing => vec![check(forge::CheckStatus::Failing)],
        Checks::Running => vec![check(forge::CheckStatus::Running)],
        Checks::None | Checks::Unknown => Vec::new(),
    };
    Watched {
        details: forge::RequestDetails {
            number: info.number,
            forge: info.forge,
            host: info.host.clone(),
            url: info.url.clone(),
            state: forge::RequestState::Open,
            title: info.title.clone(),
            description: String::new(),
            description_cut: false,
            author: "me".into(),
            draft: info.draft,
            source_branch: "fix".into(),
            target_branch: info.target_branch.clone(),
            head_sha: info.head_sha.clone(),
            diff_refs: None,
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            conflicts: info.conflicts,
            mergeable: Some(!info.conflicts),
            checks,
            checks_more: false,
        },
        review: info.review,
        remarks: Vec::new(),
        unresolved: None,
        reads: None,
    }
}

/// Where `info`'s request is: the project its address names.
pub fn known_of(info: &RequestInfo) -> Known {
    let repo_arg = if info.host == "gitlab.com" || info.forge == Forge::Github { "a/b".to_string() } else { format!("https://{}/a/b", info.host) };
    Known { origin: rundr_explain::change::Origin { forge: info.forge, repo_arg }, number: info.number }
}

pub fn step_of(read: Watched) -> Step {
    let known = known_of(&read.info());
    Step::Read { known, fingerprint: Some(Fingerprint { status: format!("{:?}", read.details.checks), remarks: String::new() }), read: Box::new(read) }
}

/// What a poll answers for a request that looks as `r` says (none: no open request), or its failure.
pub fn reply(r: Result<Option<RequestInfo>, ForgeError>) -> Result<Reply, ForgeError> {
    r.map(|found| Reply { viewer: None, step: found.map_or(Step::NoRequest, |info| step_of(watched_of(&info))) })
}

/// Starts and ends one space's poll, at `t0 + secs`.
pub fn answer(w: &mut Watcher, id: &str, l: &Look, r: Result<Option<RequestInfo>, ForgeError>, t0: Instant, secs: u64) -> Vec<Notice> {
    w.finish(id, l, reply(r), at(t0, secs))
}
