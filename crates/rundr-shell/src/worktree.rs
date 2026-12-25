//! New worktrees: what git says about the repository a space is in, what a form asks for, whether that can be done and what exactly would be run, and the
//! run itself. No window types: the New worktree dialog (`crates/features/worktree`) draws what is decided here, and the Repositories page (`crates/features/repositories`) makes a request's checkout with it.
//!
//! **Where a worktree goes** is herdr-app's convention (its `worktree` mod, `defaults/mods/worktree/main.js`): `~/.herdr/worktrees/<repository>/<branch>`, the
//! branch's slashes and other odd characters made `-`. `<repository>` is the repository's name as the sidebar knows it (`git::facts`: the folder that holds
//! `.git`, or a bare directory's name without `.git`). So the spaces the sidebar nests under a main checkout land where herdr-app would have put them.
//!
//! **What is run** is one `git worktree add`, by argv (never a shell), from the space's checkout, off the UI thread, with the settings every git run of the app
//! carries (`git::BASE`):
//!
//! - a new branch: `worktree add -b <branch> -- <folder> <base>`. The base is `HEAD` (the checkout's current commit) or a branch; a remote-tracking base is
//!   not given `--track` here, so git's own `branch.autoSetupMerge` decides, which by default makes the new branch track it (what `git checkout -b` does);
//! - an existing local branch: `worktree add -- <folder> <branch>`;
//! - a branch that exists only on a remote (`origin/x`): `worktree add --track -b x -- <folder> origin/x`, the local branch that tracks it.
//!
//! **It never deletes, resets or forces anything**: no `-f`, no `worktree remove`, no `branch -d`, no checkout, reset or clean in the person's checkout, and a
//! folder git leaves behind after a failure is reported, not removed. Everything it reads goes through `git::run`, which takes no optional locks.

pub mod fixture;

use rundr_core::git;
use rundr_core::model::FolderInfo;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

/// How long `git worktree add` may take (a big checkout): the limit herdr-app's mod gives it.
pub const ADD_TIMEOUT: Duration = Duration::from_secs(600);

// ---- the name of a branch -----------------------------------------------------------------------------------------------------------

/// Why a name is not one git takes for a branch (`git check-ref-format`'s rules, and `--branch`'s: no leading `-`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    Space,
    Control,
    Char(char),
    DoubleDot,
    AtBrace,
    LeadingDash,
    SlashEdge,
    DoubleSlash,
    TrailingDot,
    Lock,
    ComponentDot,
    Head,
}

impl NameProblem {
    /// The rule that was broken, in words for the line under the field.
    pub fn words(&self) -> String {
        match self {
            NameProblem::Empty => "Enter a branch name".into(),
            NameProblem::Space => "A branch name can\u{2019}t contain spaces".into(),
            NameProblem::Control => "A branch name can\u{2019}t contain control characters".into(),
            NameProblem::Char(c) => format!("A branch name can\u{2019}t contain \u{201c}{c}\u{201d}"),
            NameProblem::DoubleDot => "A branch name can\u{2019}t contain \u{201c}..\u{201d}".into(),
            NameProblem::AtBrace => "A branch name can\u{2019}t contain \u{201c}@{\u{201d}".into(),
            NameProblem::LeadingDash => "A branch name can\u{2019}t start with \u{201c}-\u{201d}".into(),
            NameProblem::SlashEdge => "A branch name can\u{2019}t start or end with \u{201c}/\u{201d}".into(),
            NameProblem::DoubleSlash => "A branch name can\u{2019}t contain \u{201c}//\u{201d}".into(),
            NameProblem::TrailingDot => "A branch name can\u{2019}t end with \u{201c}.\u{201d}".into(),
            NameProblem::Lock => "A part of a branch name can\u{2019}t end with \u{201c}.lock\u{201d}".into(),
            NameProblem::ComponentDot => "A part of a branch name can\u{2019}t start with \u{201c}.\u{201d}".into(),
            NameProblem::Head => "A branch can\u{2019}t be called \u{201c}HEAD\u{201d}".into(),
        }
    }
}

/// Whether `name` is a branch name git accepts: `git check-ref-format refs/heads/<name>` and that it does not start with `-` (a pure port, so a keystroke
/// starts no process; `tests::the_rules_agree_with_git` holds it to git's own answers). The first rule broken.
pub fn check_name(name: &str) -> Result<(), NameProblem> {
    if name.is_empty() {
        return Err(NameProblem::Empty);
    }
    if name.starts_with('-') {
        return Err(NameProblem::LeadingDash);
    }
    if name.contains(' ') {
        return Err(NameProblem::Space);
    }
    if name.chars().any(|c| c.is_ascii_control()) {
        return Err(NameProblem::Control);
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')) {
        return Err(NameProblem::Char(c));
    }
    if name.contains("..") {
        return Err(NameProblem::DoubleDot);
    }
    if name.contains("@{") {
        return Err(NameProblem::AtBrace);
    }
    if name.starts_with('/') || name.ends_with('/') {
        return Err(NameProblem::SlashEdge);
    }
    if name.contains("//") {
        return Err(NameProblem::DoubleSlash);
    }
    if name.ends_with('.') {
        return Err(NameProblem::TrailingDot);
    }
    for part in name.split('/') {
        if part.starts_with('.') {
            return Err(NameProblem::ComponentDot);
        }
        if part.ends_with(".lock") {
            return Err(NameProblem::Lock);
        }
    }
    if name == "HEAD" {
        return Err(NameProblem::Head);
    }
    Ok(())
}

/// The name git takes that `name` comes to when it is put right, for a one-press fix next to the line that says what is wrong: spaces, control characters and the characters git refuses become `-`,
/// `..` becomes `-`, and the shapes git refuses (a part starting with `.` or `-`, ending with `.` or `.lock`, an empty part) lose what is wrong. None where the name is fine as it is, or nothing is left.
pub fn fixed_name(name: &str) -> Option<String> {
    let marked: String = name.trim().chars().map(|c| if c.is_whitespace() || c.is_ascii_control() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\') { '-' } else { c }).collect();
    let marked = marked.replace("@{", "@-").replace("..", "-");
    let parts: Vec<String> = marked
        .split('/')
        .filter_map(|part| {
            let mut part = part.to_owned();
            while part.contains("--") {
                part = part.replace("--", "-");
            }
            let mut part = part.trim_matches(|c| c == '.' || c == '-').to_owned();
            while let Some(rest) = part.strip_suffix(".lock") {
                part = rest.trim_matches(|c| c == '.' || c == '-').to_owned();
            }
            (!part.is_empty()).then_some(part)
        })
        .collect();
    let fixed = parts.join("/");
    (fixed != name.trim() && check_name(&fixed).is_ok()).then_some(fixed)
}

/// A branch as the name of its folder: herdr-app's `slug`, every run of characters other than letters, digits, `.`, `_` and `-` made one `-`, none at the ends.
pub fn slug(branch: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in branch.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out.trim_matches('-').to_owned()
}

/// Where new worktrees go unless told otherwise: `~/.herdr/worktrees` (herdr-app's).
pub fn default_root() -> String {
    rundr_core::core_bin::home().join(".herdr").join("worktrees").to_string_lossy().into_owned()
}

/// `path` with the home folder as `~`.
pub fn tilde(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// The last part of a path.
pub fn leaf(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// Whether `path` is `dir` or in it.
pub fn inside(path: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    !dir.is_empty() && (path == dir || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/')))
}

// ---- what git says about the repository ---------------------------------------------------------------------------------------------

/// A branch, local or on a remote (`origin/main`), with the commit it is at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub short: String,
}

/// A checkout of the repository (`git worktree list`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub path: String,
    pub branch: Option<String>,
    pub bare: bool,
    /// Its folder is not there any more (git says `prunable`): the branch is still held by it.
    pub gone: bool,
}

/// What the dialog needs to know about a repository before the person has typed anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The folder the space is in.
    pub folder: String,
    /// The checkout's top folder: where `git worktree add` runs.
    pub top: String,
    /// The repository's common git directory and its name (the folder of its worktrees).
    pub repo: String,
    pub name: String,
    /// The branch the checkout is on (none: a detached head), and the commit.
    pub branch: Option<String>,
    pub head: String,
    /// The checkout has changes that are not committed (tracked or not).
    pub dirty: bool,
    /// Local branches, the most recently committed first, and the branches of remotes (`origin/main`).
    pub locals: Vec<Branch>,
    pub remotes: Vec<Branch>,
    pub checkouts: Vec<Checkout>,
    /// The repository's default branch (`origin/HEAD`'s, as a local branch where there is one), when it has one.
    pub default_branch: Option<String>,
    /// Where new worktrees go, the person's home (for `~`), and the folders of the repository's own that exist there and are not empty.
    pub root: String,
    pub home: String,
    pub taken: BTreeSet<String>,
}

/// Why a folder gives no form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotARepository,
    Bare,
    NoCommits,
    /// Git said something else (its own words).
    Git(String),
}

impl Refusal {
    /// What is said in the dialog, with the folder named.
    pub fn words(&self, folder: &str, home: &str) -> String {
        let at = tilde(folder, home);
        match self {
            Refusal::NotARepository => format!("{at} is not in a git repository, so there is nothing to make a worktree of."),
            Refusal::Bare => format!("{at} is a bare repository: it has no checkout to start a worktree from. Open one of its worktrees, or a clone, instead."),
            Refusal::NoCommits => "This repository has no commits yet. A worktree starts from a commit: commit something first.".to_owned(),
            Refusal::Git(why) => why.clone(),
        }
    }
}

/// The first lines of what git printed, for a sentence.
pub fn first_lines(text: &str, n: usize) -> String {
    text.lines().map(str::trim_end).filter(|l| !l.is_empty()).take(n).collect::<Vec<_>>().join("\n")
}

fn trimmed(r: &git::Ran) -> String {
    let t = r.stderr.trim();
    if t.is_empty() { r.stdout.trim().to_owned() } else { t.to_owned() }
}

/// The checkouts from `git worktree list --porcelain`.
pub fn parse_checkouts(out: &str) -> Vec<Checkout> {
    out.split("\n\n")
        .filter_map(|block| {
            let mut path = None;
            let (mut branch, mut bare, mut gone) = (None, false, false);
            for line in block.lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    path = Some(p.to_owned());
                } else if let Some(b) = line.strip_prefix("branch ") {
                    branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_owned());
                } else if line == "bare" {
                    bare = true;
                } else if line == "prunable" || line.starts_with("prunable ") {
                    gone = true;
                }
            }
            path.map(|path| Checkout { path, branch, bare, gone })
        })
        .collect()
}

/// The local and the remote branches from `git for-each-ref --format=%(refname)%09%(objectname:short)`; a remote's `HEAD` is not a branch.
pub fn parse_refs(out: &str) -> (Vec<Branch>, Vec<Branch>) {
    let (mut locals, mut remotes) = (Vec::new(), Vec::new());
    for line in out.lines() {
        let Some((name, short)) = line.split_once('\t') else { continue };
        if let Some(local) = name.strip_prefix("refs/heads/") {
            locals.push(Branch { name: local.to_owned(), short: short.to_owned() });
        } else if let Some(remote) = name.strip_prefix("refs/remotes/").filter(|r| !r.ends_with("/HEAD")) {
            remotes.push(Branch { name: remote.to_owned(), short: short.to_owned() });
        }
    }
    (locals, remotes)
}

/// The repository's default branch: `origin/HEAD` as a local branch where there is one, else the remote's; with no `origin/HEAD`, `main` or `master`.
fn default_branch(head: Option<&str>, locals: &[Branch], remotes: &[Branch]) -> Option<String> {
    let has = |n: &str| locals.iter().any(|b| b.name == n);
    let remote_has = |n: &str| remotes.iter().any(|b| b.name == n);
    if let Some(remote) = head.filter(|h| remote_has(h)) {
        let local = remote.split_once('/').map_or(remote, |(_, b)| b);
        return Some(if has(local) { local.to_owned() } else { remote.to_owned() });
    }
    ["main", "master"].into_iter().find(|n| has(n)).map(str::to_owned)
}

/// The folders under `<root>/<repository>/` that exist and are not empty (an empty one is a folder git takes), found off the UI thread.
fn taken(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return BTreeSet::new() };
    entries
        .filter_map(Result::ok)
        .filter(|e| match e.file_type() {
            Ok(t) if t.is_dir() => std::fs::read_dir(e.path()).is_ok_and(|mut d| d.next().is_some()),
            _ => true,
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

/// Asks git about `folder`: whether it is a repository to make a worktree of, and everything the form lists. Runs git (several times, off the UI thread).
pub fn inspect(folder: &str, root: &str, home: &str) -> Result<Facts, Refusal> {
    if !Path::new(folder).is_dir() {
        return Err(Refusal::Git(format!("The folder {} is not there any more", tilde(folder, home))));
    }
    let ask = |args: &[&str]| git::run(folder, args).ok_or_else(|| Refusal::Git("Git did not answer".into()));
    let not_a_repo = |r: &git::Ran| r.stderr.to_lowercase().contains("not a git repository");
    let bare = ask(&["rev-parse", "--is-bare-repository"])?;
    if !bare.ok {
        return Err(if not_a_repo(&bare) { Refusal::NotARepository } else { Refusal::Git(first_lines(&trimmed(&bare), 3)) });
    }
    if bare.stdout.trim() == "true" {
        return Err(Refusal::Bare);
    }
    let (status, place) = (ask(&git::STATUS)?, ask(&git::PLACE)?);
    let (info, _) = git::facts(folder, Some(&status), Some(&place), true);
    if info.repo.is_empty() {
        let why = [&status, &place].into_iter().find(|r| !r.ok).map(|r| first_lines(&trimmed(r), 3)).filter(|w| !w.is_empty());
        return Err(why.map_or(Refusal::NotARepository, Refusal::Git));
    }
    let FolderInfo { top, branch, head, repo, name, .. } = info;
    if head.is_empty() {
        return Err(Refusal::NoCommits);
    }
    let refs = ask(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)%09%(objectname:short)", "refs/heads", "refs/remotes"])?;
    let (locals, remotes) = if refs.ok { parse_refs(&refs.stdout) } else { return Err(Refusal::Git(first_lines(&trimmed(&refs), 3))) };
    let checkouts = ask(&["worktree", "list", "--porcelain"]).ok().filter(|r| r.ok).map(|r| parse_checkouts(&r.stdout)).unwrap_or_default();
    let origin_head = ask(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).ok().filter(|r| r.ok).map(|r| r.stdout.trim().to_owned());
    let dirty = ask(&["status", "--porcelain"]).is_ok_and(|r| r.ok && !r.stdout.trim().is_empty());
    let default_branch = default_branch(origin_head.as_deref(), &locals, &remotes);
    let taken = taken(&Path::new(root).join(&name));
    Ok(Facts { folder: folder.to_owned(), top, repo, name, branch, head: head.chars().take(7).collect(), dirty, locals, remotes, checkouts, default_branch, root: root.to_owned(), home: home.to_owned(), taken })
}

// ---- the form ------------------------------------------------------------------------------------------------------------------------

/// A row of a branch list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What the form keeps: `HEAD`, a local branch, or a remote's (`origin/x`).
    pub id: String,
    pub label: String,
    /// What follows the label: the commit, or what the row is (the default branch).
    pub detail: String,
    /// Why it cannot be chosen.
    pub disabled: Option<String>,
}

/// The id of the checkout's own commit as a base.
pub const HEAD: &str = "HEAD";

impl Facts {
    /// Where the checkout of `branch` is, when one is (this checkout's too).
    fn checked_out(&self, branch: &str) -> Option<&Checkout> {
        self.checkouts.iter().find(|c| c.branch.as_deref() == Some(branch))
    }

    /// What the base `HEAD` is called.
    pub fn current_label(&self) -> String {
        match &self.branch {
            Some(b) => format!("Current branch ({b})"),
            None => format!("Current commit ({})", self.head),
        }
    }

    /// The branches a new branch can start from: the checkout's own commit first, the default branch, the other local branches and then the remote ones.
    pub fn base_choices(&self) -> Vec<Choice> {
        let mut out = vec![Choice { id: HEAD.into(), label: self.current_label(), detail: self.head.clone(), disabled: None }];
        let default = self.default_branch.as_deref();
        let own = self.branch.as_deref();
        let mut push = |b: &Branch| out.push(Choice { id: b.name.clone(), label: b.name.clone(), detail: if default == Some(b.name.as_str()) { "Default branch".into() } else { b.short.clone() }, disabled: None });
        if let Some(d) = default.filter(|d| Some(*d) != own) {
            self.locals.iter().chain(&self.remotes).filter(|b| b.name == d).for_each(&mut push);
        }
        self.locals.iter().filter(|b| Some(b.name.as_str()) != own && Some(b.name.as_str()) != default).for_each(&mut push);
        self.remotes.iter().filter(|b| Some(b.name.as_str()) != default).for_each(&mut push);
        out
    }

    /// The branches an existing branch can be taken from: local ones (those checked out in a checkout already are listed last, off, and say where), then the ones
    /// that exist only on a remote.
    pub fn existing_choices(&self) -> Vec<Choice> {
        let (mut free, mut busy) = (Vec::new(), Vec::new());
        for b in &self.locals {
            match self.checked_out(&b.name) {
                Some(c) => {
                    let here = c.path == self.top && self.dirty;
                    let why = format!("Checked out in {}{}", leaf(&c.path), if here { ", which has uncommitted changes" } else { "" });
                    busy.push(Choice { id: b.name.clone(), label: b.name.clone(), detail: b.short.clone(), disabled: Some(why) });
                }
                None => free.push(Choice { id: b.name.clone(), label: b.name.clone(), detail: b.short.clone(), disabled: None }),
            }
        }
        for r in &self.remotes {
            let local = remote_local(&r.name);
            if self.locals.iter().all(|b| b.name != local) {
                free.push(Choice { id: r.name.clone(), label: r.name.clone(), detail: "On the remote".into(), disabled: None });
            }
        }
        free.extend(busy);
        free
    }

    /// The branch the new worktree is on: the name of a new branch, an existing one, or the local branch a remote's makes.
    fn folder_of(&self, branch: &str) -> String {
        format!("{}/{}/{}", self.root.trim_end_matches('/'), self.name, slug(branch))
    }
}

/// The local branch a remote's is: `origin/feature/x` is `feature/x`.
pub fn remote_local(remote: &str) -> &str {
    remote.split_once('/').map_or(remote, |(_, b)| b)
}

/// What the person chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    NewBranch,
    Existing,
}

/// What git is asked to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A new branch `branch` from `base`.
    New { branch: String, base: String },
    /// A local branch that exists.
    Existing { branch: String },
    /// The local branch `branch`, made from the remote's `remote` and tracking it.
    Track { branch: String, remote: String },
}

/// One `git worktree add`: from which checkout, to which folder, making what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub top: String,
    pub path: String,
    pub kind: Kind,
}

impl Plan {
    /// The branch the worktree will be on.
    pub fn branch(&self) -> &str {
        match &self.kind {
            Kind::New { branch, .. } | Kind::Existing { branch } | Kind::Track { branch, .. } => branch,
        }
    }

    /// What `git` is run with, one argument each (a folder with spaces in it is one argument): the app's settings for every run, the checkout, and `worktree add`.
    /// The `--` ends the options, so a name that starts with a dash is still a name.
    pub fn argv(&self) -> Vec<String> {
        let mut a: Vec<String> = git::BASE.iter().map(|s| (*s).to_owned()).collect();
        a.extend(["-C".to_owned(), self.top.clone(), "worktree".to_owned(), "add".to_owned()]);
        match &self.kind {
            Kind::New { branch, .. } => a.extend(["-b".to_owned(), branch.clone()]),
            Kind::Track { branch, .. } => a.extend(["--track".to_owned(), "-b".to_owned(), branch.clone()]),
            Kind::Existing { .. } => {}
        }
        a.extend(["--".to_owned(), self.path.clone()]);
        match &self.kind {
            Kind::New { base, .. } => a.push(base.clone()),
            Kind::Track { remote, .. } => a.push(remote.clone()),
            Kind::Existing { branch } => a.push(branch.clone()),
        }
        a
    }
}

/// What the form's values come to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// The folder the worktree would be in, once the form names a branch.
    pub folder: Option<String>,
    /// What is wrong with the branch name (New branch), or with the branch chosen (a base that is gone, a branch checked out elsewhere).
    pub branch: Option<String>,
    /// What is wrong with the folder.
    pub place: Option<String>,
    /// Why the button is off, in one line; none when it is on.
    pub reason: Option<String>,
    pub plan: Option<Plan>,
    /// A quiet note, not a refusal.
    pub note: Option<String>,
}

impl Verdict {
    /// A branch problem: said under the field and as the button's reason.
    fn branch_problem(mut self, why: String) -> Verdict {
        self.reason = Some(why.clone());
        self.branch = Some(why);
        self
    }

    fn place_problem(mut self, why: String) -> Verdict {
        self.reason = Some(why.clone());
        self.place = Some(why);
        self
    }
}

/// The form's values: the mode, the name typed, the base chosen (`HEAD` unless another was) and the existing branch chosen.
pub struct Form<'a> {
    pub mode: Mode,
    pub name: &'a str,
    pub base: &'a str,
    pub existing: Option<&'a str>,
}

/// Whether the form can be done, why not, and what it would run. Pure: everything it needs was read by [`inspect`]. A refusal is in `reason`; where it belongs on
/// the form is `branch` or `place`. Nothing is said about a name that has not been typed (the button's reason is "Enter a branch name").
pub fn evaluate(facts: &Facts, form: &Form) -> Verdict {
    let mut v = Verdict::default();
    if facts.dirty {
        let from = match form.mode {
            Mode::NewBranch if form.base == HEAD => Some(facts.branch.clone().unwrap_or_else(|| facts.head.clone())),
            Mode::NewBranch => Some(form.base.to_owned()),
            Mode::Existing => form.existing.map(str::to_owned),
        };
        v.note = Some(match from {
            Some(from) => format!("Uncommitted changes in this checkout stay here; the new worktree starts from {from}"),
            None => "Uncommitted changes in this checkout stay here".to_owned(),
        });
    }
    let missing = |name: &str| format!("The branch \u{201c}{name}\u{201d} is no longer in this repository");
    // The branch the worktree will be on, and what git is asked to make.
    let (branch, kind): (String, Kind) = match form.mode {
        Mode::NewBranch => {
            let name = form.name.trim();
            if let Err(problem) = check_name(name) {
                v.reason = Some(problem.words());
                v.branch = (problem != NameProblem::Empty).then(|| problem.words());
                return v;
            }
            if facts.locals.iter().any(|b| b.name == name) {
                return v.branch_problem(format!("A branch called \u{201c}{name}\u{201d} already exists: use Existing branch to check it out"));
            }
            if form.base != HEAD && facts.base_choices().iter().all(|c| c.id != form.base) {
                return v.branch_problem(missing(form.base));
            }
            (name.to_owned(), Kind::New { branch: name.to_owned(), base: form.base.to_owned() })
        }
        Mode::Existing => {
            let Some(chosen) = form.existing else {
                v.reason = Some("Choose a branch".into());
                return v;
            };
            let Some(choice) = facts.existing_choices().into_iter().find(|c| c.id == chosen) else {
                return v.branch_problem(missing(chosen));
            };
            if let Some(why) = choice.disabled {
                return v.branch_problem(why);
            }
            if facts.locals.iter().any(|b| b.name == chosen) {
                (chosen.to_owned(), Kind::Existing { branch: chosen.to_owned() })
            } else {
                let local = remote_local(chosen).to_owned();
                if let Err(problem) = check_name(&local) {
                    return v.branch_problem(problem.words());
                }
                (local.clone(), Kind::Track { branch: local, remote: chosen.to_owned() })
            }
        }
    };
    let leaf = slug(&branch);
    if leaf.is_empty() {
        return v.branch_problem("Its folder would have no name: use letters or digits in the branch name".into());
    }
    let path = facts.folder_of(&branch);
    v.folder = Some(path.clone());
    if let Some(c) = facts.checkouts.iter().filter(|c| !c.bare).find(|c| inside(&path, &c.path)) {
        return v.place_problem(if c.path == path {
            "A worktree is already in this folder".to_owned()
        } else {
            format!("This folder is inside the checkout at {}: its files would show up in that checkout\u{2019}s status", tilde(&c.path, &facts.home))
        });
    }
    if facts.taken.contains(&leaf) {
        return v.place_problem("This folder already exists and is not empty".to_owned());
    }
    v.plan = Some(Plan { top: facts.top.clone(), path, kind });
    v
}

// ---- running it ---------------------------------------------------------------------------------------------------------------------

/// A `git worktree add` that did not make the worktree. Nothing it left is removed: it is said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failed {
    /// What git printed (or why it could not be run).
    pub message: String,
    /// The folder exists now: git left it, or something was in it before.
    pub left: bool,
    /// The new branch git made before it stopped, which stays.
    pub branch: Option<String>,
}

impl Failed {
    fn said(message: &str) -> Failed {
        Failed { message: message.to_owned(), ..Default::default() }
    }
}

/// What does the git work. The real one runs git; a scene and a test hold others that touch nothing.
#[derive(Clone, Copy)]
pub struct Git {
    /// Looks at a folder: (folder, where worktrees go, the home folder).
    pub inspect: fn(&str, &str, &str) -> Result<Facts, Refusal>,
    pub add: fn(&Plan) -> Result<(), Failed>,
}

/// The real thing.
pub const REAL: Git = Git { inspect, add };

/// Never runs git: a test that has not said what git does must not reach it.
pub const REFUSES: Git = Git { inspect: |_, _, _| Err(Refusal::Git("no git is run from a test".into())), add: |_| Err(Failed::said("no git is run from a test")) };

/// Runs the plan: one `git worktree add`. Nothing is deleted whatever happens. A folder that is taken is refused before git is run (git makes the new branch
/// first and only then finds the folder in the way, which would leave a branch behind); a failure says which of the folder and the new branch git left.
pub fn add(plan: &Plan) -> Result<(), Failed> {
    let path = Path::new(&plan.path);
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let occupied = !meta.is_dir() || std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some());
        if occupied {
            return Err(Failed { message: format!("fatal: '{}' already exists and is not empty", plan.path), left: true, branch: None });
        }
    }
    let mut cmd = rundr_core::spawn::command("git");
    cmd.args(plan.argv());
    cmd.env("GIT_TERMINAL_PROMPT", "0").env("GIT_PAGER", "cat");
    // A new branch is in the way only if git made it: it was not there before.
    let made = match &plan.kind {
        Kind::New { branch, .. } | Kind::Track { branch, .. } => Some(branch.as_str()),
        Kind::Existing { .. } => None,
    };
    let exists = |branch: &str| git::run(&plan.top, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_some_and(|r| r.ok);
    let existed = made.is_some_and(exists);
    let failed = |message: String| Failed { message, left: path.exists(), branch: made.filter(|b| !existed && exists(b)).map(str::to_owned) };
    match git::capture(cmd, ADD_TIMEOUT) {
        Ok((Some(0), ..)) => Ok(()),
        Ok((_, out, err)) => Err(failed(if err.trim().is_empty() { out } else { err }.trim().to_owned())),
        Err(git::Stopped::NotRun) => Err(Failed::said("Git could not be run")),
        Err(git::Stopped::TimedOut) => Err(failed("Git did not finish in ten minutes and was stopped".into())),
    }
}

/// The facts of a worktree made, for the sidebar to nest its space before git has been asked: its checkout, the repository's folders and its branch.
pub fn folder_info(facts: &Facts, plan: &Plan) -> FolderInfo {
    let git_dir = format!("{}/worktrees/{}", facts.repo.trim_end_matches('/'), leaf(&plan.path));
    FolderInfo { top: plan.path.clone(), branch: Some(plan.branch().to_owned()), repo: facts.repo.clone(), git_dir, name: facts.name.clone(), linked: true, ..Default::default() }
}

#[cfg(test)]
#[path = "worktree_tests.rs"]
mod tests;
