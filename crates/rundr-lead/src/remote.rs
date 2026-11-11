//! Which forge a repository lives on, from its `origin` URL.

use crate::exec;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Github,
    Gitlab,
}

impl Forge {
    /// The command line tool that talks to it.
    pub fn tool(self) -> &'static str {
        match self {
            Forge::Github => "gh",
            Forge::Gitlab => "glab",
        }
    }

    /// What it calls a review request.
    pub fn request(self) -> &'static str {
        match self {
            Forge::Github => "pull request",
            Forge::Gitlab => "merge request",
        }
    }
}

/// A remote URL taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    /// Lowercase host. A port is kept only for http(s), where it is part of the address; an ssh port is not.
    pub host: String,
    /// `owner/repo`, or `group/subgroup/repo` on GitLab; no `.git`, no slashes at the ends.
    pub path: String,
}

/// Reads `https://host/o/r.git`, `https://user:token@host/o/r`, `ssh://git@host:2222/o/r.git`,
/// `git@host:o/r.git` and `git://host/o/r`. Local paths and `file://` URLs have no forge: `None`.
pub fn parse_remote(url: &str) -> Option<Remote> {
    let url = url.trim();
    let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
        let keep_port = matches!(scheme, "http" | "https");
        if scheme == "file" {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let host = if keep_port { authority } else { authority.split(':').next()? };
        (host, path)
    } else {
        // scp-like: [user@]host:path. Paths with a slash before the colon are local.
        let (authority, path) = url.split_once(':')?;
        if authority.contains('/') || path.starts_with('/') && authority.is_empty() {
            return None;
        }
        (authority.rsplit_once('@').map_or(authority, |(_, h)| h), path)
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
    if host.is_empty() || !path.contains('/') {
        return None;
    }
    Some(Remote { host: host.to_lowercase(), path: path.to_owned() })
}

/// The forge for a host: github.com is GitHub; any other host is GitLab unless `gh` is signed in to it
/// (GitHub Enterprise). `gh_knows` is only asked for hosts that are not github.com.
pub fn forge_for(host: &str, gh_knows: impl FnOnce(&str) -> bool) -> Forge {
    let bare = host.split(':').next().unwrap_or(host);
    if bare == "github.com" || gh_knows(host) { Forge::Github } else { Forge::Gitlab }
}

/// `gh auth status --hostname host` succeeds: gh is installed and signed in there.
fn gh_knows(host: &str) -> bool {
    exec::run("gh", &["auth", "status", "--hostname", host], None, exec::TIMEOUT).is_ok_and(|o| o.ok)
}

/// The forge of a remote URL, asking `gh` about hosts that are not github.com.
pub fn detect(remote: &Remote) -> Forge {
    forge_for(&remote.host, gh_knows)
}

/// The `origin` URL of a repository or worktree, if it has one.
pub fn origin_url(dir: &Path) -> Option<String> {
    exec::git(dir, &["remote", "get-url", "origin"]).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(host: &str, path: &str) -> Option<Remote> {
        Some(Remote { host: host.into(), path: path.into() })
    }

    #[test]
    fn every_common_url_shape_gives_host_and_path() {
        assert_eq!(parse_remote("https://github.com/cli/cli.git"), remote("github.com", "cli/cli"));
        assert_eq!(parse_remote("https://github.com/cli/cli"), remote("github.com", "cli/cli"));
        assert_eq!(parse_remote("https://oauth2:glpat-xyz@gitlab.example.com/group/sub/app.git\n"), remote("gitlab.example.com", "group/sub/app"));
        assert_eq!(parse_remote("git@github.com:cli/cli.git"), remote("github.com", "cli/cli"));
        assert_eq!(parse_remote("git@GitLab.Example.com:group/sub/app.git"), remote("gitlab.example.com", "group/sub/app"));
        assert_eq!(parse_remote("ssh://git@gitlab.example.com:2222/group/app.git"), remote("gitlab.example.com", "group/app"));
        assert_eq!(parse_remote("https://gitlab.example.com:8443/group/app"), remote("gitlab.example.com:8443", "group/app"));
        assert_eq!(parse_remote("git://github.com/o/r.git/"), remote("github.com", "o/r"));
    }

    #[test]
    fn local_remotes_have_no_forge() {
        assert_eq!(parse_remote("/srv/git/app.git"), None);
        assert_eq!(parse_remote("../app"), None);
        assert_eq!(parse_remote("file:///srv/git/app.git"), None);
        assert_eq!(parse_remote("https://github.com/"), None);
        assert_eq!(parse_remote(""), None);
    }

    #[test]
    fn github_dot_com_is_github_and_unknown_hosts_are_gitlab_unless_gh_knows_them() {
        let never = |_: &str| panic!("github.com needs no question");
        assert_eq!(forge_for("github.com", never), Forge::Github);
        assert_eq!(forge_for("gitlab.com", |_| false), Forge::Gitlab);
        assert_eq!(forge_for("git.company.nl", |_| false), Forge::Gitlab);
        assert_eq!(forge_for("ghe.company.com", |h| h == "ghe.company.com"), Forge::Github);
    }
}
