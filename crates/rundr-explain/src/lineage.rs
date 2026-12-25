//! A walkthrough that outlives its range. A session belongs to one range (`<base12>..<head12>`), so after a push or a new commit the new
//! range has no walkthrough and the reader would start from nothing. [`carry`] finds the most recent walkthrough of the same branch lineage and
//! writes a re-fitted copy of it into the new session; [`refit`] is that copy, pure.
//!
//! - **Lineage** ([`find_source`]): a session of the same repository (`repoKey`) whose walkthrough is of kind `walkthrough` and whose head is an
//!   ancestor of the new head, or, after a rebase (the old head is no longer an ancestor), whose `session.json` records the same branch name as the
//!   new change. Never another repository's, never a `summary`, never the session itself. Of several, the one written most recently.
//! - **Re-fitting** ([`refit`]): every excerpt is looked for in the NEW diff, in the hunks of its own file (the file's new name where the diff reports a
//!   rename), as a contiguous run with the same markers and text. Found, it takes the hunk and the line numbers it has there; not found it is marked
//!   `stale` and keeps its old text for reference. Notes stay with their excerpt, `also` and `rest` entries whose file is gone are dropped, and the files
//!   the diff has that the walkthrough never placed go to a group "New since the walkthrough". `meta.staleFrom` says where it came from.
//! - **Publishing**: the copy is written with [`store::write_json_new`], which never replaces a file, so a walkthrough that is there (the person's, or one
//!   another window just carried) is never touched, and the original stays in its own session.

use std::collections::HashSet;
use std::{fs, io};
use std::path::{Path, PathBuf};

use rundr_git::change::is_sha;
use rundr_git::git::{RunOptions, run_git};
use rundr_git::model::{DiffFile, DiffIndex, Hunk, ResolvedChange};
use crate::model::{Excerpt, ExcerptRef, RestGroup, StaleFrom, Step, Walkthrough, WalkthroughKind};
use crate::paths;
use rundr_git::paths::is_repo_key;
use crate::store::{self, SESSION_FILE, StoreError, WALKTHROUGH_FILE};

/// The title of the rest group that holds the files the diff has and the walkthrough, written before them, does not mention.
pub const NEW_SINCE_TITLE: &str = "New since the walkthrough";
/// Its note.
pub const NEW_SINCE_NOTE: &str = "These files changed after the walkthrough was written, so it does not cover them.";

// ---- re-fitting --------------------------------------------------------------------------------------------------------------

/// The file of `diff` that `path` is now: the file of that name, else the one the diff says was renamed from it.
fn current<'a>(diff: &'a DiffIndex, path: &str) -> Option<&'a DiffFile> {
    diff.files.iter().find(|f| f.path == path).or_else(|| diff.files.iter().find(|f| f.old_path.as_deref() == Some(path)))
}

fn without_cr(text: &str) -> &str {
    text.strip_suffix('\r').unwrap_or(text)
}

/// Where the lines of `excerpt` are in `diff`: the file, the hunk and the index of its first line there.
///
/// A hunk with the excerpt's own id is the excerpt's hunk to the line (the id is a hash of the hunk's path, header and body), whatever else changed.
/// Otherwise the hunks of the file are searched in order for a contiguous run whose every line has the excerpt's marker and text (a trailing carriage
/// return aside); in a hunk that has it more than once the run nearest the old position wins, and of several hunks the first.
fn anchor<'a>(excerpt: &ExcerptRef, diff: &'a DiffIndex) -> Option<(&'a DiffFile, &'a Hunk, usize)> {
    let file = current(diff, excerpt.path)?;
    let (from, to) = (excerpt.line_start as usize, excerpt.line_end as usize);
    if let Some(hunk) = file.hunks.iter().find(|h| h.id == excerpt.hunk_id).filter(|h| from <= to && to < h.lines.len()) {
        return Some((file, hunk, from));
    }
    let wanted: Vec<(char, &str)> = excerpt
        .excerpt
        .split('\n')
        .map(|line| {
            let mut chars = line.chars();
            let marker = chars.next();
            (marker, without_cr(chars.as_str()))
        })
        .map(|(marker, text)| marker.map(|m| (m, text)))
        .collect::<Option<_>>()?;
    for hunk in &file.hunks {
        if wanted.len() > hunk.lines.len() {
            continue;
        }
        let found = (0..=hunk.lines.len() - wanted.len())
            .filter(|&start| wanted.iter().enumerate().all(|(i, (marker, text))| hunk.lines[start + i].marker.as_char() == *marker && without_cr(&hunk.lines[start + i].text) == *text))
            .min_by_key(|&start| start.abs_diff(from));
        if let Some(start) = found {
            return Some((file, hunk, start));
        }
    }
    None
}

/// The excerpt as it stands in `diff`: moved to where its lines are now, or marked stale (and otherwise as it was) when they are not there.
fn refit_excerpt(excerpt: &ExcerptRef, diff: &DiffIndex) -> Excerpt {
    let mut out = excerpt.to_excerpt();
    match anchor(excerpt, diff) {
        Some((file, hunk, start)) => {
            let end = start + excerpt.line_count() - 1;
            out.path.clone_from(&file.path);
            out.hunk_id.clone_from(&hunk.id);
            out.hunk_ref.clone_from(&hunk.ref_);
            out.line_start = u32::try_from(start).unwrap_or(u32::MAX);
            out.line_end = u32::try_from(end).unwrap_or(u32::MAX);
            out.excerpt = hunk.lines[start..=end].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n");
            out.stale = false;
        }
        None => out.stale = true,
    }
    out
}

/// `old` re-fitted to `diff`, the diff of the range it is carried into, at `now` (the time the copy is made). Deterministic: the same walkthrough and
/// diff always give the same copy. See the module for what it does with excerpts, notes, `also`, `rest` and `meta`.
pub fn refit(old: &Walkthrough, diff: &DiffIndex, now: &str) -> Walkthrough {
    let mut w = old.clone();
    for step in &mut w.steps {
        let list: Vec<Excerpt> = step.excerpts().map(|e| refit_excerpt(&e, diff)).collect();
        step.set_excerpts(list);
        step.also.retain_mut(|a| match current(diff, &a.path) {
            Some(file) => {
                a.path.clone_from(&file.path);
                true
            }
            None => false,
        });
    }
    let mut seen: HashSet<String> = HashSet::new();
    for group in &mut w.rest {
        let files = std::mem::take(&mut group.files);
        group.files = files.iter().filter_map(|p| current(diff, p)).map(|f| f.path.clone()).filter(|p| seen.insert(p.clone())).collect();
    }
    w.rest.retain(|g| !g.files.is_empty());

    let placed: HashSet<&str> = w.steps.iter().flat_map(Step::paths).chain(w.rest.iter().flat_map(|g| g.files.iter().map(String::as_str))).collect();
    let new: Vec<String> = diff.files.iter().filter(|f| !placed.contains(f.path.as_str())).map(|f| f.path.clone()).collect();
    if !new.is_empty() {
        match w.rest.iter_mut().find(|g| g.title == NEW_SINCE_TITLE) {
            Some(group) => group.files.extend(new),
            None => w.rest.push(RestGroup { title: NEW_SINCE_TITLE.to_owned(), note: NEW_SINCE_NOTE.to_owned(), files: new }),
        }
    }

    // Where it was written for: the first writing, however many times it has been carried since.
    let from = old.meta.stale_from.clone().unwrap_or_else(|| StaleFrom { base: old.meta.base.clone(), head: old.meta.head.clone(), generated_at: old.meta.generated_at.clone() });
    w.meta.stale_from = Some(from);
    w.meta.generated_at = now.to_owned();
    w.meta.base.clone_from(&diff.base);
    w.meta.head.clone_from(&diff.head);
    // These named hunks of the range it was written for.
    w.meta.fallback_reasons = None;
    w.meta.omitted_hunks = None;
    w.meta.cut_hunks = None;
    w.meta.appended_files = None;
    w
}

/// What the closing summary says of a walkthrough that is stale: `Walkthrough written for abc1234; 3 excerpts outdated`, the head it was
/// written for (its first seven characters) and how many excerpts no longer match. `None` for one that is not stale, or that is no walkthrough.
pub fn stale_note(w: &Walkthrough) -> Option<String> {
    if w.kind != WalkthroughKind::Walkthrough || !w.is_stale() {
        return None;
    }
    let head = w.meta.stale_from.as_ref().map_or(w.meta.head.as_str(), |s| s.head.as_str());
    let n = w.stale_excerpts();
    Some(format!("Walkthrough written for {}; {n} {} outdated", head.chars().take(7).collect::<String>(), if n == 1 { "excerpt" } else { "excerpts" }))
}

// ---- lineage -----------------------------------------------------------------------------------------------------------------

/// A walkthrough of another session that may be carried, and where it is.
#[derive(Clone, Debug)]
pub struct Source {
    /// `<repoKey>/<base12>..<head12>`.
    pub session: String,
    pub change: ResolvedChange,
    pub walkthrough: Walkthrough,
}

/// What a walkthrough is ordered by: when its first writing was made (a carried copy keeps that), then when the file itself was.
fn recency(w: &Walkthrough) -> (&str, &str) {
    (w.meta.stale_from.as_ref().map_or(w.meta.generated_at.as_str(), |s| s.generated_at.as_str()), w.meta.generated_at.as_str())
}

/// Whether `old` is an ancestor of `new` in the repository at `repo` (`git merge-base --is-ancestor`); a commit the repository does not have is not.
fn is_ancestor(repo: &Path, old: &str, new: &str) -> bool {
    is_sha(old) && is_sha(new) && run_git(&["merge-base", "--is-ancestor", old, new], RunOptions::new(repo)).is_ok()
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The walkthrough `change` should be carried from: the most recent one of a session of the same repository in the same lineage (see the module),
/// or `None`. Nothing is written, and nothing in the other sessions is touched (a file that does not parse is skipped, not set aside).
pub fn find_source(root: &Path, change: &ResolvedChange) -> Option<Source> {
    if !is_repo_key(&change.repo_key) || !is_sha(&change.base) || !is_sha(&change.head) {
        return None;
    }
    let own = format!("{}..{}", &change.base[..12], &change.head[..12]);
    let sessions = root.join("sessions").join(&change.repo_key);
    let mut found: Vec<Source> = Vec::new();
    for entry in fs::read_dir(&sessions).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == own || !entry.path().is_dir() {
            continue;
        }
        let dir = entry.path();
        let Some(walkthrough) = read::<Walkthrough>(&dir.join(WALKTHROUGH_FILE)).filter(|w| w.kind == WalkthroughKind::Walkthrough && !w.steps.is_empty()) else { continue };
        let Some(old) = read::<ResolvedChange>(&dir.join(SESSION_FILE)).filter(|c| c.repo_key == change.repo_key && is_sha(&c.head) && !c.worktree) else { continue };
        found.push(Source { session: format!("{}/{name}", change.repo_key), change: old, walkthrough });
    }
    found.sort_by(|a, b| recency(&b.walkthrough).cmp(&recency(&a.walkthrough)).then_with(|| b.session.cmp(&a.session)));
    let repo = Path::new(&change.repo_root);
    found.into_iter().find(|s| {
        let same_branch = change.branch.is_some() && s.change.branch == change.branch;
        same_branch || is_ancestor(repo, &s.change.head, &change.head)
    })
}

/// What [`carry`] wrote.
#[derive(Clone, Debug)]
pub struct Carried {
    /// The session the walkthrough came from.
    pub from: String,
    pub path: PathBuf,
    pub walkthrough: Walkthrough,
}

/// Puts a re-fitted copy of the lineage's latest walkthrough in the session of `change` (whose diff is `diff`) when that session has none: nothing at
/// `walkthrough.json`, a dangling link or an unreadable entry included, so a file that is there is never replaced and never read. `Ok(None)` when there
/// is nothing to carry, the session already has a file, or one appeared while this ran.
pub fn carry(root: &Path, change: &ResolvedChange, diff: &DiffIndex) -> Result<Option<Carried>, StoreError> {
    let dir = paths::session_dir_in(root, change)?;
    let path = dir.join(WALKTHROUGH_FILE);
    if diff.files.is_empty() || store::present(&path) {
        return Ok(None);
    }
    let Some(source) = find_source(root, change) else { return Ok(None) };
    let walkthrough = refit(&source.walkthrough, diff, &store::now_iso());
    match store::write_json_new(&path, &walkthrough) {
        Ok(()) => Ok(Some(Carried { from: source.session, path, walkthrough })),
        Err(StoreError::Io(err)) if err.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(err) => Err(err),
    }
}
