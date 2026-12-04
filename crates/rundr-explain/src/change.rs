//! Turns what the user typed (a commit, a range, a PR number) or the folder of a space into two full commit ids.
//! User text reaches git only as the operand of `rev-parse --verify --end-of-options`; every later command gets the
//! 40-hex ids that came back. Port of `tools/explain-mr/src/core/change.ts`, plus [`for_space`].

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha1::{Digest, Sha1};

use crate::git::{GitError, GitErrorCode, RunOptions, run_git, run_tool};
use crate::model::{ChangeSpec, Commit, Forge, ResolvedChange, Sha, Target};
use crate::paths::resolve_path;

/// Anything wrong with the requested change: the CLI exits 1 on it, the app shows the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeError(String);

impl ChangeError {
    pub fn new(message: impl Into<String>) -> Self {
        ChangeError(message.into())
    }

    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ChangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for ChangeError {}

impl From<GitError> for ChangeError {
    fn from(err: GitError) -> Self {
        ChangeError(err.message)
    }
}

/// The id git gives the tree with no files: the base of a commit that has no parent.
pub const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

const FORGE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_COMMITS: usize = 1000;

pub(crate) fn is_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn json(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_name_part(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| is_word(c) || c == '.' || c == '-')
}

/// Checks the text of `--ref` (one revision, `a..b` or `a...b`) without running anything. Returns what is wrong
/// with it. Whether each side names a commit is [`resolve`]'s job.
pub fn validate_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty() {
        return Err("The revision is empty.".to_string());
    }
    let shown = if rev.chars().count() > 80 {
        json(&format!("{}…", rev.chars().take(80).collect::<String>()))
    } else {
        json(rev)
    };
    if rev.chars().count() > 1000 {
        return Err(format!("Revision {shown} is too long."));
    }
    if rev.starts_with('-') {
        return Err(format!("Revision {shown} starts with \"-\"."));
    }
    if rev.chars().any(|c| c.is_whitespace() || c == '\u{feff}') {
        return Err(format!("Revision {shown} contains whitespace."));
    }
    if rev.chars().any(|c| c.is_control()) {
        return Err(format!("Revision {shown} contains a control character."));
    }
    // Runs of two or more dots.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let bytes = rev.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'.' {
                i += 1;
            }
            if i - start >= 2 {
                runs.push((start, i - start));
            }
        } else {
            i += 1;
        }
    }
    if runs.len() > 1 || runs.first().is_some_and(|(_, len)| *len > 3) {
        return Err(format!("Revision {shown} has more than one \"..\" or \"...\" separator."));
    }
    if let Some(&(at, len)) = runs.first() {
        let (left, right) = (&rev[..at], &rev[at + len..]);
        if left.is_empty() || right.is_empty() {
            return Err(format!("Range {shown} needs a revision on both sides."));
        }
        if right.starts_with('-') {
            return Err(format!("Revision {} starts with \"-\".", json(right)));
        }
    }
    Ok(())
}

/// A PR or MR number: 1 to 9 digits and nothing else, checked before any spawn.
pub fn validate_pr(pr: &str) -> Result<u32, String> {
    let ok = (1..=9).contains(&pr.len()) && pr.bytes().all(|b| b.is_ascii_digit());
    match pr.parse::<u32>() {
        Ok(n) if ok => Ok(n),
        _ => Err("A PR or MR number is 1 to 9 digits and nothing else.".to_string()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Origin {
    pub forge: Forge,
    /// The value for `-R`: `owner/name`, with the host when it is not the forge's public one.
    pub repo_arg: String,
}

/// `[scheme]://[userinfo@]host[:port]/path`: the host and the path.
fn split_url(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() || !chars.all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) {
        return None;
    }
    fn after_host(rest: &str) -> Option<(&str, &str)> {
        let end = rest.find(['/', ':'])?;
        let (host, tail) = rest.split_at(end);
        if host.is_empty() {
            return None;
        }
        let tail = if let Some(port) = tail.strip_prefix(':') {
            let digits = port.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 { return None } else { &port[digits..] }
        } else {
            tail
        };
        let path = tail.strip_prefix('/')?;
        if path.is_empty() { None } else { Some((host, path)) }
    }
    let userinfo = rest.find(['@', '/']).filter(|at| rest.as_bytes()[*at] == b'@');
    userinfo.and_then(|at| after_host(&rest[at + 1..])).or_else(|| after_host(rest))
}

/// `[user@]host:path`, where the path does not start with `/`.
fn split_scp(url: &str) -> Option<(&str, &str)> {
    fn after_host(rest: &str) -> Option<(&str, &str)> {
        let (host, path) = rest.split_once(':')?;
        if host.is_empty() || host.contains('/') || path.is_empty() || path.starts_with('/') {
            return None;
        }
        Some((host, path))
    }
    let userinfo = url.find(['@', '/', ':']).filter(|at| *at > 0 && url.as_bytes()[*at] == b'@');
    userinfo.and_then(|at| after_host(&url[at + 1..])).or_else(|| after_host(url))
}

/// The host (lower case, no port) and the path (no `.git`, no trailing slash) of a remote URL, where both are names that are safe to hand to a
/// CLI; none for anything else. Pure.
pub fn remote_parts(url: &str) -> Option<(String, String)> {
    let (host, path) = split_url(url).or_else(|| split_scp(url))?;
    let host = host.to_ascii_lowercase();
    let slug = path.trim_end_matches('/');
    let slug = slug.strip_suffix(".git").unwrap_or(slug);
    if !is_name_part(&host) || host.starts_with('-') {
        return None;
    }
    if slug.split('/').any(|s| !is_name_part(s) || s.starts_with('-')) {
        return None;
    }
    Some((host, slug.to_string()))
}

/// A GitLab project on `host`: `group/name`, and subgroups, so at least two segments; `owner/name` for gitlab.com, the full URL for another host
/// (what `glab -R` takes).
pub fn gitlab_origin(host: &str, slug: &str) -> Option<Origin> {
    if slug.split('/').count() < 2 {
        return None;
    }
    let repo_arg = if host == "gitlab.com" { slug.to_string() } else { format!("https://{host}/{slug}") };
    Some(Origin { forge: Forge::Gitlab, repo_arg })
}

/// Reads the forge and the repository out of an `origin` URL by the host's name (`github` or `gitlab` in it). `None` when it is neither GitHub
/// nor GitLab by name: a self-hosted GitLab with another name is told by `glab` (`forge::request_for_branch`). Pure.
pub fn parse_origin(url: &str) -> Option<Origin> {
    let (host, slug) = remote_parts(url)?;
    if host.contains("github") {
        if slug.split('/').count() != 2 {
            return None;
        }
        let repo_arg = if host == "github.com" { slug } else { format!("{host}/{slug}") };
        return Some(Origin { forge: Forge::Github, repo_arg });
    }
    if host.contains("gitlab") {
        return gitlab_origin(&host, &slug);
    }
    None
}

fn git(root: &Path, args: &[&str], timeout: Option<Duration>) -> Result<String, GitError> {
    let mut opts = RunOptions::new(root);
    if let Some(t) = timeout {
        opts = opts.timeout(t);
    }
    Ok(run_git(args, opts)?.text())
}

struct Repo {
    root: PathBuf,
    key: String,
    name: String,
}

fn locate_repo(repo: &Path) -> Result<Repo, ChangeError> {
    if repo.as_os_str().is_empty() {
        return Err(ChangeError::new("No repository path was given."));
    }
    let given = resolve_path(&std::env::current_dir().unwrap_or_default(), repo);
    if !given.is_dir() {
        return Err(ChangeError::new(format!("{} is not a directory.", given.display())));
    }
    let located = match git(&given, &["rev-parse", "--git-common-dir", "--is-bare-repository"], None) {
        Ok(text) => text,
        Err(err) if err.code == GitErrorCode::NotFound => return Err(err.into()),
        Err(_) => return Err(ChangeError::new(format!("{} is not inside a git repository.", given.display()))),
    };
    let mut lines = located.lines();
    let common_raw = lines.next().unwrap_or("");
    let bare = lines.next() == Some("true");
    let common = given
        .join(common_raw)
        .canonicalize()
        .map_err(|err| ChangeError::new(format!("{} is not inside a git repository ({err}).", given.display())))?;
    let root = if bare {
        common.clone()
    } else {
        PathBuf::from(git(&given, &["rev-parse", "--show-toplevel"], None)?.trim_end_matches('\n'))
    };

    // Named after the main checkout, so every worktree of one repository shares its sessions.
    let base_name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let raw = if base_name(&common) == ".git" {
        common.parent().map(base_name).unwrap_or_default()
    } else {
        let n = base_name(&common);
        n.strip_suffix(".git").map(str::to_string).unwrap_or(n)
    };
    let safe: String = raw.chars().map(|c| if is_word(c) || c == '.' || c == '-' { c } else { '_' }).collect();
    let name = if safe.chars().all(|c| c == '.') { "repo".to_string() } else { safe };
    let digest = Sha1::digest(common.to_string_lossy().as_bytes());
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    Ok(Repo { root, key: format!("{name}-{hex}"), name })
}

/// The one place user text is handed to git.
fn verify_commit(root: &Path, rev: &str) -> Result<Sha, ChangeError> {
    let not_a_commit = || ChangeError::new(format!("{} does not name a commit in {}.", json(rev), root.display()));
    let out = match git(root, &["rev-parse", "--verify", "--end-of-options", &format!("{rev}^{{commit}}")], None) {
        Ok(out) => out,
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => return Err(not_a_commit()),
        Err(err) => return Err(err.into()),
    };
    let sha = out.trim();
    if is_sha(sha) { Ok(sha.to_string()) } else { Err(not_a_commit()) }
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn merge_base(root: &Path, a: &str, b: &str) -> Result<Sha, ChangeError> {
    let out = match git(root, &["merge-base", a, b], None) {
        Ok(out) => out,
        Err(err) if err.code == GitErrorCode::Exit(1) => {
            return Err(ChangeError::new(format!("{} and {} have no common ancestor.", short(a), short(b))));
        }
        Err(err) => return Err(err.into()),
    };
    let sha = out.trim().lines().next().unwrap_or("");
    if is_sha(sha) {
        Ok(sha.to_string())
    } else {
        Err(ChangeError::new(format!("Could not find the merge base of {} and {}.", short(a), short(b))))
    }
}

fn has_commit(root: &Path, sha: &str) -> bool {
    git(root, &["cat-file", "-e", &format!("{sha}^{{commit}}")], None).is_ok()
}

fn list_commits(root: &Path, base: &str, head: &str) -> Result<Vec<Commit>, ChangeError> {
    let range = if base == EMPTY_TREE { head.to_string() } else { format!("{base}..{head}") };
    let max = format!("--max-count={MAX_COMMITS}");
    let out = git(
        root,
        &["log", "--reverse", "--no-show-signature", &max, "--format=%H%x1f%s%x1f%b%x1e", &range, "--"],
        None,
    )?;
    let mut commits = Vec::new();
    for record in out.split('\x1e') {
        let mut fields = record.trim_start_matches('\n').split('\x1f');
        let (Some(sha), Some(subject)) = (fields.next(), fields.next()) else { continue };
        if !is_sha(sha) {
            continue;
        }
        let body = fields.next().unwrap_or("").trim_end();
        commits.push(Commit { sha: sha.to_string(), subject: subject.to_string(), body: body.to_string() });
    }
    Ok(commits)
}

struct ForgeChange {
    title: String,
    description: String,
    base_oid: Sha,
    head_oid: Sha,
}

fn text_field<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(serde_json::Value::as_str)
}

fn view_on_forge(root: &Path, origin: &Origin, pr: &str) -> Result<ForgeChange, ChangeError> {
    let github = origin.forge == Forge::Github;
    let (cmd, what) = if github { ("gh", format!("PR #{pr}")) } else { ("glab", format!("MR !{pr}")) };
    let args: Vec<&str> = if github {
        vec!["pr", "view", pr, "-R", &origin.repo_arg, "--json", "title,body,baseRefOid,headRefOid"]
    } else {
        vec!["mr", "view", pr, "-R", &origin.repo_arg, "-F", "json"]
    };
    let out = run_tool(cmd, &args, RunOptions::new(root).timeout(FORGE_TIMEOUT))
        .map_err(|err| ChangeError::new(format!("Could not read {what} of {}: {}", origin.repo_arg, err.message)))?;
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| ChangeError::new(format!("{cmd} did not print JSON for {what}.")))?;
    let null = serde_json::Value::Null;
    let refs = parsed.get("diff_refs").unwrap_or(&null);
    let (base_oid, head_oid) = if github {
        (text_field(&parsed, "baseRefOid"), text_field(&parsed, "headRefOid"))
    } else {
        (text_field(refs, "base_sha"), text_field(refs, "head_sha").or_else(|| text_field(&parsed, "sha")))
    };
    let (Some(base_oid), Some(head_oid)) = (base_oid.filter(|s| is_sha(s)), head_oid.filter(|s| is_sha(s))) else {
        return Err(ChangeError::new(format!("{cmd} did not give the base and head commits of {what}.")));
    };
    Ok(ForgeChange {
        title: text_field(&parsed, "title").unwrap_or("").to_string(),
        description: text_field(&parsed, if github { "body" } else { "description" }).unwrap_or("").to_string(),
        base_oid: base_oid.to_string(),
        head_oid: head_oid.to_string(),
    })
}

/// Brings the PR's commits into the object database when they are not there yet. Nothing else in the reviewed
/// repository changes: no refs, no FETCH_HEAD, no working tree.
fn fetch_missing(root: &Path, origin: &Origin, pr: &str, change: &ForgeChange) -> Result<(), ChangeError> {
    let present = || has_commit(root, &change.head_oid) && has_commit(root, &change.base_oid);
    if present() {
        return Ok(());
    }
    let fetch = ["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", "--no-auto-gc", "--refmap=", "origin"];
    let pr_ref = if origin.forge == Forge::Github { format!("pull/{pr}/head") } else { format!("merge-requests/{pr}/head") };
    let mut failure = String::new();
    for what in [vec![change.head_oid.as_str(), change.base_oid.as_str()], vec![pr_ref.as_str()]] {
        let args: Vec<&str> = fetch.iter().copied().chain(what).collect();
        if let Err(err) = git(root, &args, Some(FORGE_TIMEOUT)) {
            failure = err.message;
        }
        if present() {
            return Ok(());
        }
    }
    let detail = if failure.is_empty() { String::new() } else { format!(" ({failure})") };
    Err(ChangeError::new(format!(
        "The commits of #{pr} are not in {} and could not be fetched from origin{detail}. Run \"git fetch origin\" there and try again.",
        root.display()
    )))
}

enum Kind<'a> {
    Pr(u32),
    Range(&'a str),
    Commit(&'a str),
}

/// Everything that can be refused without starting a process.
fn check_spec(spec: &ChangeSpec) -> Result<Kind<'_>, ChangeError> {
    match &spec.target {
        Target::Pr(pr) => validate_pr(pr).map(Kind::Pr).map_err(ChangeError::new),
        Target::Range(rev) => {
            validate_rev(rev).map_err(ChangeError::new)?;
            if rev.contains("..") {
                Ok(Kind::Range(rev))
            } else {
                Err(ChangeError::new(format!("{} is not a range: write it as a..b or a...b.", json(rev))))
            }
        }
        Target::Commit(rev) => {
            validate_rev(rev).map_err(ChangeError::new)?;
            if rev.contains("..") {
                Err(ChangeError::new(format!("{} is a range, not one commit.", json(rev))))
            } else {
                Ok(Kind::Commit(rev))
            }
        }
    }
}

struct Named {
    title: String,
    description: String,
    commits: Vec<Commit>,
}

/// Without a forge, the change is named after its oldest commit (its message, when it is the only one), else after
/// its label.
fn name_change(root: &Path, base: &str, head: &str, label: &str, forge: Option<&ForgeChange>) -> Result<Named, ChangeError> {
    let commits = list_commits(root, base, head)?;
    let first = commits.first();
    let own_title = forge
        .map(|f| f.title.as_str())
        .filter(|t| !t.is_empty())
        .or(first.map(|c| c.subject.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or(label)
        .to_string();
    let own_description = match (forge, first) {
        (Some(f), _) => f.description.clone(),
        (None, Some(c)) if commits.len() == 1 => c.body.clone(),
        _ => String::new(),
    };
    Ok(Named { title: own_title, description: own_description, commits })
}

fn resolve_checked(spec: &ChangeSpec, kind: Kind<'_>) -> Result<ResolvedChange, ChangeError> {
    let Repo { root, key, name } = locate_repo(&spec.repo)?;
    let (base, head, label, pr, forge, forge_change);
    match kind {
        Kind::Pr(n) => {
            let pr_text = n.to_string();
            let url = git(&root, &["config", "--get", "remote.origin.url"], None).map(|s| s.trim().to_string()).unwrap_or_default();
            if url.is_empty() {
                return Err(ChangeError::new(format!(
                    "{} has no \"origin\" remote, so a PR number cannot be looked up.",
                    root.display()
                )));
            }
            let origin = parse_origin(&url)
                .ok_or_else(|| ChangeError::new("The \"origin\" remote is not a GitHub or GitLab repository URL."))?;
            let found = view_on_forge(&root, &origin, &pr_text)?;
            fetch_missing(&root, &origin, &pr_text, &found)?;
            head = found.head_oid.clone();
            base = merge_base(&root, &found.base_oid, &head)?;
            pr = Some(n);
            forge = Some(origin.forge);
            label = format!("{name} #{n}");
            forge_change = Some(found);
        }
        Kind::Range(range) => {
            let separator = if range.contains("...") { "..." } else { ".." };
            let (left_text, right_text) = range.split_once(separator).unwrap_or((range, ""));
            let left = verify_commit(&root, left_text)?;
            head = verify_commit(&root, right_text)?;
            base = if separator == "..." { merge_base(&root, &left, &head)? } else { left };
            label = format!("{name} {}..{}", short(&base), short(&head));
            (pr, forge, forge_change) = (None, None, None);
        }
        Kind::Commit(rev) => {
            head = verify_commit(&root, rev)?;
            let parents = git(&root, &["rev-list", "--parents", "-n", "1", &head, "--"], None)?;
            let parent = parents.trim().split(' ').nth(1);
            base = match parent {
                Some(p) if is_sha(p) => p.to_string(),
                _ => EMPTY_TREE.to_string(),
            };
            label = format!("{name} {}", short(&head));
            (pr, forge, forge_change) = (None, None, None);
        }
    }

    let named = name_change(&root, &base, &head, &label, forge_change.as_ref())?;
    Ok(ResolvedChange {
        repo_root: root.to_string_lossy().into_owned(),
        repo_key: key,
        base,
        head,
        title: match &spec.title {
            Some(t) if !t.trim().is_empty() => t.clone(),
            _ => named.title,
        },
        description: spec.description.clone().unwrap_or(named.description),
        commits: named.commits,
        pr,
        forge,
        label,
        against: None,
        branch: None,
        worktree: false,
    })
}

/// Resolves a change against the repository's object database. Fails with a [`ChangeError`] for anything the user
/// can fix: bad revision text, an unknown commit, no forge CLI.
pub fn resolve(spec: &ChangeSpec) -> Result<ResolvedChange, ChangeError> {
    let kind = check_spec(spec)?;
    resolve_checked(spec, kind)
}

/// What a space's work is compared against: the commit, and the name to show for it (`origin/main`). `sha` is `None` where nothing is
/// (the default branch itself with no upstream): the change is then empty.
struct Compared {
    sha: Option<Sha>,
    against: Option<String>,
}

/// `refs/remotes/origin/main` as `origin/main`, `refs/heads/main` as `main`.
fn short_ref(full: &str) -> &str {
    full.strip_prefix("refs/remotes/").or_else(|| full.strip_prefix("refs/heads/")).unwrap_or(full)
}

/// The commit a fixed, fully spelled ref names, or `None` when there is no such ref.
fn ref_commit(root: &Path, full: &str) -> Option<Sha> {
    let out = git(root, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{full}^{{commit}}")], None).ok()?;
    let sha = out.trim();
    is_sha(sha).then(|| sha.to_string())
}

fn config(root: &Path, key: &str) -> Option<String> {
    let out = git(root, &["config", "--get", key], None).ok()?;
    Some(out.trim().to_string()).filter(|v| !v.is_empty())
}

/// The full ref the branch tracks (`refs/remotes/origin/develop`) and the name of the branch it tracks there (`develop`); `None`
/// without an upstream, or when the upstream's branch has gone from the remote.
fn upstream_of(root: &Path, branch: &str) -> Option<(String, String)> {
    let merge = config(root, &format!("branch.{branch}.merge"))?;
    let full = git(root, &["rev-parse", "--symbolic-full-name", "@{upstream}"], None).ok()?;
    let full = full.trim();
    full.starts_with("refs/").then(|| (full.to_string(), merge.strip_prefix("refs/heads/").unwrap_or(&merge).to_string()))
}

/// The repository's default branch as a full ref and its name: `<remote>/HEAD` (resolved), `<remote>/main`, `<remote>/master` for each of
/// `remotes` in turn, then the local `main` and `master`.
fn default_branch(root: &Path, remotes: &[String]) -> Option<(String, String)> {
    for remote in remotes {
        let prefix = format!("refs/remotes/{remote}/");
        let head = git(root, &["symbolic-ref", "--quiet", &format!("{prefix}HEAD")], None).ok();
        if let Some(full) = head.as_deref().map(str::trim)
            && let Some(name) = full.strip_prefix(&prefix)
            && ref_commit(root, full).is_some()
        {
            return Some((full.to_string(), name.to_string()));
        }
        for name in ["main", "master"] {
            let full = format!("{prefix}{name}");
            if ref_commit(root, &full).is_some() {
                return Some((full, name.to_string()));
            }
        }
    }
    ["main", "master"].into_iter().map(|name| (format!("refs/heads/{name}"), name.to_string())).find(|(full, _)| ref_commit(root, full).is_some())
}

/// What `HEAD` is compared against. The branch's own `@{upstream}` is that only where it is another branch (the user said where this
/// one merges: `--track origin/develop`, a branch stacked on another). Otherwise the target is the repository's default branch:
/// `refs/remotes/<remote>/HEAD`, `<remote>/main`, `<remote>/master`, `main`, `master`, the remote being the upstream's, then `origin`.
/// A pushed feature branch's own upstream is its own remote copy, which equals `HEAD`, so it is never the target. On the default branch
/// itself the target is its upstream (the unpushed commits), and nothing where it has none.
fn target_of(root: &Path, branch: &str) -> Result<Compared, ChangeError> {
    let upstream = (!branch.is_empty()).then(|| upstream_of(root, branch)).flatten();
    if let Some((full, name)) = &upstream
        && name != branch
        && let Some(sha) = ref_commit(root, full)
    {
        return Ok(Compared { sha: Some(sha), against: Some(short_ref(full).to_string()) });
    }
    let mut remotes = Vec::new();
    if !branch.is_empty()
        && let Some(remote) = config(root, &format!("branch.{branch}.remote")).filter(|r| r != ".")
    {
        remotes.push(remote);
    }
    if !remotes.iter().any(|r| r == "origin") {
        remotes.push("origin".to_string());
    }
    let Some((full, name)) = default_branch(root, &remotes) else {
        let looked: Vec<String> = remotes
            .iter()
            .flat_map(|r| ["HEAD", "main", "master"].map(|n| format!("refs/remotes/{r}/{n}")))
            .chain(["refs/heads/main".to_string(), "refs/heads/master".to_string()])
            .collect();
        return Err(ChangeError::new(format!(
            "{} has no branch to compare against: there is no upstream on another branch, and none of {} exists.",
            root.display(),
            looked.join(", ")
        )));
    };
    if !branch.is_empty() && name == branch {
        return Ok(match upstream.and_then(|(full, _)| ref_commit(root, &full).map(|sha| (full, sha))) {
            Some((full, sha)) => Compared { sha: Some(sha), against: Some(short_ref(&full).to_string()) },
            None => Compared { sha: None, against: None },
        });
    }
    let sha = ref_commit(root, &full).ok_or_else(|| ChangeError::new(format!("{full} does not name a commit in {}.", root.display())))?;
    Ok(Compared { sha: Some(sha), against: Some(short_ref(&full).to_string()) })
}

/// What git says of a checkout for Automations' `git` events: where `HEAD` is, the branch it merges into and how far behind it `HEAD` is, and how many tracked files differ from `HEAD`.
/// Read-only plumbing (no index refresh, no fetch): what the last fetch left is what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFacts {
    pub head: Sha,
    /// Empty on a detached head.
    pub branch: String,
    /// The branch the work merges into (`origin/main`) and its commit; none where there is nothing to compare with.
    pub target: Option<String>,
    pub target_sha: Option<Sha>,
    /// The commits of the target that `HEAD` lacks.
    pub behind: Option<u32>,
    /// The tracked files that differ from `HEAD`.
    pub dirty: u32,
}

/// [`TargetFacts`] of the checkout at `root`.
pub fn target_facts(root: &Path) -> Result<TargetFacts, ChangeError> {
    let (head, branch) = head_and_branch(root)?;
    let compared = target_of(root, &branch).unwrap_or(Compared { sha: None, against: None });
    let behind = compared.sha.as_ref().and_then(|sha| git(root, &["rev-list", "--count", &format!("{head}..{sha}")], None).ok()).and_then(|n| n.trim().parse().ok());
    let dirty = git(root, &["diff-index", "--name-only", "HEAD"], None).map(|out| out.lines().filter(|l| !l.is_empty()).count() as u32).unwrap_or(0);
    Ok(TargetFacts { head, branch, target: compared.against, target_sha: compared.sha, behind, dirty })
}

/// The worktree's HEAD commit and its branch name (empty on a detached head).
fn head_and_branch(root: &Path) -> Result<(Sha, String), ChangeError> {
    let no_commits = || ChangeError::new(format!("{} has no commits yet.", root.display()));
    let head = git(root, &["rev-parse", "--verify", "--quiet", "--end-of-options", "HEAD^{commit}"], None).map_err(|_| no_commits())?;
    let head = head.trim().to_string();
    if !is_sha(&head) {
        return Err(no_commits());
    }
    let branch = git(root, &["symbolic-ref", "--short", "--quiet", "HEAD"], None).map(|b| b.trim().to_string()).unwrap_or_default();
    Ok((head, branch))
}

/// The change a space's worktree has made: `merge-base(target, HEAD)..HEAD`, committed work only, where the target is the branch it will
/// merge into (see [`target_of`]); `against` names it (`origin/main`). The label is `<repo name> <branch>`, or `<repo name> <head7>` on a
/// detached head.
pub fn for_space(folder: &Path) -> Result<ResolvedChange, ChangeError> {
    let Repo { root, key, name } = locate_repo(folder)?;
    let (head, branch) = head_and_branch(&root)?;
    let Compared { sha, against } = target_of(&root, &branch)?;
    let base = match sha {
        Some(sha) => merge_base(&root, &sha, &head)?,
        None => head.clone(),
    };
    let label = if branch.is_empty() { format!("{name} {}", short(&head)) } else { format!("{name} {branch}") };
    let named = name_change(&root, &base, &head, &label, None)?;
    Ok(ResolvedChange {
        repo_root: root.to_string_lossy().into_owned(),
        repo_key: key,
        base,
        head,
        title: named.title,
        description: named.description,
        commits: named.commits,
        pr: None,
        forge: None,
        label,
        against,
        branch: Some(branch).filter(|b| !b.is_empty()),
        worktree: false,
    })
}

/// The key of the repository `folder` is in (`<name>-<hash of the common git dir>`, the same for every worktree of it, as [`ResolvedChange::repo_key`]),
/// without resolving a change: what keys the repository's own walkthrough instructions. `None` when `folder` is not inside a git repository.
pub fn repo_key_of(folder: &Path) -> Option<String> {
    locate_repo(folder).ok().map(|repo| repo.key)
}

/// The working tree's top folder and the repository key of the repository `folder` is in, without resolving a change: what the snapshots of a working tree
/// ([`crate::snapshot`]) are filed by. `None` when `folder` is not inside a git repository.
pub fn work_tree_of(folder: &Path) -> Option<(PathBuf, String)> {
    locate_repo(folder).ok().map(|repo| (repo.root, repo.key))
}

/// How many commits the worktree has that its target lacks (`git rev-list --count <target>..HEAD`), without reading them: what the
/// sidebar asks to decide whether a worktree has work to review. `None` when git cannot say or there is nothing to compare against.
pub fn commits_ahead(folder: &Path) -> Option<u32> {
    let Repo { root, .. } = locate_repo(folder).ok()?;
    let (head, branch) = head_and_branch(&root).ok()?;
    let Some(target) = target_of(&root, &branch).ok()?.sha else { return Some(0) };
    let count = git(&root, &["rev-list", "--count", &format!("{target}..{head}")], None).ok()?;
    count.trim().parse().ok()
}
