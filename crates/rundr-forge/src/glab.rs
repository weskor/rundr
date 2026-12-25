//! What `glab` says and how it is told apart: the failure kinds, `glab auth status`, and what is known of a host's GraphQL.
//!
//! Everything here is pure or keeps a little memory; nothing starts a process. The evidence is t3code's (MIT, T3 Tools Inc.:
//! `packages/source-control-gitlab/src/server/GitLabCli.ts`, `gitLabAuthStatus.ts`, `gitLabDiscovery.test.ts` and
//! `apps/server/src/vcs/VcsProcess.ts`), which runs `glab` in production. It does not read `glab`'s exit codes at all, only its text, and so
//! does this: a failed run is one of the kinds in [`Failure`] by what its stderr says.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rundr_git::model::Forge;

/// Why a forge CLI run that exited non-zero failed, as far as its words say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No login, an expired one, or a refused token.
    Authentication,
    RateLimited,
    /// The CLI could not reach the forge.
    Offline,
    /// A missing project or request (`glab` prints a bare 404).
    NotFound,
    Other,
}

/// What `glab` prints when it has no login for a host or its login was refused. t3code's `classifyGlabFailure` (`glab auth login`, the
/// `invalid_grant` of an expired OAuth refresh) and its generic list (`VcsProcess.classifyNonZeroExit`), plus what `glab auth status` prints
/// (`gitLabDiscovery.test.ts`: `has not been authenticated`, `No GitLab instances have been authenticated`, a `401 Unauthorized` API call).
const GLAB_AUTH: [&str; 9] = [
    "glab auth login",
    "invalid_grant",
    "authentication failed",
    "not logged in",
    "no oauth token",
    "unauthorized",
    "has not been authenticated",
    "have been authenticated with glab",
    "no token found",
];

/// What `gh` prints for the same (read from real runs: `gh` exits 4 when it needs a login, and says `gh auth login` or `GH_TOKEN`).
const GH_AUTH: [&str; 8] = ["gh auth login", "gh_token", "http 401", "bad credentials", "authentication failed", "not logged in", "no oauth token", "unauthorized"];

/// t3code's rate-limit words (`VcsProcess.classifyNonZeroExit`), the same for both CLIs.
const RATE_LIMIT: [&str; 5] = ["api rate limit", "rate limit exceeded", "secondary rate limit", "too many requests", "http 429"];

/// The words of Go's network errors, which both CLIs print as they are (`dial tcp: lookup gitlab.example: no such host`).
const OFFLINE: [&str; 12] = [
    "dial tcp",
    "no such host",
    "connection refused",
    "network is unreachable",
    "no route to host",
    "i/o timeout",
    "check your internet connection",
    "could not resolve host",
    "temporary failure in name resolution",
    "tls handshake",
    "proxyconnect",
    "connection reset",
];

fn any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// What a failed run of `forge`'s CLI was, from its exit status and its lower-cased stderr and message. Authentication comes first, then the
/// rate limit, then the network, then a missing request: t3code's order, where `glab` prints a bare `404 Not Found` (and `not found`) for a
/// project or merge request that is not there or that the account cannot see.
pub fn failure_of(forge: Forge, exit: i32, text: &str) -> Failure {
    let auth = match forge {
        Forge::Github => exit == 4 || any(text, &GH_AUTH),
        Forge::Gitlab => any(text, &GLAB_AUTH),
    };
    if auth {
        Failure::Authentication
    } else if any(text, &RATE_LIMIT) {
        Failure::RateLimited
    } else if any(text, &OFFLINE) {
        Failure::Offline
    } else if match forge {
        Forge::Github => text.contains("could not resolve to a pullrequest"),
        Forge::Gitlab => text.contains("not found") || text.contains("404"),
    } {
        Failure::NotFound
    } else {
        Failure::Other
    }
}

// ---- glab auth status ----------------------------------------------------------------------------------------------------------------

/// One host `glab auth status` printed, and who `glab` is signed in as there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthHost {
    /// Lower case, with its port where it has one.
    pub host: String,
    /// The account of the `Logged in to <host> as <account>` line; none where there is no such line (a refused token, no token found).
    pub account: Option<String>,
}

/// Whether `glab` has a login for a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    SignedIn(String),
    /// Listed with no `Logged in` line, or glab has no login for any host at all.
    SignedOut,
    /// `glab` did not say anything about this host (it is not in the output).
    Unknown,
}

fn host_line(line: &str) -> bool {
    let name = match line.rsplit_once(':') {
        Some((n, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => line,
    };
    let bracketed = name.starts_with('[') && name.ends_with(']') && name.len() > 2 && name[1..name.len() - 1].bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.');
    let plain = !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.as_bytes()[name.len() - 1].is_ascii_alphanumeric();
    plain || bracketed
}

/// The account in a `Logged in to <host> as <account> (<where the token is kept>)` line, found anywhere in `text`.
fn logged_in_as(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let from = lower.find("logged in to ")?;
    let rest = &text[from + "logged in to ".len()..];
    let lower_rest = &lower[from + "logged in to ".len()..];
    let at = lower_rest.find(" as ")?;
    let tail = rest[at + 4..].trim_start();
    let account: String = tail.chars().take_while(|c| !c.is_whitespace() && *c != '(').collect();
    (!account.is_empty()).then_some(account)
}

/// The hosts of `glab auth status [--all]`'s text and the account of each. A host is an unindented line that looks like one; what is indented
/// under it is its own (t3code's `parseGitLabAuthStatusHosts`, which reads these shapes from `glab` 1.5x to 1.12x: `gitlab.com`, then
/// `  ✓ Logged in to gitlab.com as gitlab-user (/home/user/.config/glab-cli/config.yml)`, or `  x gitlab.gnome.org: API call failed: GET
/// https://gitlab.gnome.org/api/v4/user: 401 {message: 401 Unauthorized}`).
pub fn parse_auth_status(text: &str) -> Vec<AuthHost> {
    let mut hosts: Vec<AuthHost> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let flush = |current: &mut Option<(String, Vec<&str>)>, hosts: &mut Vec<AuthHost>| {
        if let Some((host, lines)) = current.take() {
            hosts.push(AuthHost { host, account: logged_in_as(&lines.join("\n")) });
        }
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if raw.len() == raw.trim_start().len() && host_line(line) {
            flush(&mut current, &mut hosts);
            current = Some((line.to_ascii_lowercase(), Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    flush(&mut current, &mut hosts);
    hosts
}

/// Whether `glab` is signed in to `host`, from the text of `glab auth status` (stdout and stderr together; it exits 1 when a host's login is
/// refused). A text with no host in it that says no instance has been authenticated is signed out for every host.
pub fn auth_of(text: &str, host: &str) -> Auth {
    let host = host.to_ascii_lowercase();
    let hosts = parse_auth_status(text);
    match hosts.iter().find(|h| h.host == host) {
        Some(AuthHost { account: Some(account), .. }) => Auth::SignedIn(account.clone()),
        Some(_) => Auth::SignedOut,
        None if hosts.is_empty() && text.to_ascii_lowercase().contains("no gitlab instances have been authenticated") => Auth::SignedOut,
        None => Auth::Unknown,
    }
}

// ---- what a host's GraphQL can do ----------------------------------------------------------------------------------------------------------

/// Which reads a GitLab host has answered. A host that refuses the whole query (an older self-hosted GitLab, a field it does not know fails
/// the whole query) is asked a leaner one, and then REST; the answer is remembered so the next poll does not start at the top again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// The full query, with the discussions.
    Full,
    /// The query without the discussions.
    Lean,
    /// GraphQL is not used: the fields come from REST.
    Rest,
}

/// How long a refusal is remembered: a host's GitLab version only changes on upgrade (t3code remembers its version read for an hour).
pub const REFUSAL_MEMORY: Duration = Duration::from_secs(60 * 60);

static MEMORY: Mutex<Option<HashMap<String, (Reads, Instant)>>> = Mutex::new(None);

fn memory<R>(f: impl FnOnce(&mut HashMap<String, (Reads, Instant)>) -> R) -> R {
    let mut guard = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// What to try first against `host`: what worked, or [`Reads::Full`] for a host not tried and for one whose refusal is over an hour old.
pub fn reads_for(host: &str) -> Reads {
    memory(|m| match m.get(&host.to_ascii_lowercase()) {
        Some((reads, at)) if *reads == Reads::Full || at.elapsed() < REFUSAL_MEMORY => *reads,
        _ => Reads::Full,
    })
}

pub fn remember_reads(host: &str, reads: Reads) {
    memory(|m| {
        m.insert(host.to_ascii_lowercase(), (reads, Instant::now()));
    });
}

/// Forgets what is known of one host (`None`: every host), so the next read starts at the top and the host is asked about again:
/// `requests.refresh`.
pub fn forget_reads(host: Option<&str>) {
    memory(|m| match host {
        Some(h) => {
            m.remove(&h.to_ascii_lowercase());
        }
        None => m.clear(),
    });
    claims(|c| match host {
        Some(h) => {
            c.remove(&h.to_ascii_lowercase());
        }
        None => c.clear(),
    });
}

// ---- a host that is not named GitLab ---------------------------------------------------------------------------------------------------------

/// How long "`glab` is not signed in to this host" is remembered: a remote on any other host (Bitbucket, Gitea) is asked about at most this often.
/// "Is signed in" is kept for the run.
pub const NOT_GITLAB_MEMORY: Duration = Duration::from_secs(5 * 60);

static CLAIMS: Mutex<Option<HashMap<String, (bool, Instant)>>> = Mutex::new(None);

fn claims<R>(f: impl FnOnce(&mut HashMap<String, (bool, Instant)>) -> R) -> R {
    let mut guard = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// Whether `host` was found to be a GitLab `glab` is signed in to: what was found, or none for a host not asked about (or whose "no" is over
/// [`NOT_GITLAB_MEMORY`] old).
pub fn claimed(host: &str) -> Option<bool> {
    claims(|c| match c.get(&host.to_ascii_lowercase()) {
        Some((yes, at)) if *yes || at.elapsed() < NOT_GITLAB_MEMORY => Some(*yes),
        _ => None,
    })
}

pub fn claim(host: &str, yes: bool) {
    claims(|c| {
        c.insert(host.to_ascii_lowercase(), (yes, Instant::now()));
    });
}
