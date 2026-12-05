//! What each claimed task has changed, and where two of them changed the same file: read from git, never written to it, and no file of a worktree read (`read.rs` says what is compared). Pure over a
//! [`Probe`] (git), so a test needs no repository.
//!
//! One refresh has one deadline. A folder it does not get to, or whose git did not answer, or that is under a wait because it did not answer lately, keeps its last good place (with the time that read
//! was made); a folder that is gone or has no base has none. Two tasks overlap in the files both changed when their checkouts are different folders of one repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use rundr_board::{Id, Ms, Overlap, Place};
use rundr_core::git::RanBytes;

use super::read::{self, Git, Look, Name, Stop};

/// How many paths one overlap names; the rest are counted.
pub(crate) const NAMED: usize = 10;

/// Where one claimed task works. (Only tasks whose folder is on this machine are given to this module: the caller writes the label `rundr.folder` for those and no others.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub task: Id,
    pub folder: String,
    pub branch: Option<String>,
}

/// What compute asks of the world: a read-only `git`. (Not `pub`: a trait is a host's seam, and this one is the module's own, for its tests.)
pub(crate) trait Probe: Send + Sync {
    /// Runs `git args…` in `cwd`, stopped after `within`; `None` when it gave no answer.
    fn git(&self, cwd: &Path, args: &[&str], within: Duration) -> Option<RanBytes>;
}

/// git through the engine's own runner (`rundr_core::git::run_bytes`: no prompt, no optional locks, no `GIT_DIR`).
pub(crate) struct Real;

impl Probe for Real {
    fn git(&self, cwd: &Path, args: &[&str], within: Duration) -> Option<RanBytes> {
        rundr_core::git::run_bytes(cwd, args, within)
    }
}

/// What one refresh is given.
pub(crate) struct Ask<'a> {
    pub probe: &'a dyn Probe,
    /// The time the refresh began: the `at` of every place it reads.
    pub now: Ms,
    pub deadline: Instant,
    /// The places of the last good refresh.
    pub last: &'a [Place],
    /// Folders that are under a wait: not read now.
    pub held: &'a BTreeSet<String>,
}

/// Why a folder has no fresh place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// Git said no: the folder is gone, is no repository, has no base.
    Said,
    /// Git did not answer in time.
    Silent,
    /// The refresh's time was used up.
    Late,
    /// Under a wait after an answer that did not come.
    Held,
}

/// A folder that gets no fresh place, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Skipped {
    pub folder: String,
    pub why: Why,
    pub says: String,
}

/// What a refresh found.
pub(crate) struct Read {
    pub places: Vec<Place>,
    pub skipped: Vec<Skipped>,
    /// Folders whose git did not answer: the next read of each waits longer.
    pub silent: BTreeSet<String>,
    /// Folders read well.
    pub read: BTreeSet<String>,
}

/// The places of `wants`, in their order, and the folders that have no fresh one. A checkout two tasks share is read once.
pub(crate) fn compute(ask: &Ask, wants: &[Want]) -> Read {
    let git = Git { probe: ask.probe, deadline: ask.deadline };
    let mut looks: Vec<Look> = Vec::new();
    let mut by_top: BTreeMap<Name, usize> = BTreeMap::new();
    let mut found: Vec<Option<usize>> = Vec::new();
    let mut read = Read { places: Vec::new(), skipped: Vec::new(), silent: BTreeSet::new(), read: BTreeSet::new() };
    let mut failed: BTreeMap<&str, Why> = BTreeMap::new();
    for want in wants {
        if failed.contains_key(want.folder.as_str()) {
            found.push(None);
            continue;
        }
        let looked = if ask.held.contains(&want.folder) { Err((Why::Held, "waiting after no answer".to_owned())) } else { look(&git, &want.folder, &mut looks, &mut by_top) };
        match looked {
            Ok(ix) => {
                read.read.insert(want.folder.clone());
                found.push(Some(ix));
            }
            Err((why, says)) => {
                failed.insert(&want.folder, why);
                if why == Why::Silent {
                    read.silent.insert(want.folder.clone());
                }
                read.skipped.push(Skipped { folder: want.folder.clone(), why, says });
                found.push(None);
            }
        }
    }
    let fresh: Vec<(&Want, usize)> = wants.iter().zip(&found).filter_map(|(w, i)| Some((w, (*i)?))).collect();
    for (want, ix) in wants.iter().zip(&found) {
        match ix {
            Some(ix) => read.places.push(place(want, &looks, *ix, &fresh, ask.now)),
            None => {
                // A folder that did not answer keeps what it last said.
                if failed.get(want.folder.as_str()).is_some_and(|why| *why != Why::Said) {
                    read.places.extend(ask.last.iter().find(|p| p.task == want.task && p.folder == want.folder).cloned());
                }
            }
        }
    }
    read
}

fn place(want: &Want, looks: &[Look], ix: usize, found: &[(&Want, usize)], now: Ms) -> Place {
    let me = &looks[ix];
    let mut overlaps = Vec::new();
    for (other, jx) in found {
        let them = &looks[*jx];
        if other.task == want.task || them.top == me.top || them.common != me.common {
            continue;
        }
        let both = common(me, them);
        if both.is_empty() {
            continue;
        }
        overlaps.push(Overlap {
            task: other.task.clone(),
            files: both.iter().take(NAMED).map(|p| String::from_utf8_lossy(p).into_owned()).collect(),
            more: u32::try_from(both.len().saturating_sub(NAMED)).unwrap_or(u32::MAX),
        });
    }
    Place {
        task: want.task.clone(),
        folder: want.folder.clone(),
        branch: want.branch.clone(),
        base: me.base.clone(),
        files: me.files,
        insertions: me.insertions,
        deletions: me.deletions,
        uncommitted: me.uncommitted,
        more_untracked: me.more_untracked,
        at: now,
        overlaps,
    }
}

/// The names both changed, as `me` spells them, in byte order. Where the repository ignores case, `Notes.md` and `notes.md` are one name.
fn common(me: &Look, them: &Look) -> Vec<Name> {
    if !(me.fold || them.fold) {
        return me.names.intersection(&them.names).cloned().collect();
    }
    let theirs: BTreeSet<Name> = them.names.iter().map(|n| folded(n)).collect();
    me.names.iter().filter(|n| theirs.contains(&folded(n))).cloned().collect()
}

fn folded(name: &[u8]) -> Name {
    match std::str::from_utf8(name) {
        Ok(s) => s.to_lowercase().into_bytes(),
        Err(_) => name.to_ascii_lowercase(),
    }
}

/// The look at `folder`'s checkout (index into `looks`), made once per checkout.
fn look(git: &Git, folder: &str, looks: &mut Vec<Look>, by_top: &mut BTreeMap<Name, usize>) -> Result<usize, (Why, String)> {
    let mut found = || -> Result<usize, Stop> {
        let (top, common) = read::locate(git, Path::new(folder))?;
        if let Some(ix) = by_top.get(&top) {
            return Ok(*ix);
        }
        let look = read::read(git, top.clone(), common)?;
        looks.push(look);
        by_top.insert(top, looks.len() - 1);
        Ok(looks.len() - 1)
    };
    found().map_err(|stop| match stop {
        Stop::Said(says) => (Why::Said, says),
        Stop::Silent => (Why::Silent, "git gave no answer".to_owned()),
        Stop::Late => (Why::Late, "the refresh's time ran out before this folder".to_owned()),
    })
}
